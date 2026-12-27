use alt_ai::{
    Client, ConnectorConfig, CredentialError, CredentialRef, CredentialResolver, Event,
    FileTranscriptionOptions, FinalStatus, Limits, Message, OmlxConfig, OmlxOptions,
    OmlxReasoningEffort, Part, Profile, ProviderOptions, Request, Role, Secret, StageStatus,
};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

struct InferenceKey;

impl CredentialResolver for InferenceKey {
    fn resolve<'a>(
        &'a self,
        _: &'a CredentialRef,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, CredentialError>> + Send + 'a>> {
        Box::pin(async {
            std::env::var("OMLX_API_KEY")
                .map(Secret::new)
                .map_err(|_| CredentialError)
        })
    }
}

fn reference_profile(model: String) -> Profile {
    let mut config = OmlxConfig::default();
    if let Ok(endpoint) = std::env::var("ALT_AI_OMLX_ENDPOINT") {
        config.endpoint = endpoint;
    }
    if std::env::var_os("OMLX_API_KEY").is_some() {
        config.credential = Some(CredentialRef("omlx-inference".into()));
    }
    Profile {
        id: "omlx-reference".into(),
        revision: 1,
        model,
        config: ConnectorConfig::Omlx(config),
        limits: Limits {
            startup: Duration::from_secs(15),
            no_progress: Duration::from_secs(45),
            ..Limits::default()
        },
    }
}

