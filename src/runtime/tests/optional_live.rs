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
                reasoning_effort: None,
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
#[ignore = "requires a cloud-disabled Ollama server and a qualified local Qwen manifest"]
async fn ollama_local_jpeg_live() {
    let endpoint = env::var("ALT_AI_LOCAL_OLLAMA_ENDPOINT").expect("ALT_AI_LOCAL_OLLAMA_ENDPOINT");
    let profile = Profile {
        id: "ollama-local-jpeg-live".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::OllamaLocal { endpoint },
        limits: Limits {
            no_progress: Duration::from_secs(90),
            ..Limits::default()
        },
    };
    let client = Client::new();
    let checked = client.check(&profile).await;
    assert!(
        checked
            .capabilities
            .contains(&(Capability::ImageInput, CapabilityStatus::Verified)),
        "{checked:?}"
    );
    let mut request = Request {
        options: ProviderOptions::OllamaLocal(crate::OllamaLocalOptions::new(
            8192, 0, false, 40, 0.0,
        )),
        ..Request::text("What color and shape appear in the center? Reply with two words.")
    };
    request.messages[0].parts.push(
        Part::jpeg(include_bytes!("../../../tests/fixtures/ollama/red-circle.jpg").as_slice())
            .unwrap(),
    );
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    let model = outcome.effective_model.as_deref().unwrap();
    assert_eq!(
        model.strip_suffix(":local").unwrap_or(model),
        "qwen3.6:35b-a3b"
    );
    let text = outcome
        .text
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    assert_eq!(text, "red circle");
}

#[tokio::test]
#[ignore = "requires a cloud-disabled Ollama server and the installed qualified Qwen manifest"]
async fn ollama_local_png_and_webp_live() {
    let lossy_webp = include_bytes!("../../../tests/fixtures/ollama/red-circle.webp");
    let lossless_webp = include_bytes!("../../../tests/fixtures/ollama/blue-squares.webp");
    let mut cases = local_png_cases();
    cases.push((Part::webp(lossy_webp.as_slice()), "red circle 1"));
    cases.push((Part::webp(lossless_webp.as_slice()), "blue square 2"));
    ollama_local_images(cases).await;
}

#[tokio::test]
#[ignore = "requires a cloud-disabled Ollama server with either qualified Qwen manifest"]
async fn ollama_local_png_live() {
    ollama_local_images(local_png_cases()).await;
}

fn local_png_cases() -> Vec<(Result<Part, crate::Error>, &'static str)> {
    let red_png = include_bytes!("../../../tests/fixtures/codex/shape-a.png");
    let blue_png = include_bytes!("../../../tests/fixtures/codex/shape-b.png");
    vec![
        (Part::png(red_png.as_slice()), "red circle 1"),
        (Part::png(blue_png.as_slice()), "blue square 2"),
    ]
}

