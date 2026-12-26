use super::*;
use crate::{
    Client, LiveTranscriptionOptions,
    connector::{ConnectorEventKind as Kind, Exchange},
    live::LiveAudio,
    testing::run_isolated_test,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Mutex;
use tokio::sync::mpsc;
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

const SPEECH: &str = "audio";
const LIVE_VERSION: &str = r#"{"info":{"title":"oMLX API","version":"0.8.9"}}"#;

type Peer = WebSocketStream<TcpStream>;

async fn live_fixture(credentialed: bool) -> (TcpListener, Profile) {
    let (listener, mut profile) = fixture(credentialed).await;
    profile.model = SPEECH.into();
    (listener, profile)
}

async fn admit(listener: &TcpListener, credentialed: bool) {
    let catalog = receive(listener, "GET /v1/models", credentialed).await;
    catalog.respond(200, "", CATALOG).await;
    let version = receive(listener, "GET /openapi.json", false).await;
    version.respond(200, "", LIVE_VERSION).await;
}

/// Accepts the WebSocket after checking its route, which `accept_async` ignores.
async fn accept(listener: &TcpListener) -> Peer {
    let (stream, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let line = b"GET /v1/audio/transcriptions/realtime HTTP/1.1\r\n";
    let mut start = vec![0; line.len()];
    while stream.peek(&mut start).await.unwrap() < line.len() {
        tokio::task::yield_now().await;
    }
    assert_eq!(start, line);
    accept_async(stream).await.unwrap()
}

async fn message(peer: &mut Peer) -> Message {
    timeout(Duration::from_secs(5), peer.next())
        .await
        .expect("expected a client message")
        .unwrap()
        .unwrap()
}

async fn receive_json(peer: &mut Peer) -> Value {
    serde_json::from_str(message(peer).await.to_text().unwrap()).unwrap()
}

async fn send_json(peer: &mut Peer, value: Value) {
    peer.send(Message::text(value.to_string())).await.unwrap();
}

async fn delta(peer: &mut Peer, text: &str) {
    send_json(peer, json!({"type": "transcript.delta", "delta": text})).await;
}

async fn ping(peer: &mut Peer) {
    peer.send(Message::Ping("alive".into())).await.unwrap();
    assert_eq!(message(peer).await, Message::Pong("alive".into()));
}

#[tokio::test]
async fn encoded_start_must_fit_before_the_websocket_opens() {
    let (listener, mut profile) = live_fixture(false).await;
    profile.limits.request_bytes = 16;
    let (_audio, operation) = Client::new()
        .transcribe_live(profile, Default::default())
        .await
        .unwrap();
    admit(&listener, false).await;
    let outcome = timeout(Duration::from_secs(2), operation.result())
        .await
        .unwrap();
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [Diagnostic::RequestLimit]);
}

#[tokio::test]
async fn control_payloads_share_the_live_wire_limit() {
    let (listener, mut profile) = live_fixture(false).await;
    profile.limits.wire_bytes = 5;
    let (_audio, operation) = Client::new()
        .transcribe_live(profile, Default::default())
        .await
        .unwrap();
    admit(&listener, false).await;
    let mut peer = accept(&listener).await;
    receive_json(&mut peer).await;
    ping(&mut peer).await;
    peer.send(Message::Pong("x".into())).await.unwrap();
    let outcome = timeout(Duration::from_secs(2), operation.result())
        .await
        .unwrap();
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.diagnostics, [Diagnostic::WireLimit]);
    assert_eq!(operation.events().unwrap().recv().await, None);
}

