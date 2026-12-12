//! Combined recognition, and the test-only retained worker prototype.
use super::*;
use crate::{
    SessionOptions,
    testing::{PeakMemory, descendants, timed},
};
use std::sync::atomic::{AtomicUsize, Ordering};

const MODEL: &str = "gpt-5.6-luna";
const CIRCLE: &[u8] = include_bytes!("../../../../tests/fixtures/codex/shape-a.png");

fn combined_request() -> Request {
    let mut request = Request::text("Describe the shapes.");
    request.messages[0].parts.push(Part::png(CIRCLE).unwrap());
    request.output = OutputMode::JsonSchema(json!({"type":"object",
        "properties":{"color":{"type":"string"}},"required":["color"],
        "additionalProperties":false}));
    request.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::Low),
    });
    request
}

#[tokio::test]
async fn codex_image_with_schema_sends_one_exact_turn_and_checks_the_result() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    profile.model = MODEL.into();
    let valid = json!({"color":"red"});
    for case in ["valid", "rerouted", "mismatched", "invalid", "provisional"] {
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let answer = valid.to_string();
        let provider = tokio::spawn(async move {
            inspected(&mut launches, "alt-ai/0.172.0", json!({"model":MODEL})).await;
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare(MODEL, "thread").await;
            let start = peer.expect("turn/start").await;
            let request = combined_request();
            let OutputMode::JsonSchema(schema) = request.output else {
                unreachable!()
            };
            assert_eq!(
                start["params"],
                json!({"threadId":"thread","effort":"low","outputSchema":schema,"input":[
                    {"type":"text","text":"Describe the shapes."},
                    {"type":"image","url":format!(
                        "data:image/png;base64,{}", crate::media::base64(CIRCLE))}]})
            );
            peer.accept(&start, "turn").await;
            let scope = |data| scoped("thread", "turn", data);
            peer.notify(
                "item/agentMessage/delta",
                scope(json!({"itemId":"answer","phase":"final_answer","delta":answer})),
            )
            .await;
            if case == "rerouted" {
                peer.notify("model/rerouted", scope(json!({"toModel":"other"})))
                    .await;
            }
            if case != "provisional" {
                let text = if case == "invalid" { "{}" } else { &answer };
                peer.notify(
                    "item/completed",
                    scope(json!({"item":{"id":"answer","type":"agentMessage",
                        "phase":"final_answer","text":text}})),
                )
                .await;
            }
            let turn = if case == "mismatched" {
                "other"
            } else {
                "turn"
            };
            peer.complete("thread", turn, "completed").await;
        });
        let outcome = client
            .run(profile.clone(), combined_request())
            .await
            .unwrap()
            .result()
            .await;
        provider.await.unwrap();
        if case == "valid" {
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            assert_eq!(outcome.structured.as_ref(), Some(&valid));
        } else {
            assert_ne!(outcome.status, FinalStatus::Completed, "{case} {outcome:?}");
            assert_eq!(outcome.structured, None, "{case}");
        }
    }
}

#[tokio::test]
async fn codex_image_with_schema_rejects_every_other_request_before_a_turn() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    profile.model = MODEL.into();
    // Other layouts, and a second image, have no qualification.
    let mut reversed = combined_request();
    reversed.messages[0].parts.reverse();
    let mut extra = combined_request();
    extra.messages[0].parts.push(Part::png(CIRCLE).unwrap());
    let mut high_effort = combined_request();
    high_effort.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::High),
    });
    // These fail on content, not on evidence.
    let image = |media_type: &str, bytes: &[u8]| {
        let mut request = combined_request();
        request.messages[0].parts[1] = Part::Image {
            media_type: media_type.into(),
            bytes: bytes.into(),
        };
        request
    };
    let truncated = image("image/png", &CIRCLE[..20]);
    let wrong_type = image("image/jpeg", CIRCLE);
    for (request, limit, unqualified) in [
        (reversed, None, true),
        (extra, None, true),
        (high_effort, None, true),
        (truncated, None, false),
        (wrong_type, None, false),
        // Larger than the raw image and smaller than its encoded turn.
        (combined_request(), Some(CIRCLE.len() + 200), false),
    ] {
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let mut profile = profile.clone();
        if let Some(limit) = limit {
            profile.limits.request_bytes = limit;
        }
        let provider = tokio::spawn(async move {
            while let Some(mut peer) = launches.recv().await {
                let mut line = String::new();
                while peer.incoming.read_line(&mut line).await.unwrap() != 0 {
                    let message: Value = serde_json::from_str(&line).unwrap();
                    line.clear();
                    assert_ne!(message["method"], "turn/start");
                    let reply = match message["method"].as_str().unwrap() {
                        "initialize" => {
                            peer.notify(
                                "remoteControl/status/changed",
                                json!({"status":"disabled"}),
                            )
                            .await;
                            json!({"userAgent":"alt-ai/0.172.0"})
                        }
                        "account/read" => json!({"requiresOpenaiAuth":false}),
                        "model/list" => json!({"data":[{"model":MODEL}]}),
                        "hooks/list" => json!({"data":[{"errors":[],"hooks":[],
                            "cwd":message["params"]["cwds"][0]}]}),
                        "config/read" => json!({"config":{}}),
                        "thread/start" => json!({"cwd":message["params"]["cwd"],"model":MODEL,
                            "sandbox":{"type":"readOnly"},"approvalPolicy":"never",
                            "thread":{"ephemeral":true,"id":"thread"}}),
                        "mcpServerStatus/list" => json!({"data":[]}),
                        _ => continue,
                    };
                    peer.reply(&message, reply).await;
                }
            }
        });
        match client.run(profile, request).await {
            Err(error) => assert_eq!(
                matches!(error, Error::CapabilityCombinationUnavailable(_)),
                unqualified,
                "{error:?}"
            ),
            Ok(operation) => {
                let outcome = operation.result().await;
                assert!(!unqualified);
                assert_eq!(outcome.status, FinalStatus::Rejected, "{outcome:?}");
                assert_eq!(outcome.diagnostics, [Diagnostic::RequestLimit]);
            }
        }
        drop(client);
        provider.await.unwrap();
    }
}

