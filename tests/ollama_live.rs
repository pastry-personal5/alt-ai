use alt_ai::{
    Capability, CapabilityStatus, Client, ConnectorConfig, Diagnostic, Event, FinalStatus, Limits,
    OllamaConfig, Profile, ProviderOptions, Request, StageStatus, TimeBudget,
};
use serde_json::{Value, json};
use std::{
    future::{Future, poll_fn},
    task::Poll,
    time::{Duration, Instant},
};

const ENDPOINT: &str = "http://127.0.0.1:8186";
const MODEL: &str = "qwen3.6:35b-a3b";
const WALL: Duration = Duration::from_secs(120);

fn profile() -> Profile {
    Profile {
        id: "ollama-loopback-r1".into(),
        revision: 1,
        model: MODEL.into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: ENDPOINT.into(),
            credential: None,
        }),
        limits: Limits {
            startup: Duration::from_secs(15),
            no_progress: Duration::from_secs(90),
            wall_time: TimeBudget {
                default: WALL,
                ceiling: WALL,
            },
            ..Limits::default()
        },
    }
}

fn request(text: &str, think: Option<bool>, limit: u32) -> Request {
    Request {
        options: ProviderOptions::Ollama {
            model: None,
            think,
            prediction_limit: Some(limit),
        },
        ..Request::text(text)
    }
}

