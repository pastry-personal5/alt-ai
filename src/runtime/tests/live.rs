use super::*;
use crate::{AudioInput, LiveTranscriptionOptions, OmlxConfig, live::BUFFERED_CHUNKS};

fn live_profile() -> Profile {
    Profile {
        config: ConnectorConfig::Omlx(OmlxConfig::default()),
        ..profile()
    }
}

async fn start(frames: Vec<Frame>, profile: Profile) -> (AudioInput, Operation) {
    let (client, _) = client(vec![Script::new(frames)], Some(ConnectorId::OmlxChat));
    client
        .transcribe_live(profile, LiveTranscriptionOptions::default())
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn live_transcription_validates_its_profile_and_language() {
    let (client, peer) = client(vec![], Some(ConnectorId::OmlxChat));
    let language = |value: &str| LiveTranscriptionOptions {
        language: Some(value.into()),
        ..Default::default()
    };
    assert!(matches!(
        client.transcribe_live(profile(), Default::default()).await,
        Err(Error::InvalidRequest)
    ));
    for value in [
        "",
        " ",
        "auto",
        "Auto",
        "-en",
        "en US",
        "<|im_end|>",
        "한국어",
    ] {
        assert!(
            matches!(
                client
                    .transcribe_live(live_profile(), language(value))
                    .await,
                Err(Error::InvalidRequest)
            ),
            "{value}"
        );
    }
    for value in ["en", "zh-CN", "Korean"] {
        assert!(language(value).valid(value.len()), "{value}");
    }
    let mut limited = live_profile();
    limited.limits.request_bytes = 1;
    assert!(matches!(
        client.transcribe_live(limited, language("en")).await,
        Err(Error::InvalidRequest)
    ));
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);
}

#[tokio::test(start_paused = true)]
async fn audio_input_bounds_chunks_and_waits_when_full() {
    let (audio, operation) = start(vec![Frame::WaitForStop], live_profile()).await;
    for samples in [vec![], vec![0; 16_001]] {
        assert_eq!(audio.send(samples).await, Err(Error::InvalidRequest));
    }
    // The scripted peer keeps no receiver, so check the buffer on a channel.
    let (samples, mut receiver) = tokio::sync::mpsc::channel(BUFFERED_CHUNKS);
    let input = AudioInput {
        samples,
        stop: operation.stop.clone(),
        finished: false,
    };
    let mut oversized = Vec::with_capacity(100_000);
    oversized.push(42);
    input.send(oversized).await.unwrap();
    let chunk = receiver.recv().await.unwrap();
    assert_eq!(chunk, [42]);
    assert!(chunk.capacity() <= 16_000);
    for _ in 0..BUFFERED_CHUNKS {
        input.send(vec![1; 16_000]).await.unwrap();
    }
    let second = Duration::from_secs(1);
    assert!(timeout(second, input.send(vec![2])).await.is_err());
    receiver.recv().await.unwrap();
    input.send(vec![3]).await.unwrap();
    input.finish();
    // Finishing keeps buffered audio and doesn't request a stop.
    let mut last = Vec::new();
    while let Some(samples) = receiver.recv().await {
        last = samples;
    }
    assert_eq!(last, [3]);
    assert!(!*operation.stop.borrow());

    assert!(!format!("{audio:?}").contains("samples"));
    operation.cancel().await;
    assert_eq!(audio.send(vec![0]).await, Err(Error::AudioInputClosed));
}

#[tokio::test(start_paused = true)]
async fn dropping_audio_input_cancels_but_finishing_does_not() {
    let (audio, operation) = start(vec![text("partial"), Frame::WaitForStop], live_profile()).await;
    operation.events().unwrap().recv().await.unwrap();
    drop(audio);
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.text, "partial");
    assert!(outcome.diagnostics.is_empty());

    let wait = Frame::Wait(Duration::from_secs(1));
    let (audio, operation) = start(vec![text("all"), wait, completed()], live_profile()).await;
    audio.finish();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.text, "all");
}

#[tokio::test(start_paused = true)]
async fn live_audio_is_never_queued() {
    let mut profile = live_profile();
    profile.limits.active = 1;
    let (client, _) = client(
        vec![Script::new(vec![Frame::WaitForStop])],
        Some(ConnectorId::OmlxChat),
    );
    let first = client
        .transcribe_live(profile.clone(), Default::default())
        .await
        .unwrap();
    assert!(matches!(
        client.transcribe_live(profile, Default::default()).await,
        Err(Error::QueueFull)
    ));
    drop(first);
}

#[tokio::test(start_paused = true)]
async fn sent_audio_publishes_no_events() {
    let mut frames = Vec::new();
    for _ in 0..200 {
        frames.extend([Frame::AudioSent, text("a ")]);
    }
    frames.push(completed());
    let (audio, operation) = start(frames, live_profile()).await;
    audio.finish();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert!(outcome.diagnostics.is_empty(), "{:?}", outcome.diagnostics);
    let mut events = operation.events().unwrap();
    assert_eq!(events.recv().await, Some(Event::Text("a ".repeat(200))));
    assert_eq!(events.recv().await, None);
}

#[tokio::test(start_paused = true)]
async fn sent_audio_keeps_a_silent_session_alive_until_the_wall_limit() {
    let mut profile = live_profile();
    profile.limits.no_progress = Duration::from_secs(90);
    profile.limits.wall_time.default = Duration::from_secs(7200);
    profile.limits.wall_time.ceiling = Duration::from_secs(7200);
    let minute = || Frame::Wait(Duration::from_secs(60));
    let silence = |minutes| {
        (0..minutes)
            .flat_map(|_| [minute(), Frame::AudioSent])
            .collect::<Vec<_>>()
    };
    let mut frames = silence(119);
    frames.push(completed());
    let (audio, operation) = start(frames, profile.clone()).await;
    audio.finish();
    assert_eq!(operation.result().await.status, FinalStatus::Completed);

    let (_audio, operation) = start(silence(121), profile.clone()).await;
    let outcome = operation.result().await;
    assert_eq!(outcome.diagnostics, [Diagnostic::WallDeadline]);

    // A stalled recorder, or a final decode that takes too long.
    let mut frames = silence(3);
    frames.extend([Frame::Wait(Duration::from_secs(91)), completed()]);
    let (audio, operation) = start(frames, profile).await;
    audio.finish();
    let outcome = operation.result().await;
    assert_eq!(outcome.diagnostics, [Diagnostic::NoProgressDeadline]);
}
