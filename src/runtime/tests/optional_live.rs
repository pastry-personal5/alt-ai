//! Opt-in public connector checks for exact optional capability scopes.
use super::*;
use crate::{ProviderOptions, ReasoningEffort, media::RED_PNG as RED, testing::FixtureDirs};
use serde_json::json;
use std::{env, path::PathBuf};

fn codex_profile(dirs: &FixtureDirs, persistent: bool) -> Profile {
    let required = |name| PathBuf::from(env::var_os(name).expect(name));
    Profile {
        id: "codex-optional-live".into(),
        revision: 1,
        model: "gpt-5.6-luna".into(),
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable: required("ALT_AI_CODEX_BIN"),
                search_path: env::split_paths(&env::var_os("PATH").unwrap()).collect(),
                workspace: dirs.first.clone(),
                login_home: required("HOME"),
                environment: BTreeMap::new(),
                credential: None,
                policy: CliPolicy {
                    allow_persistence: persistent,
                    ..CliPolicy::default()
                },
            },
            home: Some(required("ALT_AI_CODEX_HOME")),
            filesystem: None,
        }),
        limits: Limits {
            no_progress: Duration::from_secs(90),
            ..Limits::default()
        },
    }
}

fn text_request(prompt: &str) -> Request {
    Request {
        options: ProviderOptions::Codex(CodexOptions {
            reasoning_effort: Some(ReasoningEffort::Low),
        }),
        ..Request::text(prompt)
    }
}

async fn schema(client: &Client, profile: Profile, request: Request) {
    let report = client.check(&profile).await;
    assert!(
        report
            .capabilities
            .contains(&(Capability::StructuredOutput, CapabilityStatus::Verified)),
        "{report:?}"
    );
    let operation = client.run(profile.clone(), request.clone()).await.unwrap();
    let mut events = operation.events().unwrap();
    let mut provisional = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            provisional.push_str(&delta);
        }
    }
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(
        outcome.effective_model.as_deref(),
        Some(profile.model.as_str())
    );
    assert_eq!(outcome.structured, Some(json!({"marker":"SYNTHETIC"})));
    assert_eq!(serde_json::from_str(&provisional).ok(), outcome.structured);
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.structured, Some(json!({"marker":"SYNTHETIC"})));
}

fn schema_output() -> OutputMode {
    OutputMode::JsonSchema(json!({
        "type":"object","properties":{"marker":{"type":"string","enum":["SYNTHETIC"]}},
        "required":["marker"],"additionalProperties":false
    }))
}

