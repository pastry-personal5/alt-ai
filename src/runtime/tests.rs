mod inspect;
mod live;
mod measure_live;
mod optional_live;

use super::{
    admission::{MAX_ACTIVE_PER_ENDPOINT, MAX_ACTIVE_WORKERS},
    *,
};
use crate::testing::{capture_logs, run_isolated_test};
use crate::{CliConfig, CliPolicy, CodexConfig, ConnectorConfig, Limits, OllamaConfig};
use crate::{
    CompactOptions, Profile, SessionOptions,
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, SessionSetup,
        Task, WorkerKey,
    },
    profile::Scope,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::atomic::AtomicUsize,
};
use std::{sync::Mutex, time::Duration};
use tokio::{sync::Notify, time::timeout};

#[derive(Clone)]
enum Frame {
    ConnectorEvent(usize, Event),
    Structured(Value),
    Terminal(FinalStatus),
    WrongTerminal,
    RateLimit,
    Usage(Usage),
    Approval(bool, &'static str),
    Denied(Option<&'static str>),
    Violation,
    ReadError(Diagnostic),
    Ignored,
    AudioSent,
    Wait(Duration),
    WaitForStop,
    Notify(Arc<Notify>),
}

struct Script {
    main: Vec<Frame>,
    cleanup: Duration,
    stop: Duration,
}

impl Script {
    fn new(main: Vec<Frame>) -> Self {
        Self {
            main,
            cleanup: Duration::ZERO,
            stop: Duration::ZERO,
        }
    }
}

#[derive(Default)]
struct Peer {
    scripts: Mutex<VecDeque<Script>>,
    dispatches: Arc<AtomicUsize>,
    startup_delay: Duration,
    stop_on_open: Mutex<Option<watch::Sender<bool>>>,
    sessions: AtomicUsize,
    next_session_result: Mutex<Option<Result<String, Error>>>,
    scope: Mutex<Option<Scope>>,
    checks: AtomicUsize,
    version: Mutex<Option<String>>,
    id: Option<ConnectorId>,
    workers: Mutex<HashMap<WorkerKey, usize>>,
    approvals: Arc<Mutex<Vec<bool>>>,
}

impl Connector for Peer {
    fn id(&self) -> ConnectorId {
        self.id.unwrap_or(ConnectorId::OllamaChat)
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        let scope = self
            .scope
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| profile.scope.clone());
        let model = profile.profile.model.clone();
        let provider_version = self
            .version
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| "fixture-1".into());
        Box::pin(async move {
            self.checks.fetch_add(1, Ordering::Relaxed);
            ConnectorCheck {
                report: CheckReport {
                    transport: StageStatus::Passed,
                    provider_version: Some(provider_version),
                    ..CheckReport::default()
                },
                evidence: [
                    (Mode::OneShot, vec![Capability::StructuredOutput]),
                    (Mode::Retained, vec![Capability::NativeSession]),
                    (Mode::Nonpersistent, vec![Capability::NativeSession]),
                    (
                        Mode::Retained,
                        vec![Capability::Compaction, Capability::NativeSession],
                    ),
                ]
                .into_iter()
                .filter(|(mode, _)| *mode != Mode::OneShot || model == "fixture-model")
                .map(|(mode, capabilities)| CapabilityEvidence {
                    mode,
                    capabilities,
                    status: CapabilityStatus::Verified,
                    shape: None,
                    model: model.clone(),
                    provider_version: "fixture-1".into(),
                    scope: scope.clone(),
                    expires: Instant::now() + Duration::from_secs(600),
                })
                .collect(),
            }
        })
    }

    fn open(&self, work: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            assert_eq!(work.profile.profile.config.connector(), self.id());
            assert!(work.compact || work.audio.is_some() || !work.request.messages.is_empty());
            if let Some(id) = &work.native_session {
                assert!(id.provider_id().is_some_and(|id| !id.is_empty()));
            }
            if !self.startup_delay.is_zero() {
                tokio::time::sleep(self.startup_delay).await;
            }
            if let Some(stop) = self.stop_on_open.lock().unwrap().take() {
                stop.send_replace(true);
            }
            let mut workers = self.workers.lock().unwrap();
            let next_worker = workers.len();
            workers.entry(work.worker_key()).or_insert(next_worker);
            let script = self
                .scripts
                .lock()
                .unwrap()
                .pop_front()
                .ok_or(Diagnostic::TransportFailed)?;
            Ok(Box::new(Scripted {
                dispatches: Arc::clone(&self.dispatches),
                frames: script.main.into(),
                cleanup: script.cleanup,
                stop: script.stop,
                accepted: false,
                stopped: false,
                waiting_until: None,
                id: work.operation_id,
                model: if work.native_session.is_some()
                    || matches!(work.request.output, OutputMode::JsonSchema(_))
                {
                    work.model
                } else {
                    "fixture-model-effective".into()
                },
                approvals: Arc::clone(&self.approvals),
            }) as Box<dyn Exchange>)
        })
    }

    fn session(&self, work: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async move {
            if work.persistent {
                assert!(work.profile.policy().unwrap().allow_persistence);
            }
            let id = self.sessions.fetch_add(1, Ordering::Relaxed);
            if let Some(result) = self.next_session_result.lock().unwrap().take() {
                return result;
            }
            Ok(work.reference.unwrap_or_else(|| format!("session-{id}")))
        })
    }
}

struct Scripted {
    dispatches: Arc<AtomicUsize>,
    frames: VecDeque<Frame>,
    cleanup: Duration,
    stop: Duration,
    accepted: bool,
    stopped: bool,
    waiting_until: Option<Instant>,
    id: u64,
    model: String,
    approvals: Arc<Mutex<Vec<bool>>>,
}

impl Exchange for Scripted {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async move {
            if !self.accepted {
                self.dispatches.fetch_add(1, Ordering::Relaxed);
                self.accepted = true;
                return Ok(Some(ConnectorEvent {
                    bytes: 1,
                    kind: ConnectorEventKind::Accepted,
                }));
            }
            loop {
                let Some(frame) = self.frames.front() else {
                    return Ok(None);
                };
                let kind = match frame {
                    Frame::Wait(duration) => {
                        let until = *self
                            .waiting_until
                            .get_or_insert_with(|| Instant::now() + *duration);
                        tokio::time::sleep_until(until).await;
                        self.waiting_until = None;
                        self.frames.pop_front();
                        continue;
                    }
                    Frame::Notify(notification) => {
                        notification.notify_one();
                        self.frames.pop_front();
                        continue;
                    }
                    Frame::WaitForStop if !self.stopped => std::future::pending().await,
                    Frame::WaitForStop => {
                        self.frames.pop_front();
                        continue;
                    }
                    Frame::Terminal(status) => terminal(self.id, *status, None, &self.model),
                    Frame::WrongTerminal => {
                        terminal(self.id + 1, FinalStatus::Completed, None, &self.model)
                    }
                    Frame::RateLimit => terminal(
                        self.id,
                        FinalStatus::Failed,
                        Some(Diagnostic::RateLimited),
                        &self.model,
                    ),
                    Frame::Usage(usage) => ConnectorEventKind::Usage(*usage),
                    Frame::Structured(value) => ConnectorEventKind::Structured(value.clone()),
                    Frame::Approval(eligible, tool) => ConnectorEventKind::Approval {
                        eligible: *eligible,
                        tool: (*tool).to_owned(),
                    },
                    Frame::Denied(tool) => ConnectorEventKind::Denied {
                        tool: tool.map(str::to_owned),
                    },
                    Frame::Violation => ConnectorEventKind::Violation,
                    Frame::ReadError(error) => {
                        let error = *error;
                        self.frames.pop_front();
                        return Err(error);
                    }
                    Frame::Ignored => ConnectorEventKind::Other,
                    Frame::AudioSent => ConnectorEventKind::AudioSent,
                    Frame::ConnectorEvent(bytes, event) => {
                        let bytes = *bytes;
                        let kind = match event {
                            Event::Text(text) => ConnectorEventKind::Text(text.clone()),
                            Event::Progress => ConnectorEventKind::Progress,
                            Event::Tool { name, status } => ConnectorEventKind::Tool {
                                name: name.clone(),
                                status: *status,
                            },
                        };
                        self.frames.pop_front();
                        return Ok(Some(ConnectorEvent { bytes, kind }));
                    }
                };
                self.frames.pop_front();
                return Ok(Some(ConnectorEvent { bytes: 1, kind }));
            }
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async move {
            if !self.stop.is_zero() {
                tokio::time::sleep(self.stop).await;
            }
            self.stopped = true;
        })
    }

    fn approval(&mut self, allow: bool) {
        self.approvals.lock().unwrap().push(allow);
    }

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async move {
            if !self.cleanup.is_zero() {
                tokio::time::sleep(self.cleanup).await;
            }
            true
        })
    }
}