#[tokio::test]
async fn streams_text_before_the_recording_ends() {
    let (listener, profile) = live_fixture(true).await;
    let client = Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
    let options = LiveTranscriptionOptions {
        language: Some("en".into()),
        ..Default::default()
    };
    let silence_checked = tokio::sync::Notify::new();
    let server = async {
        admit(&listener, true).await;
        let mut peer = accept(&listener).await;
        assert_eq!(
            receive_json(&mut peer).await,
            json!({"type": "start", "model": SPEECH, "api_key": TOKEN, "language": "en"})
        );
        // Loading, then silence, then the final decode.
        ping(&mut peer).await;
        send_json(&mut peer, json!({"type": "ready"})).await;
        ping(&mut peer).await;
        silence_checked.notify_one();
        assert_eq!(
            message(&mut peer).await,
            Message::Binary(vec![1, 0, 0xfe, 0xff, 0x00, 0x80].into())
        );
        delta(&mut peer, "Hello.").await;
        assert_eq!(message(&mut peer).await, Message::Binary(vec![7, 0].into()));
        assert_eq!(receive_json(&mut peer).await, json!({"type": "stop"}));
        ping(&mut peer).await;
        delta(&mut peer, " Bye.").await;
        send_json(
            &mut peer,
            json!({"type": "transcript.done", "text": "Hello. Bye."}),
        )
        .await;
    };
    let caller = async {
        let (audio, operation) = client.transcribe_live(profile, options).await.unwrap();
        let mut events = operation.events().unwrap();
        assert_eq!(events.recv().await, Some(Event::Progress));
        silence_checked.notified().await;
        audio.send(vec![1, -2, i16::MIN]).await.unwrap();
        assert_eq!(events.recv().await, Some(Event::Text("Hello.".into())));
        audio.send(vec![7]).await.unwrap();
        audio.finish();
        assert_eq!(events.recv().await, Some(Event::Text(" Bye.".into())));
        assert_eq!(events.recv().await, None);
        operation.result().await
    };
    let ((), outcome) = tokio::join!(server, caller);
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.text, "Hello. Bye.");
    assert_eq!(outcome.requested_model, SPEECH);
    assert_eq!(outcome.effective_model, None);
    assert!(outcome.diagnostics.is_empty());
}

#[tokio::test]
async fn padding_around_the_key_is_not_sent() {
    struct PaddedKey;
    impl CredentialResolver for PaddedKey {
        fn resolve<'a>(
            &'a self,
            _: &'a CredentialRef,
        ) -> Task<'a, Result<Secret, CredentialError>> {
            Box::pin(async { Ok(Secret::new(format!(" {TOKEN} "))) })
        }
    }
    let (listener, profile) = live_fixture(true).await;
    let (_audio, _operation) = Client::with_credentials(Arc::new(PaddedKey))
        .transcribe_live(profile, LiveTranscriptionOptions::default())
        .await
        .unwrap();
    // The server strips the header itself, but compares this field exactly.
    for body in [CATALOG, LIVE_VERSION] {
        let (_, request) = receive_request(&listener).await;
        request.respond(200, "", body).await;
    }
    let mut peer = accept(&listener).await;
    assert_eq!(receive_json(&mut peer).await["api_key"], TOKEN);
}

#[tokio::test]
async fn failures_before_dispatch_send_no_audio() {
    use Diagnostic::*;
    let (listener, profile) = live_fixture(false).await;
    refuse(listener).await;
    let run = async |profile: Profile| {
        let (audio, operation) = Client::new()
            .transcribe_live(profile, LiveTranscriptionOptions::default())
            .await
            .unwrap();
        audio.finish();
        operation.result().await
    };
    let outcome = run(profile).await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [ConnectionFailed]);

    for (model, status, version, diagnostic) in [
        (SPEECH, 401, None, AuthenticationFailed),
        (MODEL, 200, None, ModelUnavailable),
        ("missing", 200, None, ModelUnavailable),
        (SPEECH, 200, Some(VERSION), ToolUnavailable),
    ] {
        let (listener, mut profile) = live_fixture(false).await;
        profile.model = model.into();
        let server = async {
            let catalog = receive(&listener, "GET /v1/models", false).await;
            catalog.respond(status, "", CATALOG).await;
            if let Some(version) = version {
                let request = receive(&listener, "GET /openapi.json", false).await;
                request.respond(200, "", version).await;
            }
        };
        let ((), outcome) = tokio::join!(server, run(profile));
        assert_eq!(outcome.status, FinalStatus::Rejected, "{model}");
        assert_eq!(outcome.diagnostics, [diagnostic], "{model}");
    }
}