fn retained_profile(dirs: &FixtureDirs) -> Profile {
    let mut profile = profile(dirs);
    profile.model = MODEL.into();
    let ConnectorConfig::Codex(config) = &mut profile.config else {
        unreachable!()
    };
    config.cli.policy.allow_persistence = true;
    profile
}

const PERSISTENT: SessionOptions = SessionOptions {
    model: None,
    persistent: true,
};

#[tokio::test]
async fn retained_workers_stay_with_their_session_and_reload_after_eviction() {
    let dirs = FixtureDirs::new();
    let (mut connector, mut launches) = fixture();
    let workers = Arc::<Pool>::default();
    connector.retained = Some(Arc::clone(&workers));
    let client = Client::test_connector(connector);
    let profile = retained_profile(&dirs);
    let provider = tokio::spawn(async move {
        async fn turn(peer: &mut Peer, thread: &str, conversation: Conversation<'_>) -> Value {
            peer.prepare_conversation(MODEL, thread, conversation).await;
            let start = peer.expect("turn/start").await;
            peer.accept(&start, "turn").await;
            start
        }
        let entry = || json!({"model":MODEL});
        // Opening each session runs its own check.
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        // Each turn also checks current evidence before dispatch.
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        let mut first = launches.recv().await.unwrap();
        first.initialize("alt-ai/0.172.0").await;
        turn(&mut first, "thread-a", Conversation::Retained).await;
        first.complete("thread-a", "turn", "completed").await;
        first.unsubscribe("thread-a").await;
        // The other session can't take the parked worker.
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        let mut second = launches.recv().await.unwrap();
        second.initialize("alt-ai/0.172.0").await;
        turn(&mut second, "thread-b", Conversation::Retained).await;
        second
            .notify(
                "item/agentMessage/delta",
                scoped(
                    "thread-b",
                    "turn",
                    json!({"itemId":"answer","phase":"final_answer",
                    "delta":"second session"}),
                ),
            )
            .await;
        let interrupt = second.expect("turn/interrupt").await;
        second.reply(&interrupt, json!({})).await;
        second.complete("thread-b", "turn", "interrupted").await;
        // Cancellation ends that worker and leaves the first one parked.
        second.closed().await;
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        let start = turn(&mut first, "thread-a", Conversation::Resume("thread-a")).await;
        assert_eq!(start["params"]["input"][0]["text"], "again");
        first.complete("thread-a", "turn", "completed").await;
        first.unsubscribe("thread-a").await;
        first.closed().await;
        // After eviction the same conversation reloads in a new process.
        inspected(&mut launches, "alt-ai/0.172.0", entry()).await;
        let mut reloaded = launches.recv().await.unwrap();
        reloaded.initialize("alt-ai/0.172.0").await;
        turn(&mut reloaded, "thread-a", Conversation::Resume("thread-a")).await;
        reloaded.complete("thread-a", "turn", "completed").await;
        reloaded.unsubscribe("thread-a").await;
        // Dropping the client drops the pool and its worker.
        reloaded.closed().await;
        assert!(launches.recv().await.is_none());
    });
    let first = client
        .start_session(profile.clone(), PERSISTENT)
        .await
        .unwrap();
    let second = client.start_session(profile, PERSISTENT).await.unwrap();
    let run = async |session: &crate::Session, text: &str| {
        let outcome = session
            .run(Request::text(text))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    };
    run(&first, "seed").await;
    let operation = second.run(Request::text("other")).await.unwrap();
    let mut events = operation.events().unwrap();
    assert_eq!(
        events.recv().await,
        Some(Event::Text("second session".into()))
    );
    operation.cancel().await;
    assert_eq!(operation.result().await.status, FinalStatus::Cancelled);
    run(&first, "again").await;
    workers.evict();
    run(&first, "reloaded").await;
    drop((first, second, client, workers));
    provider.await.unwrap();
}