async fn probe() {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(WALL)
        .build()
        .unwrap();
    let body = client
        .get(format!("{ENDPOINT}/api/ps"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let models: Value = serde_json::from_slice(&body).unwrap();
    let loaded = models["models"].as_array().unwrap().iter().any(|model| {
        model["name"].as_str() == Some(MODEL) || model["model"].as_str() == Some(MODEL)
    });
    let start = Instant::now();
    let mut response = client
        .post(format!("{ENDPOINT}/api/chat"))
        .header("content-type", "application/json")
        .body(
            json!({
                "model": MODEL, "stream": true, "think": false,
                "options": {"num_predict": 16},
                "messages": [{"role": "user", "content": "Reply with exactly the word READY."}]
            })
            .to_string(),
        )
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    println!(
        "reference model initially loaded {loaded}, direct chat time to headers {:?}",
        start.elapsed()
    );
    while response.chunk().await.unwrap().is_some() {}
}

#[tokio::test]
#[ignore = "requires the reference Ollama endpoint and model"]
async fn reference_ollama_connector() {
    let client = Client::new();
    let profile = profile();
    let report = client.check(&profile).await;
    assert_eq!(report.configuration, StageStatus::Passed);
    assert_eq!(report.transport, StageStatus::Passed);
    assert_eq!(report.authentication, StageStatus::Inapplicable);
    assert_eq!(report.model, StageStatus::Passed);
    assert_eq!(report.inference, StageStatus::Unknown);
    assert!(
        report
            .capabilities
            .contains(&(Capability::NativeSession, CapabilityStatus::Unsupported))
    );
    println!(
        "server version {}, model {MODEL}, profile {}",
        report.provider_version.unwrap(),
        profile.id
    );

    let operation = client
        .run(
            profile.clone(),
            request("Reply with exactly the word READY.", Some(false), 32),
        )
        .await
        .unwrap();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.connector, alt_ai::ConnectorId::OllamaChat);
    assert_eq!(outcome.profile_revision, profile.revision);
    assert_eq!(outcome.effective_model.as_deref(), Some(MODEL));
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert!(outcome.provider_timings.is_some());
    assert!(outcome.timings.turn.is_some());
    assert!(outcome.timings.finalization.is_some());
    assert!(outcome.timings.cleanup.is_some());
    assert!(outcome.text.contains("READY"));
    println!("one-shot {outcome:?}");

    check_stream(&client, &profile, Some(false)).await;

    let long = client
        .run(
            profile.clone(),
            request(
                "List the integers from 1 to 5000 in order, each on a separate line.",
                Some(false),
                2048,
            ),
        )
        .await
        .unwrap();
    let short = client
        .run(
            profile.clone(),
            request("Reply with exactly the word READY.", Some(false), 32),
        )
        .await
        .unwrap();
    let mut events = long.events().unwrap();
    tokio::time::timeout(WALL, async {
        loop {
            match events.recv().await {
                Some(Event::Text(text)) if !text.is_empty() => break,
                Some(_) => {}
                None => panic!("long stream ended before cancellation"),
            }
        }
    })
    .await
    .unwrap();
    let (cancelled, survivor) = tokio::join!(long.cancel(), short.result());
    assert_eq!(cancelled.status, FinalStatus::Uncertain);
    let stopped = long.result().await;
    assert!(stopped.provider_status.is_none());
    assert!(stopped.timings.cleanup.is_some());
    assert!(stopped.timings.turn.is_none());
    assert!(stopped.provider_timings.is_none());
    assert_eq!(survivor.status, FinalStatus::Completed, "{survivor:?}");
    assert!(survivor.text.contains("READY"));
    println!("concurrent cancellation {stopped:?}, other stream {survivor:?}");
}

async fn check_stream(client: &Client, profile: &Profile, think: Option<bool>) {
    let prompt = if think.is_some() {
        "Start with READY on its own line, then list the integers 1 through 20 separated by commas."
    } else {
        "Reply with exactly the word READY."
    };
    let operation = client
        .run(profile.clone(), request(prompt, think, 512))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    let delivery = async {
        let mut text = String::new();
        let mut thinking_progress = false;
        while let Some(event) = events.recv().await {
            match event {
                Event::Text(delta) => {
                    if think.is_some() && text.is_empty() {
                        let mut result = std::pin::pin!(operation.result());
                        let provisional =
                            poll_fn(|cx| Poll::Ready(result.as_mut().poll(cx).is_pending())).await;
                        assert!(provisional, "the first text must precede the final outcome");
                    }
                    text.push_str(&delta);
                }
                Event::Progress => thinking_progress = true,
                Event::Tool { .. } => panic!("unexpected tool event"),
                _ => {}
            }
        }
        (text, thinking_progress)
    };
    let ((text, thinking_progress), outcome) = tokio::join!(biased; delivery, operation.result());
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert!(!outcome.diagnostics.contains(&Diagnostic::EventOverflow));
    assert_eq!(text, outcome.text);
    assert!(text.contains("READY"));
    assert!(!text.contains("<think>"));
    println!("stream think={think:?}, progress={thinking_progress}, {outcome:?}");
}

#[tokio::test]
#[ignore = "requires the reference Ollama endpoint and model"]
async fn reference_ollama_additional_checks() {
    probe().await;
    let client = Client::new();
    let profile = profile();
    check_stream(&client, &profile, None).await;

    let limited = client
        .run(
            profile.clone(),
            request(
                "List the integers from 1 to 5000 in order, each on a separate line.",
                Some(false),
                1,
            ),
        )
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(limited.status, FinalStatus::Incomplete, "{limited:?}");
    assert_eq!(limited.provider_status, Some(FinalStatus::Incomplete));

    let mut missing = profile;
    missing.model = "alt-ai-synthetic-missing-model:fixture".into();
    let missing = client
        .run(missing, request("Reply with one word.", Some(false), 4))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(missing.status, FinalStatus::Rejected);
    assert!(missing.diagnostics.contains(&Diagnostic::ModelUnavailable));
    println!(
        "prediction limit {:?}, missing model {:?}",
        limited.status, missing.status
    );
}

#[tokio::test]
#[ignore = "requires the reference Ollama endpoint and model"]
async fn ollama_model_list_and_selection_live() {
    let client = Client::new();
    let mut profile = profile();
    let models = client.list_models(&profile).await.unwrap();
    let listed = models
        .iter()
        .find(|model| model.model == MODEL)
        .unwrap_or_else(|| panic!("{models:?}"));
    // An unavailable default proves that the listed override selected the model.
    profile.model = "alt-ai-synthetic-missing-model:fixture".into();
    let mut selected = request("Reply with one word.", Some(false), 16);
    let ProviderOptions::Ollama { model, .. } = &mut selected.options else {
        unreachable!();
    };
    *model = Some(listed.model.clone());
    let outcome = client.run(profile, selected).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.effective_model.as_deref(), Some(MODEL));
    println!("listed {models:?}");
}