fn terminal(
    operation_id: u64,
    status: FinalStatus,
    diagnostic: Option<Diagnostic>,
    model: &str,
) -> ConnectorEventKind {
    ConnectorEventKind::Terminal {
        operation_id,
        status,
        effective_model: Some(model.into()),
        diagnostic,
    }
}

fn client(scripts: Vec<Script>, id: Option<ConnectorId>) -> (Client, Arc<Peer>) {
    let peer = Arc::new(Peer {
        scripts: Mutex::new(scripts.into()),
        id,
        ..Peer::default()
    });
    (
        Client {
            inner: Arc::new(Runtime::new(vec![peer.clone()])),
            allow_unqualified_one_shot: false,
        },
        peer,
    )
}

fn profile() -> Profile {
    Profile {
        id: "fixture".into(),
        revision: 7,
        model: "fixture-model".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: "http://fixture.invalid:8186".into(),
            credential: None,
        }),
        limits: Limits::default(),
    }
}

fn cli_profile() -> Profile {
    Profile {
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable: "/bin/sh".into(),
                search_path: vec!["/bin".into()],
                workspace: "/tmp".into(),
                login_home: "/tmp".into(),
                environment: BTreeMap::new(),
                credential: None,
                policy: CliPolicy {
                    allow_persistence: true,
                    ..CliPolicy::default()
                },
            },
            home: None,
            filesystem: None,
        }),
        ..profile()
    }
}

#[tokio::test]
async fn validates_profile_and_request_before_connector_lookup() {
    let (client, _) = client(vec![], Some(ConnectorId::OllamaChat));
    let profile = cli_profile();
    assert!(matches!(
        client.run(profile.clone(), Request::text("ok")).await,
        Err(Error::ConnectorUnavailable)
    ));
    assert!(matches!(
        client.run(profile.clone(), Request::default()).await,
        Err(Error::InvalidRequest)
    ));
    let mut invalid = profile;
    let ConnectorConfig::Codex(config) = &mut invalid.config else {
        unreachable!()
    };
    config.cli.workspace = "relative".into();
    assert!(matches!(
        client.run(invalid.clone(), Request::default()).await,
        Err(Error::InvalidProfile)
    ));
    assert_eq!(
        client.check(&invalid).await,
        CheckReport {
            configuration: StageStatus::Failed,
            ..CheckReport::default()
        }
    );
}

#[test]
fn request_byte_boundaries_include_cli_separators_and_schema() {
    let codex = cli_profile();
    let ConnectorConfig::Codex(config) = &codex.config else {
        unreachable!()
    };
    let mut two_messages = Request::text("ab");
    two_messages.messages.extend(Request::text("cd").messages);
    for (mut profile, exact) in [
        (profile(), 4),
        (codex.clone(), 4),
        (
            Profile {
                config: ConnectorConfig::Qwen(config.cli.clone()),
                ..codex.clone()
            },
            6,
        ),
        (
            Profile {
                config: ConnectorConfig::Claude(config.cli.clone().into()),
                ..codex.clone()
            },
            6,
        ),
    ] {
        profile.limits.request_bytes = exact;
        let resolved = ResolvedProfile::resolve(&profile).unwrap();
        assert!(Prepared::new(&resolved, &two_messages, false).is_ok());
        profile.limits.request_bytes = exact - 1;
        let resolved = ResolvedProfile::resolve(&profile).unwrap();
        assert!(matches!(
            Prepared::new(&resolved, &two_messages, false),
            Err(Error::InvalidRequest)
        ));
    }

    let mut codex = codex;
    let mut structured = two_messages;
    structured.output = OutputMode::JsonSchema(serde_json::json!({}));
    codex.limits.request_bytes = 6;
    assert!(
        Prepared::new(
            &ResolvedProfile::resolve(&codex).unwrap(),
            &structured,
            false
        )
        .is_ok()
    );
    codex.limits.request_bytes -= 1;
    assert!(matches!(
        Prepared::new(
            &ResolvedProfile::resolve(&codex).unwrap(),
            &structured,
            false
        ),
        Err(Error::InvalidRequest)
    ));
}

fn text(value: &str) -> Frame {
    Frame::ConnectorEvent(value.len(), Event::Text(value.into()))
}

fn completed() -> Frame {
    Frame::Terminal(FinalStatus::Completed)
}

async fn run(client: &Client, profile: Profile) -> Operation {
    client
        .run(profile, Request::text("fixture input"))
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn completes_one_shot_through_public_api() {
    let (client, _) = client(
        vec![
            Script::new(vec![
                text("a"),
                Frame::ConnectorEvent(1, Event::Progress),
                text("b"),
                completed(),
            ]),
            Script::new(vec![text("c"), completed()]),
        ],
        None,
    );
    let operation = run(&client, profile()).await;
    let mut events = operation.events().unwrap();
    assert_eq!(events.recv().await, Some(Event::Text("a".into())));
    assert_eq!(events.recv().await, Some(Event::Progress));
    assert_eq!(events.recv().await, Some(Event::Text("b".into())));
    assert_eq!(events.recv().await, None);
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.text, "ab");
    assert_eq!(outcome.profile_revision, 7);
    assert_eq!(outcome.provider, Provider::Ollama);
    assert_eq!(outcome.connector, ConnectorId::OllamaChat);
    assert_eq!(outcome.requested_model, "fixture-model");
    assert_eq!(
        outcome.effective_model.as_deref(),
        Some("fixture-model-effective")
    );
    let next = run(&client, profile()).await.result().await;
    assert_ne!(outcome.operation_id, next.operation_id);
    assert_eq!(next.status, FinalStatus::Completed);
    assert_eq!(next.text, "c");
}

#[tokio::test]
async fn rejects_before_returning_operation() {
    let client = Client::new();
    assert!(matches!(
        client.run(profile(), Request::default()).await,
        Err(Error::InvalidRequest)
    ));
    let empty = Client {
        inner: Arc::new(Runtime::new(Vec::new())),
        allow_unqualified_one_shot: false,
    };
    assert!(matches!(
        empty.run(cli_profile(), Request::text("input")).await,
        Err(Error::ConnectorUnavailable)
    ));
    assert_eq!(
        empty.check(&cli_profile()).await.inference,
        StageStatus::Unknown
    );
}

#[tokio::test]
async fn rejects_invalid_model_choices_and_wrong_provider_settings_before_preflight() {
    let (client, peer) = client(Vec::new(), None);
    let request = Request {
        options: ProviderOptions::Codex(CodexOptions::default()),
        ..Request::text("synthetic")
    };
    assert_eq!(
        client.run(profile(), request).await.err(),
        Some(Error::InvalidRequest)
    );
    for model in ["", " \t", "model\0other"] {
        let invalid = Profile {
            model: model.into(),
            ..profile()
        };
        assert_eq!(
            client.check(&invalid).await.configuration,
            StageStatus::Failed
        );
        assert_eq!(
            client.list_models(&invalid).await,
            Err(Error::InvalidProfile)
        );
        assert_eq!(
            client
                .start_session(invalid.clone(), SessionOptions::default())
                .await
                .err(),
            Some(Error::InvalidProfile)
        );
        assert_eq!(
            client.run(invalid, Request::text("synthetic")).await.err(),
            Some(Error::InvalidProfile)
        );
        let request = Request {
            model: Some(model.into()),
            ..Request::text("synthetic")
        };
        assert_eq!(
            client.run(profile(), request).await.err(),
            Some(Error::InvalidRequest)
        );
    }
    let mut local = profile();
    local.config = ConnectorConfig::OllamaLocal {
        endpoint: "http://127.0.0.1:8186".into(),
    };
    let request = Request {
        model: Some(local.model.clone()),
        options: ProviderOptions::OllamaLocal(OllamaLocalOptions::new(8192, -1, false, 32, 0.2)),
        ..Request::text("synthetic")
    };
    assert_eq!(
        client.run(local, request).await.err(),
        Some(Error::InvalidRequest)
    );
    assert_eq!(peer.checks.load(Ordering::Relaxed), 0);
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);
}