async fn ollama_local_images(cases: Vec<(Result<Part, crate::Error>, &'static str)>) {
    let endpoint = env::var("ALT_AI_LOCAL_OLLAMA_ENDPOINT").expect("ALT_AI_LOCAL_OLLAMA_ENDPOINT");
    let profile = Profile {
        id: "ollama-local-images-live".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::OllamaLocal { endpoint },
        limits: Limits {
            no_progress: Duration::from_secs(90),
            ..Limits::default()
        },
    };
    let client = Client::new();
    let report = client.capabilities(&profile, None).await.unwrap();
    for (image, expected) in cases {
        let image = image.unwrap();
        let Part::Image { media_type, .. } = &image else {
            unreachable!("image constructors create image parts")
        };
        let options =
            ProviderOptions::OllamaLocal(crate::OllamaLocalOptions::new(8192, 300, false, 40, 0.0));
        let mut shape = RequestShape::new(
            OperationShape::OneShot,
            vec![MessageShape::new(
                Role::User,
                vec![
                    PartShape::Text,
                    PartShape::Image {
                        media_type: media_type.clone(),
                    },
                ],
            )],
        );
        shape.options = options.clone();
        assert_eq!(report.support(&shape), Ok(Support::Verified));
        let mut request = Request::text(
            "Report the fill color, shape name, and number of shapes. Use lowercase singular words and a number.",
        );
        request.options = options;
        request.messages[0].parts.push(image);
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        let model = outcome.effective_model.as_deref().unwrap();
        assert_eq!(model.strip_suffix(":local").unwrap_or(model), profile.model);
        assert_eq!(outcome.text.trim().trim_end_matches('.'), expected);
    }
}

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

/// Inspects all six profiles against the installed providers. Sends no prompt.
#[tokio::test]
#[ignore = "needs the installed CLIs, pinned builds, and reference Ollama endpoint"]
async fn inspects_every_profile_live() {
    use crate::{MessageShape, OperationShape, PartShape, RequestShape, Support};
    let required = |name| PathBuf::from(env::var_os(name).expect(name));
    let dirs = FixtureDirs::new();
    let client = Client::new();
    let shape = |image: Option<&str>, json_schema| {
        let mut parts = vec![PartShape::Text];
        parts.extend(image.map(|kind| PartShape::Image {
            media_type: kind.into(),
        }));
        RequestShape {
            json_schema,
            ..RequestShape::new(
                OperationShape::OneShot,
                vec![MessageShape::new(Role::User, parts)],
            )
        }
    };
    let text = shape(None, false);
    let png = shape(Some("image/png"), false);
    let schema = shape(None, true);
    let inspect = async |profile: &Profile| {
        let started = std::time::Instant::now();
        let report = client.capabilities(profile, None).await.unwrap();
        println!("{:?} {report:?}", started.elapsed());
        assert_eq!(report.check.transport, StageStatus::Passed);
        report
    };

    let codex = inspect(&codex_profile(&dirs, true)).await;
    for shape in [&text, &png, &schema] {
        assert!(matches!(
            codex.support(shape),
            Ok(Support::Baseline | Support::Verified)
        ));
    }
    assert!(codex.image_input.unwrap().supported);

    let cli = |executable: PathBuf, config: fn(CliConfig) -> ConnectorConfig, model: &str| {
        let mut profile = crate::testing::cli_profile(&dirs, config, &executable);
        profile.model = model.into();
        let (ConnectorConfig::Claude(crate::ClaudeConfig { cli, .. })
        | ConnectorConfig::Qwen(cli)
        | ConnectorConfig::QwenHeadless(cli)) = &mut profile.config
        else {
            unreachable!()
        };
        cli.search_path = env::split_paths(&env::var_os("PATH").unwrap()).collect();
        cli.environment.clear();
        if model.starts_with("claude") {
            cli.login_home = required("HOME");
            cli.environment
                .insert("USER".into(), env::var_os("USER").unwrap());
        }
        profile
    };
    let claude = inspect(&cli(
        required("ALT_AI_LIVE_CLAUDE"),
        crate::testing::claude,
        "claude-sonnet-4-6",
    ))
    .await;
    assert_eq!(claude.support(&schema), Ok(Support::Verified));

    let model = "qwen3.6:35b-a3b";
    let mut acp = cli(required("ALT_AI_LIVE_QWEN"), ConnectorConfig::Qwen, model);
    let ConnectorConfig::Qwen(config) = &mut acp.config else {
        unreachable!()
    };
    crate::testing::use_local_qwen_inference(&dirs, config, model);
    let acp = inspect(&acp).await;
    assert_eq!(acp.check.model, StageStatus::Passed);
    assert_eq!(acp.support(&text), Ok(Support::Baseline));

    let headless = inspect(&cli(
        required("ALT_AI_LIVE_QWEN_HEADLESS"),
        ConnectorConfig::QwenHeadless,
        model,
    ))
    .await;
    assert_eq!(headless.support(&schema), Ok(Support::Verified));

    for local in [false, true] {
        let endpoint = "http://127.0.0.1:8186".to_owned();
        let report = inspect(&Profile {
            id: "ollama-inspect-live".into(),
            revision: 1,
            model: model.into(),
            config: if local {
                ConnectorConfig::OllamaLocal { endpoint }
            } else {
                ConnectorConfig::Ollama(OllamaConfig {
                    endpoint,
                    credential: None,
                })
            },
            limits: Limits::default(),
        })
        .await;
        assert!(report.image_input.unwrap().supported);
        let mut image = shape(Some(if local { "image/jpeg" } else { "image/png" }), false);
        if local {
            image.options = ProviderOptions::OllamaLocal(crate::OllamaLocalOptions::new(
                1024, 0, false, 16, 0.0,
            ));
        }
        assert_eq!(report.support(&image), Ok(Support::Verified));
    }
}

/// Four combined turns. Run the separate image and schema controls alongside this test.
#[tokio::test]
#[ignore = "live Codex inference"]
async fn codex_image_schema_live() {
    const SHAPES: [(&[u8], &str, &str, u64); 2] = [
        (
            include_bytes!("../../../tests/fixtures/codex/shape-a.png"),
            "red",
            "circle",
            1,
        ),
        (
            include_bytes!("../../../tests/fixtures/codex/shape-b.png"),
            "blue",
            "square",
            2,
        ),
    ];
    let dirs = FixtureDirs::new();
    let profile = codex_profile(&dirs, false);
    let client = Client::new();
    for (bytes, color, shape, count) in SHAPES {
        for stream in [true, false] {
            let mut request = text_request(
                "Report the fill color, the shape name and how many of that shape the image shows. \
                 Use lowercase singular words.",
            );
            request.messages[0].parts.push(Part::png(bytes).unwrap());
            request.output = OutputMode::JsonSchema(json!({"type":"object",
                "properties":{"color":{"type":"string"},"shape":{"type":"string"},
                    "count":{"type":"integer"}},
                "required":["color","shape","count"],"additionalProperties":false}));
            let operation = client.run(profile.clone(), request).await.unwrap();
            if stream {
                let mut events = operation.events().unwrap();
                while events.recv().await.is_some() {}
            }
            let outcome = operation.result().await;
            println!("stream={stream} {:?} {outcome:?}", outcome.structured);
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
            assert_eq!(outcome.effective_model.as_deref(), Some("gpt-5.6-luna"));
            assert_eq!(
                outcome.structured,
                Some(json!({"color":color,"shape":shape,"count":count}))
            );
        }
    }
}

/// Recall, isolation and cleanup on recorded Qwen Code sessions over local Ollama.
#[tokio::test]
#[ignore = "live stock Qwen Code over the reference Ollama endpoint"]
async fn qwen_retained_live() {
    const MODEL: &str = "qwen3.6:35b-a3b";
    let question =
        "Reply only with the exact marker I asked you to remember. If absent, reply NONE.";
    let dirs = FixtureDirs::new();
    let executable = PathBuf::from(env::var_os("ALT_AI_LIVE_QWEN").expect("ALT_AI_LIVE_QWEN"));
    let mut profile = crate::testing::cli_profile(&dirs, ConnectorConfig::Qwen, &executable);
    profile.model = MODEL.into();
    let ConnectorConfig::Qwen(cli) = &mut profile.config else {
        unreachable!()
    };
    cli.search_path = env::split_paths(&env::var_os("PATH").unwrap()).collect();
    cli.environment.clear();
    cli.policy.allow_persistence = true;
    crate::testing::use_local_qwen_inference(&dirs, cli, MODEL);
    crate::testing::record_live_processes(&dirs, cli);
    let projects = dirs.first.join("qwen-config/projects");
    let recordings = || {
        let mut found = Vec::new();
        for project in std::fs::read_dir(&projects).into_iter().flatten().flatten() {
            let chats = std::fs::read_dir(project.path().join("chats"));
            found.extend(
                chats
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|kind| kind == "jsonl")),
            );
        }
        found
    };
    let client = Client::new();
    let report = client.capabilities(&profile, None).await.unwrap();
    let retained_text = RequestShape::new(
        OperationShape::SessionTurn { persistent: true },
        vec![MessageShape::new(Role::User, vec![PartShape::Text])],
    );
    assert_eq!(report.support(&retained_text), Ok(Support::Verified));
    assert!(recordings().is_empty());
    let ask = async |session: &crate::Session, text: &str| {
        let outcome = session
            .run(Request::text(text))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        assert_eq!(outcome.requested_model, MODEL);
        assert_eq!(
            outcome.effective_model.as_deref(),
            Some("qwen3.6:35b-a3b(openai-responses)")
        );
        outcome.text.trim().trim_end_matches('.').to_owned()
    };

    // Permission to persist doesn't record a one-shot turn.
    let outcome = client
        .run(profile.clone(), Request::text("Reply only OK."))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert!(recordings().is_empty());

    let options = SessionOptions {
        persistent: true,
        ..SessionOptions::default()
    };
    let mut saved = Vec::new();
    for prefix in ["COPPER", "AZURE"] {
        let nanos = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
        let marker = format!("{prefix}-{:06}", nanos.subsec_micros());
        let session = client
            .start_session(profile.clone(), options.clone())
            .await
            .unwrap();
        let seed = format!("Remember marker {marker} in this conversation. Reply only OK.");
        ask(&session, &seed).await;
        saved.push((marker, session.handle().unwrap()));
    }
    assert_eq!(recordings().len(), 2);
    // Every process has exited, so the next turns load recorded history.
    crate::testing::assert_live_process_groups_cleaned(&dirs);
    for (marker, handle) in &saved {
        let session = client
            .clone()
            .resume_session(profile.clone(), handle.clone())
            .await
            .unwrap();
        assert_eq!(&ask(&session, question).await, marker);
    }
    // Two aliases of one conversation take turns.
    let (marker, handle) = &saved[0];
    let first = client
        .resume_session(profile.clone(), handle.clone())
        .await
        .unwrap();
    let second = client
        .resume_session(profile.clone(), handle.clone())
        .await
        .unwrap();
    let (left, right) = tokio::join!(ask(&first, question), ask(&second, question));
    assert_eq!((&left, &right), (marker, marker));

    let cleared = first.clear().await.unwrap();
    assert_eq!(ask(&cleared, question).await, "NONE");

    let operation = cleared
        .run(Request::text("Write a long story about a kite."))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    while let Some(event) = events.recv().await {
        if matches!(event, Event::Text(_)) {
            break;
        }
    }
    operation.cancel().await;
    let stopped = operation.result().await;
    assert_eq!(stopped.status, FinalStatus::Cancelled, "{stopped:?}");
    assert_eq!(stopped.provider_status, Some(FinalStatus::Cancelled));
    // The cancelled turn leaves the conversation usable.
    ask(&cleared, "Reply only OK.").await;
    assert_eq!(&ask(&second, question).await, marker);

    let mut denied = profile.clone();
    let ConnectorConfig::Qwen(cli) = &mut denied.config else {
        unreachable!()
    };
    cli.policy.allow_persistence = false;
    assert_eq!(
        client.resume_session(denied, handle.clone()).await.err(),
        Some(Error::SessionScopeMismatch)
    );
    for recording in recordings() {
        std::fs::remove_file(recording).unwrap();
    }
    assert_eq!(
        client.resume_session(profile, handle.clone()).await.err(),
        Some(Error::SessionUnavailable)
    );
    crate::testing::assert_live_process_groups_cleaned(&dirs);
}