#[tokio::test]
async fn interrupted_checks_never_open_the_connection() {
    // Without a resolver, the credential fails before any request.
    let (listener, profile) = live_fixture(true).await;
    let (_audio, operation) = Client::new()
        .transcribe_live(profile, LiveTranscriptionOptions::default())
        .await
        .unwrap();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [Diagnostic::CredentialUnavailable]);
    let accepted = timeout(Duration::from_millis(50), listener.accept()).await;
    assert!(accepted.is_err());

    for (drop_input, status, diagnostics) in [
        (true, FinalStatus::Cancelled, vec![]),
        (
            false,
            FinalStatus::Rejected,
            vec![Diagnostic::StartupDeadline],
        ),
    ] {
        let (listener, mut profile) = live_fixture(false).await;
        profile.limits.startup = Duration::from_millis(300);
        let (audio, operation) = Client::new()
            .transcribe_live(profile, LiveTranscriptionOptions::default())
            .await
            .unwrap();
        // The model list never answers.
        let _catalog = receive(&listener, "GET /v1/models", false).await;
        let _audio = if drop_input {
            drop(audio);
            None
        } else {
            Some(audio)
        };
        let outcome = operation.result().await;
        assert_eq!(outcome.status, status);
        assert_eq!(outcome.diagnostics, diagnostics);
    }
}

#[tokio::test]
async fn a_server_that_stops_after_the_checks_is_uncertain() {
    let (listener, profile) = live_fixture(false).await;
    let server = async {
        let catalog = receive(&listener, "GET /v1/models", false).await;
        catalog.respond(200, "", CATALOG).await;
        let version = receive(&listener, "GET /openapi.json", false).await;
        refuse(listener).await;
        version.respond(200, "", LIVE_VERSION).await;
    };
    let caller = async {
        let (_audio, operation) = Client::new()
            .transcribe_live(profile, LiveTranscriptionOptions::default())
            .await
            .unwrap();
        operation.result().await
    };
    let ((), outcome) = tokio::join!(server, caller);
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.diagnostics, [Diagnostic::ConnectionFailed]);
}

#[tokio::test]
async fn refused_upgrades_report_their_status() {
    // oMLX answers 403 when it has no such route, whatever the key is.
    for (code, status) in [
        (403, FinalStatus::Rejected),
        (404, FinalStatus::Rejected),
        (429, FinalStatus::Rejected),
        (503, FinalStatus::Failed),
    ] {
        let (listener, profile) = live_fixture(false).await;
        let server = async {
            admit(&listener, false).await;
            let line = "GET /v1/audio/transcriptions/realtime";
            receive(&listener, line, false)
                .await
                .respond(code, "", "")
                .await;
        };
        let caller = async {
            let (_audio, operation) = Client::new()
                .transcribe_live(profile, LiveTranscriptionOptions::default())
                .await
                .unwrap();
            operation.result().await
        };
        let ((), outcome) = tokio::join!(server, caller);
        assert_eq!(outcome.status, status);
        assert_eq!(outcome.diagnostics, [Diagnostic::HttpStatus(code)]);
    }
}