#[tokio::test(start_paused = true)]
async fn keeps_readiness_and_capability_evidence_scoped() {
    let (client, peer) = client(Vec::new(), None);
    let report = client.check(&profile()).await;
    assert_eq!(report.configuration, StageStatus::Passed);
    assert_eq!(report.transport, StageStatus::Passed);
    assert_eq!(report.inference, StageStatus::Unknown);
    let codex = client.check(&cli_profile()).await;
    assert_eq!(codex.tools, StageStatus::Unknown);
    let request = Request {
        output: OutputMode::JsonSchema(serde_json::json!({"type":"string"})),
        model: Some("untested".into()),
        options: ProviderOptions::Ollama(OllamaOptions {
            think: None,
            reasoning_effort: None,
            prediction_limit: None,
        }),
        ..Request::text("fixture")
    };
    assert!(matches!(
        client.run(profile(), request).await,
        Err(Error::CapabilityUnavailable(Capability::StructuredOutput))
    ));
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);
}

#[tokio::test(start_paused = true)]
async fn tolerates_additive_fields_and_events() {
    let (client, _) = client(
        vec![Script::new(vec![
            Frame::Ignored,
            text("ok"),
            Frame::WrongTerminal,
            completed(),
            Frame::Ignored,
        ])],
        None,
    );
    assert_eq!(
        run(&client, profile()).await.result().await.status,
        FinalStatus::Completed
    );
}

#[tokio::test(start_paused = true)]
async fn requires_one_correlated_terminal() {
    let (client, _) = client(
        vec![
            Script::new(vec![text("partial")]),
            Script::new(vec![completed(), completed()]),
            Script::new(vec![Frame::WrongTerminal]),
        ],
        None,
    );
    for _ in 0..3 {
        let outcome = run(&client, profile()).await.result().await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
    }
}

#[tokio::test(start_paused = true)]
async fn preserves_exchange_read_failures() {
    for (frames, provider_status, status, diagnostic) in [
        (
            vec![text("partial"), Frame::ReadError(Diagnostic::WireLimit)],
            None,
            FinalStatus::Uncertain,
            Diagnostic::WireLimit,
        ),
        (
            vec![completed(), Frame::ReadError(Diagnostic::TransportFailed)],
            Some(FinalStatus::Completed),
            FinalStatus::Failed,
            Diagnostic::TransportFailed,
        ),
        (
            vec![completed(), Frame::ReadError(Diagnostic::InvalidTerminal)],
            Some(FinalStatus::Completed),
            FinalStatus::Uncertain,
            Diagnostic::InvalidTerminal,
        ),
        (
            vec![
                Frame::Terminal(FinalStatus::Refused),
                Frame::ReadError(Diagnostic::TransportFailed),
            ],
            Some(FinalStatus::Refused),
            FinalStatus::Refused,
            Diagnostic::TransportFailed,
        ),
        (
            vec![
                text("partial"),
                Frame::WaitForStop,
                Frame::ReadError(Diagnostic::TransportFailed),
            ],
            None,
            FinalStatus::Uncertain,
            Diagnostic::TransportFailed,
        ),
    ] {
        let cancel = frames
            .iter()
            .any(|frame| matches!(frame, Frame::WaitForStop));
        let (client, _) = client(vec![Script::new(frames)], None);
        let operation = run(&client, profile()).await;
        if cancel {
            assert!(operation.events().unwrap().recv().await.is_some());
            assert_eq!(operation.cancel().await.status, status);
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, status);
        assert_eq!(outcome.provider_status, provider_status);
        assert_eq!(outcome.diagnostics, [diagnostic]);
        assert!(outcome.timings.reconciliation.is_some());
        assert!(outcome.timings.cleanup.is_some());
    }
}

#[tokio::test(start_paused = true)]
async fn reports_cleanup_failure_independently_of_terminal_integrity() {
    for (frames, status, diagnostics) in [
        (
            vec![completed()],
            FinalStatus::Failed,
            vec![Diagnostic::CleanupFailed],
        ),
        (
            vec![completed(), Frame::Wait(Duration::from_secs(99))],
            FinalStatus::Uncertain,
            vec![
                Diagnostic::NoProgressDeadline,
                Diagnostic::CleanupFailed,
                Diagnostic::InvalidTerminal,
            ],
        ),
    ] {
        let (client, _) = client(
            vec![Script {
                main: frames,
                cleanup: Duration::from_secs(9),
                stop: Duration::ZERO,
            }],
            None,
        );
        let mut profile = profile();
        profile.limits.no_progress = Duration::from_secs(1);
        let outcome = run(&client, profile).await.result().await;
        assert_eq!(outcome.status, status);
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        assert_eq!(outcome.diagnostics, diagnostics);
    }
}

#[tokio::test(start_paused = true)]
async fn preserves_failure_after_partial_output() {
    // The synthetic peer separates the successful HTTP envelope from the
    // eventual provider result reported by the body.
    let response = concat!(
        "HTTP/1.1 200 OK\r\n\r\n",
        "{\"message\":{\"content\":\"partial\"},\"done\":false}\n",
        "{\"error\":\"fixture failure\"}\n",
    );
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with("HTTP/1.1 200 "));
    let mut body = crate::transport::WireRecords::new(body.as_bytes(), 256, 1024);
    let delta: serde_json::Value =
        serde_json::from_slice(&body.next().await.unwrap().unwrap()).unwrap();
    let failure: serde_json::Value =
        serde_json::from_slice(&body.next().await.unwrap().unwrap()).unwrap();
    assert!(failure["error"].is_string());
    let (client, _) = client(
        vec![Script::new(vec![
            text(delta["message"]["content"].as_str().unwrap()),
            Frame::Usage(Usage {
                input_tokens: Some(2),
                output_tokens: None,
            }),
            Frame::Usage(Usage {
                input_tokens: None,
                output_tokens: Some(1),
            }),
            Frame::Terminal(FinalStatus::Failed),
        ])],
        None,
    );
    let outcome = run(&client, profile()).await.result().await;
    assert_eq!(outcome.status, FinalStatus::Failed);
    assert_eq!(outcome.text, "partial");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Failed));
    assert_eq!(
        outcome.usage,
        Usage {
            input_tokens: Some(2),
            output_tokens: Some(1)
        }
    );
}