/// Compares a fresh process per follow-up with a worker kept for the session.
///
/// Plan: ten pairs in two batches of five, alternating which arm runs first.
/// Each arm seeds its own session, so a pair costs four turns. Two reloads
/// after eviction bring the run to 42 turns.
#[tokio::test]
#[ignore = "live Codex inference, 42 turns and retained synthetic conversations"]
async fn codex_retained_worker_paired_live() {
    let mut turns = 0;
    for index in 0..10usize {
        for kept in [index % 2 == 0, index % 2 != 0] {
            let started = Instant::now();
            let dirs = FixtureDirs::new();
            let launched = Arc::new(AtomicUsize::new(0));
            let counter = Arc::clone(&launched);
            let workers = Arc::<Pool>::default();
            let client = Client::test_connector(Codex {
                launch: Arc::new(move |profile: &ResolvedProfile, model: Option<&str>| {
                    counter.fetch_add(1, Ordering::Relaxed);
                    let (profile, model) = (profile.clone(), model.map(str::to_owned));
                    Box::pin(async move { launch_worker(&profile, model.as_deref()).await })
                }),
                pool: Arc::default(),
                retained: kept.then(|| Arc::clone(&workers)),
            });
            let mut profile = retained_profile(&dirs);
            let ConnectorConfig::Codex(config) = &mut profile.config else {
                unreachable!()
            };
            let required = |name| std::path::PathBuf::from(std::env::var_os(name).expect(name));
            config.cli.executable = required("ALT_AI_CODEX_BIN");
            config.cli.login_home = required("HOME");
            config.cli.search_path =
                std::env::split_paths(&std::env::var_os("PATH").unwrap()).collect();
            config.home = Some(required("ALT_AI_CODEX_HOME"));
            profile.limits.no_progress = Duration::from_secs(90);
            let ask = |text: &str| Request {
                options: ProviderOptions::Codex(CodexOptions {
                    reasoning_effort: Some(ReasoningEffort::Low),
                }),
                ..Request::text(text)
            };
            let nanos = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
            let marker = format!("AZURE-{:09}", nanos.subsec_nanos());
            let session = client.start_session(profile, PERSISTENT).await.unwrap();
            let seed = format!("Remember marker {marker} in this conversation. Reply only OK.");
            let seeded = timed(session.run(ask(&seed))).await;
            turns += 1;
            let question =
                "Reply only with the exact marker I asked you to remember. If absent, reply NONE.";
            let setup_launches = launched.load(Ordering::Relaxed);
            let idle = descendants(std::process::id());
            let memory = PeakMemory::start(std::process::id());
            let answer = timed(session.run(ask(question))).await;
            let peak = memory.stop();
            turns += 1;
            let launches = launched.load(Ordering::Relaxed) - setup_launches;
            let mut reloaded = None;
            if kept && index % 5 == 0 {
                workers.evict();
                let before = launched.load(Ordering::Relaxed);
                let again = timed(session.run(ask(question))).await;
                turns += 1;
                reloaded = Some(
                    again.outcome.status == FinalStatus::Completed
                        && again.outcome.text.trim() == marker
                        // One readiness probe and one fresh worker for the turn.
                        && launched.load(Ordering::Relaxed) == before + 2,
                );
            }
            drop((session, client, workers));
            // Idle workers shut down in the background once their pool drops.
            let mut left = descendants(std::process::id()).0;
            for _ in 0..50 {
                if left == 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                left = descendants(std::process::id()).0;
            }
            println!(
                "SAMPLE {}",
                json!({"pair":index,"batch":index / 5,"kept":kept,"first_arm":kept == (index % 2 == 0),
                    "seeded":format!("{:?}", seeded.outcome.status),
                    "status":format!("{:?}", answer.outcome.status),
                    "correct":answer.outcome.text.trim() == marker,
                    "model":answer.outcome.effective_model,
                    "first_text_ms":answer.first_text.map(|time| time.as_millis() as u64),
                    "total_ms":answer.total.as_millis() as u64,
                    "startup_ms":answer.outcome.timings.startup.map(|time| time.as_millis() as u64),
                    "launches":launches,"setup_launches":setup_launches,
                    "arm_ms":started.elapsed().as_millis() as u64,
                    "idle_processes":idle.0,"idle_kib":idle.1,"peak_kib":peak,
                    "reloaded_after_eviction":reloaded,"processes_left":left,"turns":turns})
            );
        }
    }
}