#[tokio::test]
async fn unfinished_sessions_never_complete() {
    use Diagnostic::*;
    use FinalStatus::*;
    let error = r#"{"type":"error","detail":"PRIVATE_DETAIL"}"#;
    let ready = r#"{"type":"ready"}"#;
    let text = r#"{"type":"transcript.delta","delta":"kept"}"#;
    let done = r#"{"type":"transcript.done","text":"kept"}"#;
    let wrong = r#"{"type":"transcript.done","text":"other"}"#;
    // Whether the caller finishes, the server's messages, and the outcome.
    for (finish, messages, status, diagnostic) in [
        (false, vec![error], Rejected, ProviderReplyError),
        (false, vec![text], Uncertain, InvalidTerminal),
        (false, vec![], Uncertain, TransportFailed),
        (false, vec![ready, text, error], Failed, ProviderReplyError),
        (false, vec![ready, text], Uncertain, TransportFailed),
        (false, vec![ready, text, done], Uncertain, InvalidTerminal),
        (false, vec![ready, text, ready], Uncertain, InvalidTerminal),
        (
            false,
            vec![ready, text, "not json"],
            Uncertain,
            InvalidTerminal,
        ),
        (true, vec![ready, text], Uncertain, TransportFailed),
        (true, vec![ready, text, wrong], Uncertain, InvalidTerminal),
    ] {
        let label = format!("{finish} {messages:?}");
        let (listener, profile) = live_fixture(false).await;
        let kept = messages.contains(&ready);
        let server = async {
            admit(&listener, false).await;
            let mut peer = accept(&listener).await;
            assert_eq!(receive_json(&mut peer).await["type"], "start");
            for (index, body) in messages.into_iter().enumerate() {
                if finish && index == 1 {
                    assert_eq!(receive_json(&mut peer).await["type"], "stop");
                }
                peer.send(Message::text(body)).await.unwrap();
            }
            let _ = peer.close(None).await;
        };
        let caller = async {
            let (audio, operation) = Client::new()
                .transcribe_live(profile, LiveTranscriptionOptions::default())
                .await
                .unwrap();
            let _audio = if finish {
                audio.finish();
                None
            } else {
                Some(audio)
            };
            operation.result().await
        };
        let ((), outcome) = tokio::join!(server, caller);
        assert_eq!(outcome.status, status, "{label}");
        assert_eq!(outcome.diagnostics, [diagnostic], "{label}");
        assert_eq!(outcome.text, if kept { "kept" } else { "" }, "{label}");
        assert!(!format!("{outcome:?}").contains("PRIVATE_DETAIL"));
    }
}

#[tokio::test]
async fn dropping_audio_closes_the_connection() {
    let (listener, profile) = live_fixture(false).await;
    let server = async {
        admit(&listener, false).await;
        let mut peer = accept(&listener).await;
        receive_json(&mut peer).await;
        send_json(&mut peer, json!({"type": "ready"})).await;
        // The socket ends without a `stop` message.
        let end = timeout(Duration::from_secs(5), peer.next()).await.unwrap();
        assert!(!matches!(end, Some(Ok(_))), "{end:?}");
    };
    let caller = async {
        let (audio, operation) = Client::new()
            .transcribe_live(profile, LiveTranscriptionOptions::default())
            .await
            .unwrap();
        operation.events().unwrap().recv().await.unwrap();
        drop(audio);
        operation.result().await
    };
    let ((), outcome) = tokio::join!(server, caller);
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert!(outcome.diagnostics.is_empty());
}