#[tokio::test]
#[ignore = "live Codex inference"]
async fn codex_schema_live() {
    let dirs = FixtureDirs::new();
    schema(
        &Client::new(),
        codex_profile(&dirs, false),
        Request {
            output: schema_output(),
            ..text_request("Return the schema object with marker SYNTHETIC.")
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "live Codex inference"]
async fn codex_images_live() {
    let dirs = FixtureDirs::new();
    let profile = codex_profile(&dirs, false);
    let client = Client::new();
    let report = client.check(&profile).await;
    assert!(
        report
            .capabilities
            .contains(&(Capability::ImageInput, CapabilityStatus::Verified)),
        "{report:?}"
    );
    for (bytes, color) in [(RED, "red"), (BLUE, "blue")] {
        let mut request =
            text_request("What single color fills the attached image? Reply with the color only.");
        request.messages[0].parts.push(Part::Image {
            bytes: bytes.to_vec(),
            media_type: "image/png".into(),
        });
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(
            outcome.effective_model.as_deref(),
            Some(profile.model.as_str())
        );
        assert_eq!(
            outcome
                .text
                .trim()
                .trim_end_matches('.')
                .to_ascii_lowercase(),
            color
        );
    }
    let mut request = text_request(
        "Reply with the first and second image colors in order, separated by a comma.",
    );
    for bytes in [BLUE, RED] {
        request.messages[0].parts.push(Part::Image {
            bytes: bytes.to_vec(),
            media_type: "image/png".into(),
        });
    }
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    let tokens = outcome.text.to_ascii_lowercase();
    assert!(
        tokens
            .find("blue")
            .zip(tokens.find("red"))
            .is_some_and(|(first, second)| first < second)
    );
}

#[tokio::test]
#[ignore = "live Codex inference and retained synthetic conversations"]
async fn codex_retained_live() {
    let dirs = FixtureDirs::new();
    let profile = codex_profile(&dirs, true);
    let client = Client::new();
    let report = client.check(&profile).await;
    assert!(
        report
            .capabilities
            .contains(&(Capability::NativeSession, CapabilityStatus::Verified)),
        "{report:?}"
    );
    let pinned = profile.model.clone();
    let mut profile = profile;
    profile.model = "unqualified-default".into();
    let session = client
        .start_session(
            profile.clone(),
            SessionOptions {
                persistent: true,
                model: Some(pinned.clone()),
            },
        )
        .await
        .unwrap();
    let seeded = session
        .run(text_request(
            "Remember marker AZURE-TULIP-28 in this conversation. Reply only OK.",
        ))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(seeded.status, FinalStatus::Completed, "{seeded:?}");
    assert_eq!(seeded.effective_model.as_deref(), Some(pinned.as_str()));
    let handle = session.handle().unwrap();
    drop(session);
    let session = client
        .clone()
        .resume_session(profile.clone(), handle.clone())
        .await
        .unwrap();
    assert!(session.handle().unwrap() == handle);
    let prompt = "Reply only with the exact marker I asked you to remember. If absent, reply NONE.";
    let remembered = session
        .run(text_request(prompt))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(remembered.status, FinalStatus::Completed, "{remembered:?}");
    assert!(remembered.text.contains("AZURE-TULIP-28"));
    if report
        .capabilities
        .contains(&(Capability::Compaction, CapabilityStatus::Verified))
    {
        let compacted = session.compact(CompactOptions::default()).await.unwrap();
        assert_eq!(
            compacted.outcome.status,
            FinalStatus::Completed,
            "{:?}",
            compacted.outcome
        );
        let remembered = session
            .run(text_request(prompt))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(remembered.status, FinalStatus::Completed, "{remembered:?}");
        assert!(remembered.text.contains("AZURE-TULIP-28"));
    }
    let replacement = session.clear().await.unwrap();
    assert!(replacement.handle().unwrap() != handle);
    let fresh = replacement
        .run(text_request(prompt))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(fresh.status, FinalStatus::Completed, "{fresh:?}");
    assert!(fresh.text.contains("NONE"));
    let operation = replacement
        .run(text_request("Count from 1 to 600, one number per line."))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    timeout(Duration::from_secs(60), async {
        while let Some(event) = events.recv().await {
            if matches!(event, Event::Text(_)) {
                return;
            }
        }
        panic!("retained operation reached the terminal before text");
    })
    .await
    .unwrap();
    operation.cancel().await;
    let stopped = operation.result().await;
    assert!(
        matches!(
            stopped.status,
            FinalStatus::Cancelled | FinalStatus::Completed
        ),
        "{stopped:?}"
    );
    assert_eq!(stopped.provider_status, Some(stopped.status));
    assert!(
        !stopped.diagnostics.contains(&Diagnostic::CleanupFailed),
        "{stopped:?}"
    );
}

#[tokio::test]
#[ignore = "live reference Ollama endpoint"]
async fn ollama_images_live() {
    let profile = Profile {
        id: "ollama-optional-live".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: "http://127.0.0.1:8186".into(),
            credential: None,
        }),
        limits: Limits::default(),
    };
    let client = Client::new();
    let report = client.check(&profile).await;
    assert!(
        report
            .capabilities
            .contains(&(Capability::ImageInput, CapabilityStatus::Verified)),
        "{report:?}"
    );
    let qualified = profile.model.clone();
    let mut profile = profile;
    profile.model = "unqualified-default".into();
    for (bytes, color) in [(RED, "red"), (BLUE, "blue")] {
        let mut request = Request {
            model: Some(qualified.clone()),
            options: ProviderOptions::Ollama(OllamaOptions {
                think: Some(false),
                prediction_limit: Some(24),
            }),
            ..Request::text(
                "What single color fills the attached image? Reply with the color only.",
            )
        };
        request.messages[0].parts.push(Part::Image {
            bytes: bytes.to_vec(),
            media_type: "image/png".into(),
        });
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.requested_model, qualified);
        assert_eq!(outcome.effective_model.as_deref(), Some(qualified.as_str()));
        assert_eq!(
            outcome
                .text
                .trim()
                .trim_end_matches('.')
                .to_ascii_lowercase(),
            color
        );
    }
}

const BLUE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 32, 8, 2,
    0, 0, 0, 252, 24, 237, 163, 0, 0, 0, 38, 73, 68, 65, 84, 120, 156, 237, 205, 177, 9, 0, 0, 8,
    192, 176, 254, 255, 180, 94, 225, 32, 4, 178, 167, 154, 99, 2, 129, 64, 32, 16, 8, 4, 2, 129,
    224, 73, 176, 58, 75, 252, 46, 110, 254, 205, 142, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

#[tokio::test]
#[ignore = "requires Codex App Server login and uses one low-effort live turn"]
async fn codex_model_list_and_selection_live() {
    let dirs = FixtureDirs::new();
    // A different profile model proves the listed override selects the turn's model.
    let mut profile = codex_profile(&dirs, false);
    profile.model = "gpt-6-luna".into();
    let client = Client::new();
    let models = client.list_models(&profile).await.unwrap();
    assert!(
        models.iter().any(|model| model.model == profile.model),
        "{models:?}"
    );
    let luna = models
        .iter()
        .find(|model| model.model == "gpt-5.6-luna")
        .expect("listed live model");
    let crate::ModelReasoning::Codex { supported, .. } = &luna.reasoning else {
        panic!("{luna:?}");
    };
    assert!(supported.contains(&ReasoningEffort::Low), "{luna:?}");
    let request = Request {
        model: Some(luna.model.clone()),
        options: ProviderOptions::Codex(CodexOptions {
            reasoning_effort: Some(ReasoningEffort::Low),
        }),
        ..Request::text("Reply with the single word SYNTHETIC.")
    };
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.effective_model.as_deref(), Some("gpt-5.6-luna"));
}