const SHAPE_PROMPT: &str = "Report the fill color, shape name, and number of shapes. Use lowercase singular words and a number.";

fn webp_cases() -> [(Part, &'static str); 2] {
    let lossy = include_bytes!("../../../tests/fixtures/ollama/red-circle.webp");
    let lossless = include_bytes!("../../../tests/fixtures/ollama/blue-squares.webp");
    [
        (Part::webp(lossy.as_slice()).unwrap(), "red circle 1"),
        (Part::webp(lossless.as_slice()).unwrap(), "blue square 2"),
    ]
}

fn webp_shape(options: ProviderOptions) -> RequestShape {
    let mut shape = RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(
            Role::User,
            vec![
                PartShape::Text,
                PartShape::Image {
                    media_type: "image/webp".into(),
                },
            ],
        )],
    );
    shape.options = options;
    shape
}

#[tokio::test]
#[ignore = "live reference Ollama endpoint"]
async fn ollama_webp_live() {
    let profile = Profile {
        id: "ollama-webp-live".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: "http://127.0.0.1:8186".into(),
            credential: None,
        }),
        limits: Limits {
            no_progress: Duration::from_secs(90),
            ..Limits::default()
        },
    };
    let options = ProviderOptions::Ollama(OllamaOptions {
        think: Some(false),
        reasoning_effort: None,
        prediction_limit: Some(24),
    });
    let client = Client::new();
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(
        report.support(&webp_shape(options.clone())),
        Ok(Support::Verified)
    );
    for (image, expected) in webp_cases() {
        let mut request = Request {
            options: options.clone(),
            ..Request::text(SHAPE_PROMPT)
        };
        request.messages[0].parts.push(image);
        let outcome = client
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        // The streaming profile sets no temperature, so spacing varies between runs.
        let compact = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(
            compact(outcome.text.trim_end().trim_end_matches('.')),
            compact(expected),
            "{outcome:?}"
        );
    }
}

#[tokio::test]
#[ignore = "live Codex inference"]
async fn codex_webp_live() {
    let dirs = FixtureDirs::new();
    let profile = codex_profile(&dirs, false);
    let client = Client::new();
    let report = client.capabilities(&profile, None).await.unwrap();
    let options = text_request("").options;
    assert_eq!(
        report.support(&webp_shape(options.clone())),
        Ok(Support::Verified)
    );
    let mut schema = webp_shape(options);
    schema.json_schema = true;
    assert_ne!(report.support(&schema), Ok(Support::Verified));
    for (image, expected) in webp_cases() {
        let mut request = text_request(SHAPE_PROMPT);
        request.messages[0].parts.push(image);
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
            expected
        );
    }
}
