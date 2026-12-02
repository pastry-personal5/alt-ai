use alt_ai::{
    Capability, CapabilityStatus, Connector, Diagnostic, Event, FinalStatus, Limits,
    OllamaProfileConfig, Profile, ProfileConfig, ProviderOptions, Request, StageStatus, TimeBudget,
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
        config: ProfileConfig::Ollama(OllamaProfileConfig {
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
    probe().await;
    let connector = Connector::new();
    let profile = profile();
    let report = connector.check(&profile).await;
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

    let operation = connector
        .run_once(
            profile.clone(),
            request("Reply with exactly the word READY.", Some(false), 32),
        )
        .await
        .unwrap();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert!(outcome.text.contains("READY"));
    println!(
        "one-shot time to first text {:?}",
        outcome.timings.first_text.unwrap()
    );

    for think in [Some(false), None] {
        let prompt = if think.is_some() {
            "Start with READY on its own line, then list the integers 1 through 20 separated by commas."
        } else {
            "Reply with exactly the word READY."
        };
        let operation = connector
            .run_once(profile.clone(), request(prompt, think, 512))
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
                                poll_fn(|cx| Poll::Ready(result.as_mut().poll(cx).is_pending()))
                                    .await;
                            assert!(provisional, "the first text must precede the final outcome");
                        }
                        text.push_str(&delta);
                    }
                    Event::Progress => thinking_progress = true,
                    Event::Tool { .. } => panic!("unexpected tool event"),
                }
            }
            (text, thinking_progress)
        };
        let ((text, thinking_progress), outcome) =
            tokio::join!(biased; delivery, operation.result());
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(!outcome.diagnostics.contains(&Diagnostic::EventOverflow));
        assert_eq!(text, outcome.text);
        assert!(text.contains("READY"));
        assert!(!text.contains("<think>"));
        println!(
            "stream think={think:?}, progress={thinking_progress}, time to first text {:?}",
            outcome.timings.first_text.unwrap()
        );
    }

    let long = connector
        .run_once(
            profile.clone(),
            request(
                "List the integers from 1 to 5000 in order, each on a separate line.",
                Some(false),
                2048,
            ),
        )
        .await
        .unwrap();
    let short = connector
        .run_once(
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
    assert!(long.result().await.provider_status.is_none());
    assert_eq!(survivor.status, FinalStatus::Completed, "{survivor:?}");
    assert!(survivor.text.contains("READY"));
    println!(
        "concurrent cancellation {:?}, other stream {:?}",
        cancelled.status, survivor.status
    );

    let limited = connector
        .run_once(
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
    let missing = connector
        .run_once(missing, request("Reply with one word.", Some(false), 4))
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