#[tokio::test]
#[ignore = "requires a caller-managed oMLX server and a chat model"]
async fn reference_omlx_connector() {
    let model =
        std::env::var("ALT_AI_OMLX_MODEL").expect("set ALT_AI_OMLX_MODEL to an advertised chat ID");
    let profile = reference_profile(model.clone());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    assert!(
        client
            .list_models(&profile)
            .await
            .unwrap()
            .iter()
            .any(|entry| entry.model == model)
    );
    let report = client.capabilities(&profile, Some(&model)).await.unwrap();
    let version = report.check.provider_version.as_deref();
    println!("oMLX version {}", version.expect("reported version"));
    assert_eq!(report.check.authentication, StageStatus::Passed);
    assert_eq!(report.check.model, StageStatus::Passed);
    assert_eq!(report.check.inference, StageStatus::Unknown);

    for consume_events in [false, true] {
        // A deliberately absent default proves that the explicit override is used.
        let mut profile = profile.clone();
        profile.model = "unused-alt-ai-default".into();
        let operation = client
            .run(
                profile,
                Request {
                    model: Some(model.clone()),
                    messages: [
                        (Role::User, "Remember the word ORCHID."),
                        (Role::Assistant, "I will remember it."),
                        (
                            Role::User,
                            "Reply with the word I asked you to remember. Give only that word.",
                        ),
                    ]
                    .into_iter()
                    .map(|(role, text)| Message {
                        role,
                        parts: vec![Part::Text(text.into())],
                    })
                    .collect(),
                    ..Request::default()
                },
            )
            .await
            .unwrap();
        let mut provisional = String::new();
        if consume_events {
            let mut events = operation.events().unwrap();
            while let Some(event) = events.recv().await {
                if let Event::Text(text) = event {
                    provisional.push_str(&text);
                }
            }
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.requested_model, model);
        assert_eq!(outcome.effective_model.as_deref(), Some(model.as_str()));
        assert!(outcome.text.to_ascii_uppercase().contains("ORCHID"));
        if consume_events {
            assert_eq!(provisional, outcome.text);
        }
        println!(
            "oMLX {} model {model} stream events {consume_events} status {:?} usage {:?}",
            report.check.provider_version.as_deref().unwrap(),
            outcome.status,
            outcome.usage
        );
    }
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen vision model"]
async fn reference_omlx_thinking_toggle() {
    let model =
        std::env::var("ALT_AI_OMLX_MODEL").unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into());
    let profile = reference_profile(model);
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let effort_options = |enabled, effort| {
        let mut options = OmlxOptions::default();
        options.enable_thinking = Some(enabled);
        options.reasoning_effort = Some(effort);
        ProviderOptions::Omlx(options)
    };
    for (label, options, expected_progress) in [
        ("default", ProviderOptions::Default, false),
        (
            "unset oMLX option",
            ProviderOptions::Omlx(OmlxOptions::default()),
            false,
        ),
        ("explicit off", thinking_options(false), false),
        (
            "off effort overrides enabled thinking",
            effort_options(true, OmlxReasoningEffort::Off),
            false,
        ),
        ("opt-in", thinking_options(true), true),
        ("low", effort_options(true, OmlxReasoningEffort::Low), true),
        (
            "high",
            effort_options(true, OmlxReasoningEffort::High),
            true,
        ),
        (
            "xhigh",
            effort_options(true, OmlxReasoningEffort::ExtraHigh),
            true,
        ),
        (
            "xhigh with thinking off",
            effort_options(false, OmlxReasoningEffort::ExtraHigh),
            false,
        ),
    ] {
        let operation = client
            .run(
                profile.clone(),
                Request {
                    options,
                    ..Request::text("What is 17 times 19? Give the answer only.")
                },
            )
            .await
            .unwrap();
        let mut events = operation.events().unwrap();
        let mut reasoning_progress = false;
        while let Some(event) = events.recv().await {
            reasoning_progress |= matches!(event, Event::Progress);
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(outcome.text.contains("323"));
        assert_eq!(reasoning_progress, expected_progress, "{label}");
    }
}

fn thinking_options(enabled: bool) -> ProviderOptions {
    let mut options = OmlxOptions::default();
    options.enable_thinking = Some(enabled);
    ProviderOptions::Omlx(options)
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen vision model"]
async fn reference_omlx_image_formats() {
    const PROMPT: &str = "What are the fill color, shape, and number of shapes in the image? Answer only with the three values, or say unavailable if there is no image.";
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let red = ["red", "circle", "1|one"];
    let blue = ["blue", "square", "2|two"];
    let cases = [
        (
            "PNG",
            Part::png(include_bytes!("fixtures/codex/shape-a.png").as_slice()),
            red,
        ),
        (
            "PNG",
            Part::png(include_bytes!("fixtures/codex/shape-b.png").as_slice()),
            blue,
        ),
        (
            "JPEG",
            Part::jpeg(include_bytes!("fixtures/ollama/red-circle.jpg").as_slice()),
            red,
        ),
        (
            "JPEG",
            Part::jpeg(include_bytes!("fixtures/omlx/blue-squares.jpg").as_slice()),
            blue,
        ),
        (
            "lossy WebP",
            Part::webp(include_bytes!("fixtures/ollama/red-circle.webp").as_slice()),
            red,
        ),
        (
            "lossless WebP",
            Part::webp(include_bytes!("fixtures/ollama/blue-squares.webp").as_slice()),
            blue,
        ),
        (
            "HEIF",
            Part::heif(include_bytes!("fixtures/omlx/red-circle.heif").as_slice()),
            red,
        ),
        (
            "HEIF",
            Part::heif(include_bytes!("fixtures/omlx/blue-squares.heif").as_slice()),
            blue,
        ),
    ];
    let run = |image: Option<Part>| {
        let mut request = Request {
            options: thinking_options(false),
            ..Request::text(PROMPT)
        };
        request.messages[0].parts.extend(image);
        let (client, profile) = (client.clone(), profile.clone());
        async move {
            let outcome = client.run(profile, request).await.unwrap().result().await;
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            outcome.text.to_ascii_lowercase()
        }
    };
    let control = run(None).await;
    assert!(
        control.contains("unavailable"),
        "text-only control: {control}"
    );
    for (format, part, expected) in cases {
        let text = run(Some(part.unwrap())).await;
        for value in expected {
            assert!(
                value.split('|').any(|word| text.contains(word)),
                "{format}: expected {value} in {text:?}"
            );
        }
        println!("{format}: {}", text.trim());
    }
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen model"]
async fn reference_omlx_structured_output() {
    use alt_ai::{Capability, CapabilityStatus, OutputMode};
    let model = "Qwen4-35B-A3B-oQ6e-mtp";
    let profile = reference_profile(model.into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    // Optional properties and nested arrays, like a typical claim extraction schema.
    let schema = serde_json::json!({
        "type": "object", "additionalProperties": false, "required": ["claims"],
        "properties": {"claims": {"type": "array", "items": {
            "type": "object", "additionalProperties": false,
            "required": ["predicate", "value", "evidence"],
            "properties": {
                "predicate": {"type": "string"}, "subject": {"type": "string"},
                "value": {"type": "string"},
                "evidence": {"type": "array", "items": {
                    "type": "object", "additionalProperties": false, "required": ["input", "quote"],
                    "properties": {"input": {"type": "integer"}, "quote": {"type": "string"},
                        "start": {"type": "integer"}}
                }}
            }
        }}}
    });
    let report = client.capabilities(&profile, Some(model)).await.unwrap();
    assert!(
        report
            .check
            .capabilities
            .iter()
            .any(|entry| entry == &(Capability::StructuredOutput, CapabilityStatus::Verified))
    );
    for enable_thinking in [false, true] {
        let outcome = client
            .run(
                profile.clone(),
                Request {
                    output: OutputMode::JsonSchema(schema.clone()),
                    options: thinking_options(enable_thinking),
                    // The prompt asks for prose, so only the server's schema enforcement yields JSON.
                    ..Request::text(
                        "Input 0: 'Alice works at Acme in Berlin.' Describe it in one plain sentence.",
                    )
                },
            )
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        let structured = outcome.structured.expect("validated structured value");
        assert!(structured["claims"].is_array());
        println!("oMLX schema thinking {enable_thinking}: {structured}");
    }
}

fn generation_options(temperature: f64, max_tokens: u32) -> ProviderOptions {
    let mut options = OmlxOptions::default();
    options.enable_thinking = Some(false);
    options.temperature = Some(temperature);
    options.max_tokens = Some(max_tokens);
    ProviderOptions::Omlx(options)
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen model"]
async fn reference_omlx_generation_settings() {
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    for temperature in [0.0, 0.8] {
        let request = Request {
            options: generation_options(temperature, 8),
            ..Request::text("Write a long story about a lighthouse.")
        };
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Incomplete, "{outcome:?}");
        assert!(outcome.usage.output_tokens.unwrap() <= 8, "{outcome:?}");
        println!(
            "temperature {temperature} usage {:?}: {}",
            outcome.usage, outcome.text
        );
    }
    // Reasoning can use up the limit before the answer starts.
    let mut options = OmlxOptions::default();
    options.enable_thinking = Some(true);
    options.max_tokens = Some(8);
    let request = Request {
        options: ProviderOptions::Omlx(options),
        ..Request::text("What is 17 times 19?")
    };
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Incomplete, "{outcome:?}");
    println!("thinking usage {:?} text {:?}", outcome.usage, outcome.text);
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen model"]
async fn reference_omlx_warmup() {
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let request = Request {
        options: ProviderOptions::OmlxWarmup,
        ..Request::default()
    };
    let outcome = Client::with_credentials(Arc::new(InferenceKey))
        .run(profile, request)
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    println!("oMLX warm-up took {:?}", outcome.timings.total);
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen vision model"]
async fn reference_omlx_app_workload() {
    use alt_ai::OutputMode;
    let mut profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    profile.limits.wire_bytes = 1024 * 1024;
    profile.limits.result_bytes = 64 * 1024;
    let mut caption = Request {
        options: generation_options(0.2, 300),
        ..Request::text("Describe this image in one short Korean sentence.")
    };
    let jpeg = include_bytes!("fixtures/ollama/red-circle.jpg").as_slice();
    caption.messages[0].parts.push(Part::jpeg(jpeg).unwrap());
    let script = Request {
        options: generation_options(0.5, 300),
        output: OutputMode::JsonSchema(serde_json::json!({
            "type": "object", "additionalProperties": false, "required": ["lines"],
            "properties": {"lines": {"type": "array", "minItems": 2, "maxItems": 4, "items": {
                "type": "object", "additionalProperties": false, "required": ["speaker", "text"],
                "properties": {
                    "speaker": {"type": "string", "enum": ["A", "B"]},
                    "text": {"type": "string"}
                }
            }}}
        })),
        ..Request::text(
            "Write a short Korean conversation between speakers A and B about a red circle. Use four short lines.",
        )
    };
    let client = Client::with_credentials(Arc::new(InferenceKey));
    for (label, request) in [("caption", caption), ("script", script)] {
        let schema = request.output != OutputMode::Text;
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.structured.is_some(), schema);
        assert!(!outcome.text.trim().is_empty());
        println!(
            "{label} usage {:?} total {:?}: {}",
            outcome.usage, outcome.timings.total, outcome.text
        );
    }
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen model"]
async fn reference_omlx_sampling_settings() {
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let mut all = OmlxOptions::default();
    all.temperature = Some(0.8);
    all.max_tokens = Some(200);
    all.top_p = Some(0.9);
    all.top_k = Some(40);
    all.min_p = Some(0.05);
    all.repetition_penalty = Some(1.05);
    all.presence_penalty = Some(0.2);
    all.frequency_penalty = Some(0.1);
    all.seed = Some(42);
    all.stop = vec!["<unused-stop>".into()];
    let mut stop = OmlxOptions::default();
    stop.temperature = Some(0.0);
    stop.max_tokens = Some(200);
    stop.stop = vec!["5".into()];
    // The same seed is best effort, so the two replies are only recorded.
    for (label, options, prompt) in [
        (
            "seed 42 first",
            all.clone(),
            "Name an imaginary island and describe it in one sentence.",
        ),
        (
            "seed 42 second",
            all,
            "Name an imaginary island and describe it in one sentence.",
        ),
        (
            "stop",
            stop,
            "Count from 1 to 9 in digits, separated by spaces. Give only the digits.",
        ),
    ] {
        let request = Request {
            options: ProviderOptions::Omlx(options),
            ..Request::text(prompt)
        };
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        println!("{label} usage {:?}: {}", outcome.usage, outcome.text);
        if label == "stop" {
            assert!(outcome.text.contains('4'), "{outcome:?}");
            assert!(!outcome.text.contains('6'), "{outcome:?}");
        }
    }
}

#[tokio::test]
#[ignore = "requires the reference oMLX Qwen model"]
async fn reference_omlx_thinking_budget() {
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let mut reasoning = Vec::new();
    for budget in [None, Some(32)] {
        let mut options = OmlxOptions::default();
        options.reasoning_effort = Some(OmlxReasoningEffort::ExtraHigh);
        options.temperature = Some(0.0);
        options.max_tokens = Some(8192);
        options.thinking_budget = budget;
        let request = Request {
            options: ProviderOptions::Omlx(options),
            ..Request::text(
                "How many positive integers below 200 are divisible by 3 or 7 but not by both? Give only the number.",
            )
        };
        let operation = client.run(profile.clone(), request).await.unwrap();
        let mut events = operation.events().unwrap();
        // Reasoning arrives as progress events, separate from the answer's text.
        let mut progress = 0;
        while let Some(event) = events.recv().await {
            progress += usize::from(matches!(event, Event::Progress));
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(!outcome.text.trim().is_empty(), "{outcome:?}");
        println!(
            "budget {budget:?} progress {progress} usage {:?}: {}",
            outcome.usage, outcome.text
        );
        reasoning.push(progress);
    }
    assert!(reasoning[1] < reasoning[0], "{reasoning:?}");
}

const SPEECH_MODEL: &str = "Qwen3-ASR-1.7B-bf16";
const FOX: &str = "The quick brown fox jumps over the lazy dog.";
const MEETING: &str = "Please schedule the meeting for Thursday afternoon.";
const SAMPLE_RATE: usize = 16_000;

/// Speaks a sentence with the macOS synthesizer as 16 kHz mono PCM.
fn speech_wav(name: &str, text: &str) -> Vec<u8> {
    let path = std::env::temp_dir().join(format!("alt-ai-{}-{name}.wav", std::process::id()));
    let status = std::process::Command::new("/usr/bin/say")
        .args(["-v", "Samantha", "--data-format=LEI16@16000", "-o"])
        .arg(&path)
        .arg(text)
        .status()
        .unwrap();
    assert!(status.success());
    let wav = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    wav
}

fn speech(name: &str, text: &str) -> Vec<i16> {
    let wav = speech_wav(name, text);
    let data = wav.windows(4).position(|tag| tag == b"data").unwrap() + 8;
    wav[data..]
        .as_chunks()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample))
        .collect()
}

fn silence(seconds: usize) -> Vec<i16> {
    vec![0; seconds * SAMPLE_RATE]
}

/// Sends audio in 100 ms chunks at the speed of a microphone.
async fn record(audio: &alt_ai::AudioInput, samples: &[i16]) {
    let mut clock = tokio::time::interval(Duration::from_millis(100));
    for chunk in samples.chunks(SAMPLE_RATE / 10) {
        clock.tick().await;
        audio.send(chunk.to_vec()).await.unwrap();
    }
}

/// Resident memory in MiB.
fn memory(pid: u64) -> u64 {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let kib: u64 = String::from_utf8(output.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    kib / 1024
}

#[tokio::test]
#[ignore = "requires a caller-managed oMLX server with Qwen3-ASR and macOS speech"]
async fn reference_omlx_live_transcription() {
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let profile = reference_profile(SPEECH_MODEL.into());
    let (audio, operation) = client
        .transcribe_live(profile.clone(), Default::default())
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    assert_eq!(events.recv().await, Some(Event::Progress));
    record(&audio, &[speech("fox", FOX), silence(2)].concat()).await;
    // The recording is still open when the first phrase arrives.
    let first = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap();
    assert_eq!(first, Some(Event::Text(FOX.into())));
    record(&audio, &speech("meeting", MEETING)).await;
    audio.finish();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.text, format!("{FOX} {MEETING}"));
    assert!(outcome.diagnostics.is_empty());

    // Cancel in the middle of a phrase, then start again.
    let (audio, operation) = client
        .transcribe_live(profile.clone(), Default::default())
        .await
        .unwrap();
    record(&audio, &speech("cancelled", MEETING)).await;
    assert_eq!(operation.cancel().await.status, FinalStatus::Uncertain);
    assert!(audio.send(vec![0]).await.is_err());
    let mut attempts = 0;
    let outcome = loop {
        attempts += 1;
        let (audio, operation) = client
            .transcribe_live(profile.clone(), Default::default())
            .await
            .unwrap();
        audio.finish();
        let outcome = operation.result().await;
        // The server frees the model once its current decode ends.
        if outcome.status != FinalStatus::Rejected || attempts == 10 {
            break outcome;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    println!("restarted after a cancel on attempt {attempts}");
}

#[tokio::test]
#[ignore = "records for 31 minutes on a caller-managed oMLX server with Qwen3-ASR"]
async fn reference_omlx_long_live_transcription() {
    let server: u64 = std::env::var("ALT_AI_OMLX_PID")
        .expect("set ALT_AI_OMLX_PID to the server process")
        .parse()
        .unwrap();
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let mut profile = reference_profile(SPEECH_MODEL.into());
    profile.limits.wall_time.default = Duration::from_secs(4 * 3600);
    profile.limits.wall_time.ceiling = Duration::from_secs(4 * 3600);
    let (audio, operation) = client
        .transcribe_live(profile, Default::default())
        .await
        .unwrap();
    let round = [
        speech("fox", FOX),
        silence(12),
        speech("meeting", MEETING),
        silence(3),
    ]
    .concat();
    let usage = || (memory(std::process::id().into()), memory(server));
    let started = std::time::Instant::now();
    let mut rounds = 0;
    while started.elapsed() < Duration::from_secs(31 * 60) {
        record(&audio, &round).await;
        rounds += 1;
        if rounds == 1 || rounds % 20 == 0 {
            let (client, server) = usage();
            let minutes = started.elapsed().as_secs() / 60;
            println!("minute {minutes}: client {client} MiB, server {server} MiB");
        }
    }
    let finished = std::time::Instant::now();
    audio.finish();
    let outcome = operation.result().await;
    let (client, server) = usage();
    println!(
        "{rounds} rounds in {:?}, {:?} from finish to result, client {client} MiB, server {server} MiB",
        outcome.timings.total,
        finished.elapsed(),
    );
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert!(outcome.diagnostics.is_empty(), "{outcome:?}");
    assert!(outcome.timings.total > Duration::from_secs(30 * 60));
    let heard = [FOX, MEETING].map(|phrase| outcome.text.matches(phrase).count());
    println!("exact phrases heard: {heard:?} of {rounds}");
    assert!(heard.iter().all(|heard| heard * 10 >= rounds * 9));
}

#[tokio::test]
#[ignore = "requires loopback oMLX with Qwen3-ASR and macOS speech"]
async fn reference_omlx_file_transcription() {
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let profile = reference_profile(SPEECH_MODEL.into());
    let wav = speech_wav("file", FOX);
    let start = std::time::Instant::now();
    let operation = client
        .transcribe_file(profile, wav, Default::default())
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    let mut text = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            if text.is_empty() {
                eprintln!("first delta {:?}", start.elapsed());
            }
            text.push_str(&delta);
        }
    }
    let outcome = operation.result().await;
    eprintln!("completion {:?}", start.elapsed());
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(text, FOX);
    assert_eq!(outcome.text, FOX);
    assert!(outcome.effective_model.is_none());
}

#[tokio::test]
#[ignore = "requires loopback oMLX with Qwen3-ASR and macOS speech"]
async fn reference_omlx_file_transcription_prompt() {
    let client = Client::with_credentials(Arc::new(InferenceKey));
    let profile = reference_profile(SPEECH_MODEL.into());
    let wav = speech_wav(
        "file-prompt",
        "Martin Odegaard sends the ball to Dominik Szoboszlai before Arsenal attack.",
    );
    let mut options = FileTranscriptionOptions::default();
    options.language = Some("en".into());
    for prompt in [None, Some("Football commentary. Arsenal vs. Liverpool. Players: Martin Ødegaard, Dominik Szoboszlai.".into())] {
        let prompted = prompt.is_some();
        options.prompt = prompt;
        let operation = client.transcribe_file(profile.clone(), wav.clone(), options.clone()).await.unwrap();
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(!outcome.text.trim().is_empty());
        eprintln!("prompted={prompted} transcript={}", outcome.text);
    }
}