#[tokio::test(start_paused = true)]
async fn structured_result_limit_counts_serialized_bytes() {
    let value = serde_json::json!("é");
    let request = Request {
        output: OutputMode::JsonSchema(serde_json::json!({"type":"string"})),
        ..Request::text("fixture")
    };
    for limit in [4, 3] {
        let (client, _) = client(
            vec![Script::new(vec![
                Frame::Structured(value.clone()),
                completed(),
            ])],
            None,
        );
        let mut profile = profile();
        profile.limits.result_bytes = limit;
        let outcome = client
            .run(profile, request.clone())
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        if limit == 4 {
            assert_eq!(outcome.status, FinalStatus::Completed);
            assert_eq!(outcome.structured.as_ref(), Some(&value));
        } else {
            assert_eq!(outcome.status, FinalStatus::Failed);
            assert_eq!(outcome.structured, None);
            assert_eq!(outcome.diagnostics, [Diagnostic::ResultLimit]);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn validates_structured_results_locally() {
    let (client, _) = client(
        vec![
            Script::new(vec![text("42"), completed()]),
            Script::new(vec![
                Frame::Structured(serde_json::json!("wrong")),
                completed(),
            ]),
            Script::new(vec![
                Frame::Structured(serde_json::json!(42)),
                Frame::Structured(serde_json::json!(43)),
                completed(),
            ]),
            Script::new(vec![
                text("provisional text"),
                Frame::Structured(serde_json::json!(42)),
                completed(),
            ]),
        ],
        None,
    );
    let request = Request {
        output: OutputMode::JsonSchema(serde_json::json!({"type":"integer"})),
        ..Request::text("fixture")
    };
    for _ in 0..3 {
        let rejected = client
            .run(profile(), request.clone())
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(rejected.provider_status, Some(FinalStatus::Completed));
        assert_eq!(rejected.status, FinalStatus::Failed);
        assert_eq!(rejected.diagnostics, [Diagnostic::SchemaInvalid]);
    }
    let accepted = client.run(profile(), request).await.unwrap().result().await;
    assert_eq!(accepted.structured, Some(serde_json::json!(42)));
}

#[tokio::test(start_paused = true)]
async fn optional_evidence_requires_an_exact_unambiguous_mode_and_feature_set() {
    let profile = ResolvedProfile::resolve(&cli_profile()).unwrap();
    let model = &profile.profile.model;
    let version = "fixture-1";
    let mut check = ConnectorCheck {
        report: CheckReport {
            provider_version: Some(version.into()),
            ..CheckReport::default()
        },
        evidence: vec![
            CapabilityEvidence::verified(
                &profile,
                version,
                Mode::OneShot,
                &[Capability::ImageInput],
            ),
            CapabilityEvidence::verified(
                &profile,
                version,
                Mode::OneShot,
                &[Capability::StructuredOutput],
            ),
        ],
    };
    let mut request = Request::text("fixture");
    request.messages[0].parts.push(Part::Image {
        media_type: "image/png".into(),
        bytes: vec![],
    });
    let png = TurnShape::new(&request, Mode::OneShot, false);
    assert_eq!(require(&check, &profile, &png), Ok(()));
    request.output = OutputMode::JsonSchema(serde_json::json!({"type":"string"}));
    let combined = TurnShape::new(&request, Mode::OneShot, false);
    assert_eq!(
        require(&check, &profile, &combined),
        Err(Error::CapabilityCombinationUnavailable(
            CapabilityCombination::new(&[Capability::ImageInput, Capability::StructuredOutput])
        ))
    );
    let mut exact = CapabilityEvidence::verified(
        &profile,
        version,
        Mode::OneShot,
        &[Capability::StructuredOutput, Capability::ImageInput],
    );
    exact.shape = Some(combined.clone());
    check.evidence.push(exact);
    assert_eq!(require(&check, &profile, &combined), Ok(()));
    request.messages[0].parts.reverse();
    let reversed = TurnShape::new(&request, Mode::OneShot, false);
    assert_eq!(
        require(&check, &profile, &reversed),
        Err(Error::CapabilityCombinationUnavailable(
            CapabilityCombination::new(&[Capability::ImageInput, Capability::StructuredOutput])
        ))
    );
    let extra_image = request.messages[0].parts[0].clone();
    request.messages[0].parts.push(extra_image);
    let extra = TurnShape::new(&request, Mode::OneShot, false);
    assert_eq!(
        require(&check, &profile, &extra),
        Err(Error::CapabilityCombinationUnavailable(
            CapabilityCombination::new(&[Capability::ImageInput, Capability::StructuredOutput])
        ))
    );
    let mut wrong = profile.clone();
    wrong.profile.model = "different-model".into();
    assert!(require(&check, &wrong, &png).is_err());
    let contradictory =
        CapabilityEvidence::verified(&profile, version, Mode::OneShot, &[Capability::ImageInput]);
    check.evidence.push(contradictory);
    assert_eq!(
        status(&check, &profile.scope, model, Capability::ImageInput),
        CapabilityStatus::Unknown
    );
    let mut contradictory = check.evidence.pop().unwrap();
    contradictory.status = CapabilityStatus::Unsupported;
    check.evidence.push(contradictory);
    assert_eq!(
        status(&check, &profile.scope, model, Capability::ImageInput),
        CapabilityStatus::Unknown
    );
    assert!(require(&check, &profile, &png).is_err());
    tokio::time::advance(Duration::from_secs(61)).await;
    assert_eq!(
        status(&check, &profile.scope, model, Capability::StructuredOutput),
        CapabilityStatus::Unknown
    );
}

#[tokio::test]
async fn optional_preflight_respects_admission_capacity() {
    let (client, peer) = client(
        vec![Script::new(vec![
            text("active"),
            Frame::WaitForStop,
            completed(),
        ])],
        None,
    );
    let mut profile = profile();
    profile.limits.active = 1;
    profile.limits.queued = 0;
    profile.model = "unqualified-default".into();
    let request = Request {
        model: Some("fixture-model".into()),
        output: OutputMode::JsonSchema(serde_json::json!({})),
        ..Request::text("fixture")
    };
    let active = client.run(profile.clone(), request.clone()).await.unwrap();
    active.events().unwrap().recv().await.unwrap();
    let mut another_model = request;
    another_model.model = Some("another-model".into());
    assert!(matches!(
        client.run(profile, another_model).await,
        Err(Error::QueueFull)
    ));
    assert_eq!(peer.checks.load(Ordering::Relaxed), 1);
    active.cancel().await;
}

#[tokio::test(start_paused = true)]
async fn rechecks_optional_evidence_after_waiting_in_queue() {
    let (client, peer) = client(
        vec![Script::new(vec![
            text("started"),
            Frame::WaitForStop,
            completed(),
        ])],
        None,
    );
    let mut profile = profile();
    profile.limits.active = 1;
    let running = run(&client, profile.clone()).await;
    running.events().unwrap().recv().await.unwrap();
    let request = Request {
        output: OutputMode::JsonSchema(serde_json::json!({"type":"string"})),
        ..Request::text("fixture")
    };
    let queued = client.run(profile.clone(), request).await.unwrap();
    *peer.version.lock().unwrap() = Some("fixture-2".into());
    running.cancel().await;
    let rejected = queued.result().await;
    assert_eq!(rejected.status, FinalStatus::Rejected);
    assert_eq!(rejected.diagnostics, [Diagnostic::CapabilityUnverified]);
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 1);
    assert_eq!(peer.checks.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn refuses_external_schema_retrieval_before_dispatch() {
    let (client, peer) = client(Vec::new(), None);
    let request = Request {
        output: OutputMode::JsonSchema(serde_json::json!({"$ref":"file:///external.json"})),
        ..Request::text("fixture")
    };
    assert!(matches!(
        client.run(profile(), request).await,
        Err(Error::InvalidRequest)
    ));
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);
}

#[tokio::test(start_paused = true)]
async fn session_handle_accepts_a_clone_and_rejects_an_independent_connector() {
    let (original, _) = client(Vec::new(), Some(ConnectorId::CodexAppServer));
    let (independent, peer) = client(Vec::new(), Some(ConnectorId::CodexAppServer));
    let profile = cli_profile();
    let session = original
        .start_session(
            profile.clone(),
            SessionOptions {
                persistent: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let handle = session.handle().unwrap();
    assert!(matches!(
        independent
            .resume_session(profile.clone(), handle.clone())
            .await,
        Err(Error::SessionScopeMismatch)
    ));
    assert_eq!(peer.sessions.load(Ordering::Relaxed), 0);
    assert!(
        original
            .clone()
            .resume_session(profile, handle)
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn preserves_final_result_after_overflow() {
    for (count, bytes, overflow) in [
        (1, 16, Frame::ConnectorEvent(1, Event::Progress)),
        (4, 2, text("c")),
    ] {
        let (client, _) = client(
            vec![
                Script::new(vec![
                    text("a"),
                    text("b"),
                    overflow,
                    Frame::Wait(Duration::from_secs(1)),
                    completed(),
                ]),
                Script::new(vec![text("independent"), completed()]),
            ],
            Some(ConnectorId::CodexAppServer),
        );
        let mut profile = cli_profile();
        profile.limits.event_count = count;
        profile.limits.event_bytes = bytes;
        let first = client
            .start_session(profile.clone(), SessionOptions::default())
            .await
            .unwrap();
        let second = client
            .start_session(profile, SessionOptions::default())
            .await
            .unwrap();
        let operation = first.run(Request::text("first")).await.unwrap();
        tokio::task::yield_now().await;
        let independent = second
            .run(Request::text("second"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(independent.status, FinalStatus::Completed);
        assert_eq!(independent.timings.total, Duration::ZERO);
        let first_outcome = operation.result().await;
        assert_eq!(first_outcome.status, FinalStatus::Completed);
        assert_eq!(first_outcome.timings.total, Duration::from_secs(1));
        assert!(
            first_outcome
                .diagnostics
                .contains(&Diagnostic::EventOverflow)
        );
        assert_eq!(operation.result().await, first_outcome);
        let mut events = operation.events().unwrap();
        assert_eq!(events.recv().await, Some(Event::Text("ab".into())));
        assert_eq!(events.recv().await, None);
    }
}

#[tokio::test(start_paused = true)]
async fn detaches_provisional_delivery() {
    let (client, _) = client(
        vec![Script::new(vec![
            text("partial"),
            Frame::WaitForStop,
            Frame::Terminal(FinalStatus::Cancelled),
        ])],
        None,
    );
    let operation = run(&client, profile()).await;
    let mut stream = operation.events().unwrap();
    stream.recv().await.unwrap();
    drop(stream);
    assert!(matches!(operation.events(), Err(EventStreamTaken)));
    assert_eq!(operation.cancel().await.status, FinalStatus::Cancelled);
    assert_eq!(operation.result().await, operation.result().await);
}

#[tokio::test(start_paused = true)]
async fn cancels_before_dispatch() {
    let (client, peer) = client(
        vec![Script::new(vec![
            text("first"),
            Frame::WaitForStop,
            completed(),
        ])],
        None,
    );
    let mut profile = profile();
    profile.limits.active = 1;
    let first = run(&client, profile.clone()).await;
    first.events().unwrap().recv().await.unwrap();
    let queued = run(&client, profile).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(queued.cancel().await.status, FinalStatus::Cancelled);
    let timings = queued.result().await.timings;
    assert_eq!(timings.queue, Duration::from_secs(2));
    assert_eq!(timings.total, Duration::from_secs(2));
    assert_eq!(timings.startup, None);
    assert_eq!(timings.turn, None);
    assert_eq!(timings.longest_wait, None);
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 1);
    assert_eq!(first.cancel().await.status, FinalStatus::Completed);
}

#[tokio::test(start_paused = true)]
async fn measures_turn_wait_and_finalization_at_their_observed_boundaries() {
    let (client, _) = client(
        vec![Script {
            main: vec![
                Frame::Wait(Duration::from_secs(3)),
                text("answer"),
                Frame::Wait(Duration::from_secs(1)),
                completed(),
                Frame::Wait(Duration::from_secs(2)),
            ],
            cleanup: Duration::from_secs(1),
            stop: Duration::ZERO,
        }],
        None,
    );
    let timings = run(&client, profile()).await.result().await.timings;
    assert_eq!(timings.first_protocol_event, Some(Duration::ZERO));
    assert_eq!(timings.first_text, Some(Duration::from_secs(3)));
    assert_eq!(timings.turn, Some(Duration::from_secs(4)));
    assert_eq!(timings.finalization, Some(Duration::from_secs(3)));
    assert_eq!(timings.cleanup, Some(Duration::from_secs(1)));
    assert_eq!(timings.total, Duration::from_secs(7));
    assert_eq!(
        timings.longest_wait,
        Some(ProgressWait {
            elapsed: Duration::from_secs(3),
            since: TurnStage::Accepted,
        }),
    );
}

#[tokio::test(start_paused = true)]
async fn reconciles_cancel_with_terminal() {
    for terminal_status in [FinalStatus::Cancelled, FinalStatus::Completed] {
        let (client, _) = client(
            vec![Script::new(vec![
                text("partial"),
                Frame::WaitForStop,
                Frame::Wait(Duration::from_secs(1)),
                Frame::Terminal(terminal_status),
            ])],
            None,
        );
        let operation = run(&client, profile()).await;
        operation.events().unwrap().recv().await.unwrap();
        assert_eq!(operation.cancel().await.status, terminal_status);
        assert_eq!(
            operation.result().await.timings.reconciliation,
            Some(Duration::from_secs(1))
        );
    }
}

#[tokio::test(start_paused = true)]
async fn reports_uncertain_after_local_abort() {
    let (client, _) = client(
        vec![Script::new(vec![
            text("partial"),
            Frame::Wait(Duration::from_secs(60)),
        ])],
        None,
    );
    let operation = run(&client, profile()).await;
    operation.events().unwrap().recv().await.unwrap();
    assert_eq!(operation.cancel().await.status, FinalStatus::Uncertain);
    assert_eq!(operation.result().await.provider_status, None);
}

#[tokio::test(start_paused = true)]
async fn surfaces_rate_limit_without_retry() {
    for headers in [
        "HTTP/1.1 429 Too Many Requests\r\n",
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\n",
    ] {
        let status = headers.split_ascii_whitespace().nth(1).unwrap();
        let frame = match status {
            "429" => Frame::RateLimit,
            _ => panic!("fixture has unexpected HTTP status"),
        };
        let (client, peer) = client(vec![Script::new(vec![frame])], None);
        let outcome = run(&client, profile()).await.result().await;
        assert_eq!(outcome.status, FinalStatus::Failed);
        assert_eq!(outcome.diagnostics, [Diagnostic::RateLimited]);
        assert_eq!(outcome.timings.total, Duration::ZERO);
        assert_eq!(peer.dispatches.load(Ordering::Relaxed), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn rejects_cross_scope_resume_before_dispatch() {
    let (client, peer) = client(Vec::new(), Some(ConnectorId::CodexAppServer));
    let original = cli_profile();
    let session = client
        .start_session(
            original.clone(),
            SessionOptions {
                persistent: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut revised = original.clone();
    revised.revision += 1;
    let mut workspace = original.clone();
    if let ConnectorConfig::Codex(codex) = &mut workspace.config {
        codex.cli.workspace = "/".into();
    }
    for mismatched in [revised, workspace, profile()] {
        assert!(matches!(
            client
                .resume_session(mismatched, session.handle().unwrap())
                .await,
            Err(Error::SessionScopeMismatch)
        ));
    }
    assert_eq!(peer.sessions.load(Ordering::Relaxed), 1);
}

#[tokio::test(start_paused = true)]
async fn rejects_wrong_native_identity_and_preserves_session_after_failed_clear() {
    let (client, peer) = client(
        vec![Script::new(vec![
            text("original conversation"),
            completed(),
        ])],
        Some(ConnectorId::CodexAppServer),
    );
    let profile = cli_profile();
    let session = client
        .start_session(
            profile.clone(),
            SessionOptions {
                persistent: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    *peer.next_session_result.lock().unwrap() = Some(Ok("wrong-provider-id".into()));
    assert!(matches!(
        client
            .resume_session(profile, session.handle().unwrap())
            .await,
        Err(Error::SessionUnavailable)
    ));
    *peer.next_session_result.lock().unwrap() = Some(Err(Error::SessionUnavailable));
    assert!(matches!(
        session.clear().await,
        Err(Error::SessionUnavailable)
    ));
    assert_eq!(
        session
            .run(Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await
            .text,
        "original conversation"
    );
}

#[tokio::test(start_paused = true)]
async fn session_resume_keeps_selected_model_and_original_default() {
    let (client, peer) = client(
        (0..3).map(|_| Script::new(vec![completed()])).collect(),
        Some(ConnectorId::CodexAppServer),
    );
    let profile = cli_profile();
    let pinned = "session-model";
    let session = client
        .start_session(
            profile.clone(),
            SessionOptions {
                persistent: true,
                model: Some(pinned.into()),
            },
        )
        .await
        .unwrap();
    let handle = session.handle().unwrap();
    let mut changed = profile.clone();
    changed.model = pinned.into();
    assert_eq!(
        client.resume_session(changed, handle.clone()).await.err(),
        Some(Error::SessionScopeMismatch)
    );
    let resumed = client
        .clone()
        .resume_session(profile, handle.clone())
        .await
        .unwrap();
    let mut conflicting = Request::text("synthetic");
    conflicting.model = Some("conflicting".into());
    assert_eq!(
        resumed.run(conflicting).await.err(),
        Some(Error::InvalidRequest)
    );
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);

    let turn = resumed
        .run(Request::text("synthetic"))
        .await
        .unwrap()
        .result()
        .await;
    let compact = resumed.compact(Default::default()).await.unwrap().outcome;
    let replacement = resumed.clear().await.unwrap();
    assert!(replacement.handle().unwrap() != handle);
    let fresh = replacement
        .run(Request::text("synthetic"))
        .await
        .unwrap()
        .result()
        .await;
    for result in [turn, compact, fresh] {
        assert_eq!(result.status, FinalStatus::Completed);
        assert_eq!(result.requested_model, pinned);
        assert_eq!(result.effective_model.as_deref(), Some(pinned));
    }
}

#[tokio::test(start_paused = true)]
async fn serializes_mutations_across_local_handles() {
    let (client, peer) = client(
        vec![
            Script::new(vec![text("first"), Frame::WaitForStop, completed()]),
            Script::new(vec![text("independent"), completed()]),
            Script::new(vec![text("second"), completed()]),
            Script::new(vec![completed()]),
        ],
        Some(ConnectorId::CodexAppServer),
    );
    let mut profile = cli_profile();
    profile.limits.active = 2;
    profile.limits.queued = 1;
    let first = client
        .start_session(
            profile.clone(),
            SessionOptions {
                persistent: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let alias = client
        .resume_session(profile.clone(), first.handle().unwrap())
        .await
        .unwrap();
    let independent = client
        .start_session(profile, SessionOptions::default())
        .await
        .unwrap();
    let running = first.run(Request::text("first")).await.unwrap();
    running.events().unwrap().recv().await.unwrap();
    let queued = alias.run(Request::text("second")).await.unwrap();
    assert!(matches!(
        alias.run(Request::text("third")).await,
        Err(Error::QueueFull)
    ));
    tokio::task::yield_now().await;
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), 1);
    assert_eq!(
        independent
            .run(Request::text("independent"))
            .await
            .unwrap()
            .result()
            .await
            .text,
        "independent"
    );
    assert_eq!(running.cancel().await.status, FinalStatus::Completed);
    assert_eq!(queued.result().await.text, "second");
    assert_eq!(
        alias
            .compact(CompactOptions::default())
            .await
            .unwrap()
            .outcome
            .status,
        FinalStatus::Completed
    );
    assert!(alias.clear().await.unwrap().identity != alias.identity);
}

fn tool(name: &str, status: ToolStatus) -> Event {
    Event::Tool {
        name: name.into(),
        status,
    }
}

/// A CLI profile that allows only `Read`.
fn read_profile() -> Profile {
    let mut profile = cli_profile();
    let ConnectorConfig::Codex(codex) = &mut profile.config else {
        unreachable!()
    };
    codex.cli.policy.allowed_tools.insert("Read".into());
    profile
}

async fn outcome_and_events(operation: Operation) -> (Outcome, Vec<Event>) {
    let mut stream = operation.events().unwrap();
    let outcome = operation.result().await;
    let mut events = Vec::new();
    while let Some(event) = stream.recv().await {
        events.push(event);
    }
    (outcome, events)
}

#[tokio::test(start_paused = true)]
async fn denies_tools_and_continues() {
    let denied = || tool("Read", ToolStatus::Denied);
    for (frames, approvals, has_denial, expected) in [
        (
            vec![
                Frame::Approval(true, "PRIVATE_TOOL"),
                Frame::Approval(false, "Read"),
                text("after"),
            ],
            vec![false, false],
            true,
            vec![denied(), Event::Text("after".into())],
        ),
        (
            vec![Frame::Approval(true, "Read")],
            vec![true],
            false,
            Vec::new(),
        ),
        (
            vec![
                Frame::Denied(None),
                Frame::Denied(Some("PRIVATE_TOOL")),
                Frame::Denied(Some("Read")),
            ],
            Vec::new(),
            true,
            vec![denied()],
        ),
    ] {
        let frames = frames.into_iter().chain([completed()]).collect();
        let (client, peer) = client(vec![Script::new(frames)], Some(ConnectorId::CodexAppServer));
        let operation = run(&client, read_profile()).await;
        let (outcome, events) = outcome_and_events(operation).await;
        assert_eq!(outcome.status, FinalStatus::Completed);
        assert_eq!(
            outcome.diagnostics.contains(&Diagnostic::ToolDenied),
            has_denial
        );
        assert_eq!(*peer.approvals.lock().unwrap(), approvals);
        assert_eq!(events, expected);
    }

    // Every request is denied once a stop has started, even for an allowed tool.
    let (client, peer) = client(
        vec![Script::new(vec![
            text("partial"),
            Frame::WaitForStop,
            Frame::Approval(true, "Read"),
            Frame::Terminal(FinalStatus::Cancelled),
        ])],
        Some(ConnectorId::CodexAppServer),
    );
    let operation = run(&client, read_profile()).await;
    let mut events = operation.events().unwrap();
    events.recv().await.unwrap();
    assert_eq!(operation.cancel().await.status, FinalStatus::Cancelled);
    assert_eq!(events.recv().await, Some(denied()));
    let outcome = operation.result().await;
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolDenied));
    assert_eq!(*peer.approvals.lock().unwrap(), [false]);
}

#[tokio::test(start_paused = true)]
async fn violations_prevent_completion() {
    let violation = || Frame::Violation;
    let hour = Duration::from_secs(3600);
    for (case, frames, cleanup, status, others) in [
        (
            "before a terminal",
            vec![violation(), completed()],
            Duration::ZERO,
            FinalStatus::Failed,
            vec![],
        ),
        (
            "after a terminal",
            vec![completed(), violation()],
            Duration::ZERO,
            FinalStatus::Failed,
            vec![],
        ),
        (
            "repeated",
            vec![violation(), violation(), completed()],
            Duration::ZERO,
            FinalStatus::Failed,
            vec![],
        ),
        (
            "other established outcome",
            vec![violation(), Frame::Terminal(FinalStatus::Refused)],
            Duration::ZERO,
            FinalStatus::Refused,
            vec![],
        ),
        (
            "no terminal",
            vec![violation()],
            Duration::ZERO,
            FinalStatus::Uncertain,
            vec![],
        ),
        (
            "uncorrelated terminal",
            vec![violation(), Frame::WrongTerminal],
            Duration::ZERO,
            FinalStatus::Uncertain,
            vec![],
        ),
        (
            "duplicate terminal",
            vec![violation(), completed(), completed()],
            Duration::ZERO,
            FinalStatus::Uncertain,
            vec![Diagnostic::InvalidTerminal],
        ),
        (
            "no clean end",
            vec![violation(), completed(), Frame::Wait(hour)],
            Duration::ZERO,
            FinalStatus::Uncertain,
            vec![Diagnostic::InvalidTerminal],
        ),
        (
            "failed cleanup",
            vec![completed(), violation()],
            hour,
            FinalStatus::Failed,
            vec![Diagnostic::CleanupFailed],
        ),
    ] {
        let provider_status = frames.iter().find_map(|frame| match frame {
            Frame::Terminal(status) => Some(*status),
            _ => None,
        });
        let script = Script {
            cleanup,
            ..Script::new(frames)
        };
        let (client, _) = client(vec![script], Some(ConnectorId::CodexAppServer));
        let outcome = run(&client, read_profile()).await.result().await;
        assert_eq!(outcome.status, status, "{case}");
        assert_eq!(outcome.provider_status, provider_status, "{case}");
        for diagnostic in others.into_iter().chain([Diagnostic::ToolViolation]) {
            assert!(
                outcome.diagnostics.contains(&diagnostic),
                "{case}: {:?}",
                outcome.diagnostics
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn tool_records_after_a_terminal_are_invalid() {
    for frames in [
        vec![
            completed(),
            Frame::ConnectorEvent(1, tool("Read", ToolStatus::Started)),
        ],
        vec![completed(), Frame::Denied(Some("Read"))],
        vec![completed(), Frame::Approval(true, "Read")],
    ] {
        let (client, _) = client(vec![Script::new(frames)], Some(ConnectorId::CodexAppServer));
        let outcome = run(&client, read_profile()).await.result().await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
    }
}

#[tokio::test(start_paused = true)]
async fn reports_only_listed_tool_activity() {
    let finished = ToolStatus::Finished {
        succeeded: Some(true),
    };
    let (client, _) = client(
        vec![Script::new(vec![
            Frame::ConnectorEvent(1, tool("PRIVATE_TOOL", ToolStatus::Started)),
            Frame::ConnectorEvent(1, tool("Read", ToolStatus::Started)),
            Frame::ConnectorEvent(1, tool("Read", finished)),
            completed(),
        ])],
        Some(ConnectorId::CodexAppServer),
    );
    let operation = run(&client, read_profile()).await;
    let (outcome, events) = outcome_and_events(operation).await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(
        events,
        [tool("Read", ToolStatus::Started), tool("Read", finished)]
    );
}

#[tokio::test(start_paused = true)]
async fn tool_records_reset_no_progress() {
    let mut profile = read_profile();
    profile.limits.no_progress = Duration::from_secs(10);
    let almost = || Frame::Wait(Duration::from_secs(9));
    let (client, _) = client(
        vec![Script::new(vec![
            almost(),
            Frame::ConnectorEvent(1, tool("Read", ToolStatus::Started)),
            almost(),
            Frame::Denied(None),
            almost(),
            completed(),
        ])],
        Some(ConnectorId::CodexAppServer),
    );
    let started = Instant::now();
    let outcome = run(&client, profile).await.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(started.elapsed(), Duration::from_secs(27));
}

#[tokio::test]
async fn limits_cli_messages_before_admission() {
    // No CLI connector is registered, so a valid request gets `ConnectorUnavailable`.
    let (client, _) = client(Vec::new(), None);
    let dirs = crate::testing::FixtureDirs::new();
    let profiles = [crate::testing::claude, ConnectorConfig::Qwen].map(|config| {
        let ConnectorConfig::Codex(codex) = cli_profile().config else {
            unreachable!()
        };
        Profile {
            config: config(CliConfig {
                workspace: dirs.second.clone(),
                login_home: dirs.first.clone(),
                ..codex.cli
            }),
            ..profile()
        }
    });
    let message = |role, parts: &[&str]| Message {
        role,
        parts: parts
            .iter()
            .map(|part| Part::Text((*part).into()))
            .collect(),
    };
    let user = |parts: &[&str]| message(Role::User, parts);
    let check = async |profile: &Profile, messages: Vec<Message>, valid: bool| {
        let case = format!("{:?} {}", profile.config.provider(), messages.len());
        let request = Request {
            messages,
            ..Request::default()
        };
        let expected = if valid {
            Error::ConnectorUnavailable
        } else {
            Error::InvalidRequest
        };
        let result = client.run(profile.clone(), request).await;
        assert_eq!(result.err(), Some(expected), "{case}");
    };
    for profile in &profiles {
        let claude = profile.config.provider() == Provider::Claude;
        for role in [Role::System, Role::Assistant] {
            check(profile, vec![message(role, &["a"]), user(&["b"])], false).await;
        }

        // Each "한" is 3 bytes, and the blank line between messages is 2.
        let mut limited = profile.clone();
        limited.limits.request_bytes = 9;
        check(&limited, vec![user(&["한", "a"]), user(&["한"])], true).await;
        check(&limited, vec![user(&["한", "ab"]), user(&["한"])], false).await;

        for (parts, valid) in [
            (&["/help"][..], false),
            (&["/usr/bin/tool"], false),
            (&[" \n\t/help"], false),
            (&["\u{feff}/help"], false),
            (&["", "/", "help"], false),
            (&["say /help"], true),
            (&["!{echo hi}"], true),
            (&["@file"], true),
            (&["see ", "@", "file"], true),
            (&["user@example.com"], true),
            (&[""], !claude),
            (&[" \n", "\u{feff}"], !claude),
        ] {
            check(profile, vec![user(parts)], valid).await;
        }
        check(profile, vec![user(&[" "]), user(&["/help"])], false).await;
        check(profile, vec![user(&["a"]), user(&["/help"])], true).await;
        check(profile, vec![user(&["a"]), user(&["@file"])], true).await;

        // Claude rejects stdin over 10 MiB, whatever the profile allows.
        let mut large = profile.clone();
        large.limits.request_bytes = 32 * 1024 * 1024;
        let mut prompt = "a".repeat(10 * 1024 * 1024);
        check(&large, vec![user(&[&prompt])], true).await;
        prompt.push('a');
        check(&large, vec![user(&[&prompt])], !claude).await;
    }
}

#[tokio::test(start_paused = true)]
async fn enforces_independent_deadlines() {
    for (wall, progress, diagnostic) in [
        (1, 10, Diagnostic::WallDeadline),
        (10, 1, Diagnostic::NoProgressDeadline),
    ] {
        let (client, peer) = client(
            vec![Script {
                main: vec![text("first"), Frame::Wait(Duration::from_secs(99))],
                stop: Duration::from_secs(2),
                cleanup: Duration::from_secs(1),
            }],
            None,
        );
        let mut profile = profile();
        profile.limits.active = 1;
        profile.limits.queue_wait = Duration::from_millis(500);
        profile.limits.wall_time.default = Duration::from_secs(wall);
        profile.limits.no_progress = Duration::from_secs(progress);
        let active = run(&client, profile.clone()).await;
        active.events().unwrap().recv().await.unwrap();
        let queued = run(&client, profile).await.result().await;
        assert_eq!(queued.status, FinalStatus::Rejected);
        assert_eq!(queued.diagnostics, [Diagnostic::QueueDeadline]);
        let outcome = active.result().await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert_eq!(outcome.diagnostics, [diagnostic]);
        assert_eq!(outcome.timings.total, Duration::from_secs(7));
        assert_eq!(outcome.timings.reconciliation, Some(Duration::from_secs(5)));
        assert_eq!(outcome.timings.cleanup, Some(Duration::from_secs(1)));
        assert_eq!(peer.dispatches.load(Ordering::Relaxed), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn enforces_limits_after_stream_detaches() {
    for (record, wire, result, diagnostic) in [
        (1, 64, 64, Diagnostic::RecordLimit),
        (64, 2, 64, Diagnostic::WireLimit),
        (64, 64, 1, Diagnostic::ResultLimit),
    ] {
        let (client, _) = client(vec![Script::new(vec![text("exceeds"), completed()])], None);
        let mut profile = profile();
        profile.limits.record_bytes = record;
        profile.limits.wire_bytes = wire;
        profile.limits.result_bytes = result;
        let operation = run(&client, profile).await;
        drop(operation.events().unwrap());
        let outcome = operation.result().await;
        assert!(outcome.diagnostics.contains(&diagnostic));
        assert_ne!(outcome.status, FinalStatus::Completed);
    }
}

#[tokio::test(start_paused = true)]
async fn admits_bounded_work_per_profile_and_origin() {
    let (client, peer) = client(
        (0..MAX_ACTIVE_PER_ENDPOINT)
            .map(|_| Script::new(vec![text("active"), Frame::WaitForStop, completed()]))
            .chain([Script::new(vec![text("other origin"), completed()])])
            .collect(),
        None,
    );
    let mut original = profile();
    original.limits.active = MAX_ACTIVE_PER_ENDPOINT;
    original.limits.queued = 0;
    let mut active = Vec::new();
    for _ in 0..MAX_ACTIVE_PER_ENDPOINT {
        let operation = run(&client, original.clone()).await;
        operation.events().unwrap().recv().await.unwrap();
        active.push(operation);
    }
    assert!(matches!(
        client.run(original.clone(), Request::text("extra")).await,
        Err(Error::QueueFull)
    ));

    let mut same_origin = original.clone();
    same_origin.id = "other caller".into();
    let ConnectorConfig::Ollama(config) = &mut same_origin.config else {
        unreachable!()
    };
    config.endpoint = "http://FIXTURE.invalid:8186/alternate".into();
    assert!(matches!(
        client
            .run(same_origin.clone(), Request::text("no queue"))
            .await,
        Err(Error::QueueFull)
    ));
    same_origin.limits.queued = 1;
    let queued = run(&client, same_origin.clone()).await;
    assert!(matches!(
        client
            .run(same_origin.clone(), Request::text("queue full"))
            .await,
        Err(Error::QueueFull)
    ));
    tokio::task::yield_now().await;
    assert_eq!(
        peer.dispatches.load(Ordering::Relaxed),
        MAX_ACTIVE_PER_ENDPOINT
    );

    let ConnectorConfig::Ollama(config) = &mut original.config else {
        unreachable!()
    };
    config.endpoint = "http://other.invalid:8186/".into();
    assert_eq!(
        run(&client, original).await.result().await.text,
        "other origin"
    );
    assert_eq!(queued.cancel().await.status, FinalStatus::Cancelled);
    let queued = run(&client, same_origin).await;
    assert_eq!(queued.cancel().await.status, FinalStatus::Cancelled);
    for operation in active {
        assert_eq!(operation.cancel().await.status, FinalStatus::Completed);
    }
}

#[tokio::test(start_paused = true)]
async fn admits_waiting_work_when_a_shared_worker_frees() {
    let (client, peer) = client(
        (0..MAX_ACTIVE_WORKERS)
            .map(|_| Script::new(vec![text("active"), Frame::WaitForStop, completed()]))
            .chain([Script::new(vec![text("admitted"), completed()])])
            .collect(),
        None,
    );
    let mut active = Vec::new();
    for index in 0..MAX_ACTIVE_WORKERS {
        let mut profile = profile();
        let ConnectorConfig::Ollama(config) = &mut profile.config else {
            unreachable!()
        };
        config.endpoint = format!("http://origin-{index}.invalid");
        let operation = run(&client, profile).await;
        operation.events().unwrap().recv().await.unwrap();
        active.push(operation);
    }
    let mut waiting_profile = profile();
    waiting_profile.limits.queued = 1;
    let waiting = run(&client, waiting_profile.clone()).await;
    assert!(matches!(
        client.run(waiting_profile, Request::text("extra")).await,
        Err(Error::QueueFull)
    ));
    tokio::task::yield_now().await;
    assert_eq!(peer.dispatches.load(Ordering::Relaxed), MAX_ACTIVE_WORKERS);
    assert_eq!(
        active.pop().unwrap().cancel().await.status,
        FinalStatus::Completed
    );
    assert_eq!(waiting.result().await.text, "admitted");
    for operation in active {
        assert_eq!(operation.cancel().await.status, FinalStatus::Completed);
    }
}

#[test]
fn publishes_uncertainty_if_the_runtime_stops() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let (operation, mut events) = runtime.block_on(async {
        let (client, _) = client(
            vec![Script::new(vec![text("started"), Frame::WaitForStop])],
            None,
        );
        let operation = run(&client, profile()).await;
        let mut events = operation.events().unwrap();
        assert_eq!(events.recv().await, Some(Event::Text("started".into())));
        (operation, events)
    });
    drop(runtime);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        assert_eq!(events.recv().await, None);
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert_eq!(outcome.diagnostics, [Diagnostic::TransportFailed]);
    });
}

#[tokio::test]
async fn scopes_codex_reuse_to_resolved_home() {
    let (client, peer) = client(
        (0..4).map(|_| Script::new(vec![completed()])).collect(),
        Some(ConnectorId::CodexAppServer),
    );
    let directories = crate::testing::FixtureDirs::new();
    let mut original = cli_profile();
    let ConnectorConfig::Codex(codex) = &mut original.config else {
        unreachable!()
    };
    codex.home = Some(directories.first.clone());
    let cached = ResolvedProfile::resolve(&original).unwrap();
    *peer.scope.lock().unwrap() = Some(cached.scope);
    let session = client
        .start_session(
            original.clone(),
            SessionOptions {
                persistent: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    for _ in 0..2 {
        assert_eq!(
            run(&client, original.clone()).await.result().await.status,
            FinalStatus::Completed
        );
    }
    assert_eq!(peer.workers.lock().unwrap().len(), 1);
    let mut moved = original.clone();
    let ConnectorConfig::Codex(codex) = &mut moved.config else {
        unreachable!()
    };
    codex.home = Some(directories.second.clone());
    let mut revised = original;
    revised.revision += 1;
    for (index, changed) in [moved, revised].into_iter().enumerate() {
        assert_eq!(
            run(&client, changed.clone()).await.result().await.status,
            FinalStatus::Completed
        );
        assert_eq!(peer.workers.lock().unwrap().len(), index + 2);
        assert!(
            client
                .check(&changed)
                .await
                .capabilities
                .contains(&(Capability::NativeSession, CapabilityStatus::Unknown))
        );
        assert!(matches!(
            client
                .resume_session(changed, session.handle().unwrap())
                .await,
            Err(Error::SessionScopeMismatch)
        ));
    }
}

#[test]
fn redacts_private_diagnostic_fields() {
    run_isolated_test("runtime::tests::capture_private_diagnostic_fields", &[]);
}

#[tokio::test(start_paused = true)]
#[ignore = "run in isolation by redacts_private_diagnostic_fields"]
async fn capture_private_diagnostic_fields() {
    let output = capture_logs();
    let (client, _) = client(
        vec![
            Script::new(vec![text("PRIVATE_OUTPUT"), completed()]),
            Script::new(vec![
                text("PRIVATE_OUTPUT"),
                Frame::Approval(false, "PRIVATE_TOOL"),
                Frame::ConnectorEvent(1, tool("PRIVATE_TOOL", ToolStatus::Started)),
                Frame::Denied(Some("PRIVATE_TOOL")),
            ]),
            Script::new(vec![Frame::Wait(Duration::from_secs(10))]),
        ],
        Some(ConnectorId::CodexAppServer),
    );
    let mut profile = cli_profile();
    let ConnectorConfig::Codex(codex) = &mut profile.config else {
        unreachable!()
    };
    codex
        .cli
        .environment
        .insert("PRIVATE_SECRET".into(), "PRIVATE_SECRET".into());
    profile.model = "PRIVATE_ACCOUNT".into();
    profile.limits.no_progress = Duration::from_secs(3);
    for expected in [FinalStatus::Completed, FinalStatus::Uncertain] {
        let operation = client
            .run(profile.clone(), Request::text("PRIVATE_PROMPT"))
            .await
            .unwrap();
        let (outcome, events) = outcome_and_events(operation).await;
        assert_eq!(outcome.status, expected);
        assert!(!format!("{outcome:?} {events:?}").contains("PRIVATE_TOOL"));
    }
    let no_text = client
        .run(profile, Request::text("PRIVATE_PROMPT"))
        .await
        .unwrap()
        .result()
        .await;
    assert!(
        no_text
            .diagnostics
            .contains(&Diagnostic::NoProgressDeadline)
    );
    assert_eq!(no_text.timings.first_text, None);
    assert_eq!(no_text.timings.turn, None);
    assert_eq!(no_text.timings.finalization, None);
    assert_eq!(
        no_text.timings.longest_wait,
        Some(ProgressWait {
            elapsed: Duration::from_secs(3),
            since: TurnStage::Accepted,
        })
    );
    let output = output.lock().unwrap();
    assert!(output.contains("Completed"), "captured fields: {output:?}");
    assert!(output.contains("ToolDenied"), "captured fields: {output:?}");
    assert!(output.contains("stage=Accepted\nwait_ms=3000"));
    assert!(output.contains("attempt_id=1\n"));
    assert!(output.contains("longest_wait_ms=3000\n"));
    assert!(!output.contains("provider_total_ms="));
    for sentinel in [
        "PRIVATE_PROMPT",
        "PRIVATE_OUTPUT",
        "PRIVATE_SECRET",
        "PRIVATE_ACCOUNT",
        "PRIVATE_TOOL",
        "/tmp",
    ] {
        assert!(!output.contains(sentinel));
    }
}

#[tokio::test(start_paused = true)]
async fn skips_the_first_poll_when_cancelled_or_expired_at_open() {
    for cancel in [true, false] {
        let wall = Duration::from_secs(1);
        let peer = Arc::new(Peer {
            scripts: Mutex::new([Script::new(vec![completed()])].into()),
            startup_delay: if cancel { Duration::ZERO } else { wall },
            ..Peer::default()
        });
        let client = Client {
            inner: Arc::new(Runtime::new(vec![peer.clone()])),
            allow_unqualified_one_shot: false,
        };
        let mut request = Request::text("fixture");
        request.limits.wall_time = Some(wall);
        let operation = client.run(profile(), request).await.unwrap();
        if cancel {
            *peer.stop_on_open.lock().unwrap() = Some(operation.stop.clone());
        }
        let result = operation.result().await;
        assert_eq!(peer.dispatches.load(Ordering::Relaxed), 0);
        assert_eq!(result.provider_status, None);
        assert_eq!(result.timings.reconciliation, None);
        assert!(result.timings.cleanup.is_some());
        if cancel {
            assert_eq!(result.status, FinalStatus::Cancelled);
            assert!(result.diagnostics.is_empty());
        } else {
            assert_eq!(result.status, FinalStatus::Rejected);
            assert_eq!(result.diagnostics, [Diagnostic::WallDeadline]);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn cancellation_after_provider_completion_waits_for_clean_end() {
    for clean in [true, false] {
        let terminal_consumed = Arc::new(Notify::new());
        let wait = if clean {
            Frame::WaitForStop
        } else {
            Frame::Wait(Duration::from_secs(60))
        };
        let (client, _) = client(
            vec![Script::new(vec![
                completed(),
                Frame::Notify(terminal_consumed.clone()),
                wait,
            ])],
            None,
        );
        let operation = run(&client, profile()).await;
        terminal_consumed.notified().await;
        let report = operation.cancel().await;
        let outcome = operation.result().await;
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        assert_eq!(report.status, outcome.status);
        if clean {
            assert_eq!(outcome.status, FinalStatus::Completed);
            assert!(outcome.diagnostics.is_empty());
        } else {
            assert_eq!(outcome.status, FinalStatus::Uncertain);
            assert_eq!(outcome.diagnostics, [Diagnostic::InvalidTerminal]);
            assert_eq!(outcome.timings.reconciliation, Some(Duration::from_secs(5)));
        }
    }
}