#[tokio::test]
async fn blocked_writes_keep_reading_and_lose_no_audio() {
    const CHUNKS: i16 = 400;
    let (listener, profile) = live_fixture(false).await;
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let request = Request::default();
    let (sender, samples) = mpsc::channel(16);
    let turn = Turn {
        shape: TurnShape::new(&request, Mode::OneShot, false),
        profile: ResolvedProfile::resolve(&profile).unwrap(),
        request,
        model: SPEECH.into(),
        operation_id: 1,
        native_session: None,
        compact: false,
        live: None,
    };
    let audio = LiveAudio {
        samples,
        language: None,
    };
    let mut exchange = super::super::live::Live::new(&endpoint, None, &turn, audio).unwrap();
    let recorder = async {
        for chunk in 0..CHUNKS {
            sender.send(vec![chunk; 16_000]).await.unwrap();
        }
        drop(sender);
    };
    let server = async {
        let mut peer = accept(&listener).await;
        assert_eq!(receive_json(&mut peer).await["type"], "start");
        send_json(&mut peer, json!({"type": "ready"})).await;
        // Stop reading until the client's writes block, then send text.
        tokio::time::sleep(Duration::from_millis(300)).await;
        delta(&mut peer, "early").await;
        peer.send(Message::Ping("blocked".into())).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut pong_before = None;
        for chunk in 0..CHUNKS {
            let expected: Vec<u8> = [chunk; 16_000]
                .iter()
                .flat_map(|sample| sample.to_le_bytes())
                .collect();
            let mut next = message(&mut peer).await;
            if next == Message::Pong("blocked".into()) {
                assert_eq!(pong_before.replace(chunk), None);
                next = message(&mut peer).await;
            }
            assert!(next == Message::Binary(expected.into()), "{chunk}");
        }
        // The answer doesn't wait for the rest of the recording.
        assert!(pong_before.unwrap() < CHUNKS / 2, "{pong_before:?}");
        assert_eq!(receive_json(&mut peer).await["type"], "stop");
        send_json(
            &mut peer,
            json!({"type": "transcript.done", "text": "early"}),
        )
        .await;
    };
    let reader = async {
        let (mut sent, mut sent_at_text, mut dropped) = (0, None, 0);
        loop {
            // Most waits end early, which drops the future.
            let Ok(next) = timeout(Duration::from_millis(1), exchange.next()).await else {
                dropped += 1;
                continue;
            };
            match next.unwrap().unwrap().kind {
                Kind::AudioSent => sent += 1,
                Kind::Text(text) => {
                    assert_eq!(text, "early");
                    sent_at_text = Some(sent);
                }
                Kind::Terminal { status, .. } => {
                    assert_eq!(status, FinalStatus::Completed);
                    break;
                }
                _ => {}
            }
        }
        assert!(exchange.next().await.unwrap().is_none());
        (sent, sent_at_text, dropped)
    };
    let ((), (), (sent, sent_at_text, dropped)) = tokio::join!(recorder, server, reader);
    assert_eq!(sent, CHUNKS);
    assert!(sent_at_text.unwrap() < CHUNKS);
    assert!(dropped > 100);
}

#[tokio::test]
async fn chat_and_model_lists_exclude_speech_models() {
    let (listener, profile) = live_fixture(false).await;
    let client = Client::new();
    let server = async {
        for _ in 0..2 {
            let catalog = receive(&listener, "GET /v1/models", false).await;
            catalog.respond(200, "", CATALOG).await;
        }
    };
    let caller = async {
        let models = client.list_models(&profile).await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].model, MODEL);
        let chat = client.run(profile, Request::text("hi")).await.unwrap();
        chat.result().await
    };
    let ((), outcome) = tokio::join!(server, caller);
    assert_eq!(outcome.diagnostics, [Diagnostic::ModelUnavailable]);
}

struct Records(Mutex<String>);

impl log::Log for Records {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        use std::fmt::Write;
        writeln!(self.0.lock().unwrap(), "{}", record.args()).unwrap();
    }

    fn flush(&self) {}
}

#[test]
fn library_logs_never_contain_the_key() {
    run_isolated_test("connector::omlx::tests::live::key_logging_peer", &[]);
}

#[tokio::test]
#[ignore = "runs in its own process, because the logger is global"]
async fn key_logging_peer() {
    static RECORDS: Records = Records(Mutex::new(String::new()));
    log::set_logger(&RECORDS).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    let (listener, profile) = live_fixture(true).await;
    let client = Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
    let server = async {
        admit(&listener, true).await;
        let mut peer = accept(&listener).await;
        // Read the start message raw, because this side would log it too.
        let mut start = vec![0; 1024];
        assert!(peer.get_mut().read(&mut start).await.unwrap() > TOKEN.len());
        peer.send(Message::text(r#"{"type":"ready"}"#))
            .await
            .unwrap();
        message(&mut peer).await;
    };
    let caller = async {
        let (audio, operation) = client
            .transcribe_live(profile, LiveTranscriptionOptions::default())
            .await
            .unwrap();
        operation.events().unwrap().recv().await.unwrap();
        audio.send(vec![1]).await.unwrap();
        operation.result().await
    };
    let ((), _) = tokio::join!(server, caller);
    let records = RECORDS.0.lock().unwrap();
    // The logger works: the library logged the audio frame.
    assert!(records.contains("Sending frame"));
    let hex: String = TOKEN.bytes().map(|byte| format!("{byte:02x}")).collect();
    assert!(!records.contains(TOKEN) && !records.to_lowercase().contains(&hex));
}
