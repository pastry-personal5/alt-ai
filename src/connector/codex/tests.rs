use super::*;
use crate::{
    CliConfig, CliPolicy, Client, CodexConfig, ConnectorConfig, Event, Limits, ModelReasoning,
    Profile, ReasoningEffort, Request, testing::FixtureDirs,
};
use std::{collections::BTreeMap, os::unix::process::ExitStatusExt, process::ExitStatus};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf},
    sync::mpsc,
};

mod candidates;

struct Peer {
    incoming: BufReader<ReadHalf<DuplexStream>>,
    outgoing: WriteHalf<DuplexStream>,
    catalog: bool,
}

impl Peer {
    async fn message(&mut self) -> Value {
        let mut line = String::new();
        assert_ne!(
            timeout(Duration::from_secs(2), self.incoming.read_line(&mut line))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        serde_json::from_str(&line).unwrap()
    }

    async fn expect(&mut self, method: &str) -> Value {
        let message = self.message().await;
        assert_eq!(message["method"], method, "{message}");
        message
    }

    async fn send(&mut self, value: Value) {
        self.outgoing
            .write_all(format!("{value}\n").as_bytes())
            .await
            .unwrap();
    }

    async fn reply(&mut self, request: &Value, result: Value) {
        self.send(json!({"id":request["id"],"result":result})).await;
    }

    async fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"method":method,"params":params})).await;
    }

    async fn initialize(&mut self, agent: &str) {
        let init = self.expect("initialize").await;
        assert_eq!(init["params"]["clientInfo"]["name"], "alt-ai");
        self.notify("remoteControl/status/changed", json!({"status":"disabled"}))
            .await;
        self.reply(&init, json!({"userAgent":agent})).await;
        self.expect("initialized").await;
    }

    async fn prepare(&mut self, model: &str, thread: &str) {
        self.prepare_conversation(model, thread, Conversation::Ephemeral)
            .await;
    }

    async fn prepare_conversation(
        &mut self,
        model: &str,
        thread: &str,
        conversation: Conversation<'_>,
    ) {
        let hooks = self.expect("hooks/list").await;
        let workspace = &hooks["params"]["cwds"][0];
        self.reply(
            &hooks,
            json!({"data":[{"cwd":workspace,"errors":[],"hooks":[]}]}),
        )
        .await;
        let config = self.expect("config/read").await;
        assert_eq!(
            config["params"],
            json!({"cwd":workspace,"includeLayers":false})
        );
        self.reply(
            &config,
            json!({"config":{"mcp_servers":{"a.b":{}, "a b":{}}}}),
        )
        .await;
        let mut expected = json!({"cwd":workspace,"model":model,
            "sandbox":"read-only","approvalPolicy":"never","config":{"mcp_servers":{
            "a.b":{"enabled":false},"a b":{"enabled":false}}}});
        let ephemeral = matches!(conversation, Conversation::Ephemeral);
        let method = if let Conversation::Resume(id) = conversation {
            expected["threadId"] = json!(id);
            expected["excludeTurns"] = json!(true);
            "thread/resume"
        } else {
            expected["ephemeral"] = json!(ephemeral);
            "thread/start"
        };
        let start = self.expect(method).await;
        assert_eq!(start["params"], expected);
        self.reply(
            &start,
            json!({"cwd":workspace,"model":model,"sandbox":{"type":"readOnly"},
            "approvalPolicy":"never","thread":{"ephemeral":ephemeral,"id":thread}}),
        )
        .await;
        let inventory = self.expect("mcpServerStatus/list").await;
        assert_eq!(inventory["params"]["threadId"], thread);
        assert_eq!(inventory["params"]["detail"], "full");
        self.reply(&inventory, json!({"data":[]})).await;
    }

    async fn accept(&mut self, start: &Value, turn: &str) {
        self.reply(start, json!({"turn":{"id":turn,"status":"inProgress"}}))
            .await;
    }

    async fn complete(&mut self, thread: &str, turn: &str, status: &str) {
        self.notify(
            "turn/completed",
            json!({"threadId":thread,"turn":{"id":turn,"status":status}}),
        )
        .await;
    }

    async fn unsubscribe(&mut self, expected_thread: &str) {
        let unsub = self.expect("thread/unsubscribe").await;
        assert_eq!(unsub["params"]["threadId"], expected_thread);
        self.reply(&unsub, json!({"status":"unsubscribed"})).await;
    }

    async fn closed(&mut self) {
        let mut line = String::new();
        assert_eq!(
            timeout(Duration::from_secs(2), self.incoming.read_line(&mut line))
                .await
                .unwrap()
                .unwrap(),
            0,
            "{line}"
        );
    }
}

fn fixture() -> (Codex, mpsc::UnboundedReceiver<Peer>) {
    let (send, recv) = mpsc::unbounded_channel();
    let launch: Arc<Launch> = Arc::new(move |profile: &ResolvedProfile, model: Option<&str>| {
        let args = policy::launch_args(profile, None);
        assert!(args.starts_with(&["app-server".into(), "--listen".into(), "stdio://".into()]));
        let (client, server) = tokio::io::duplex(1024);
        let (output, input) = tokio::io::split(client);
        let (input_from_client, outgoing) = tokio::io::split(server);
        send.send(Peer {
            incoming: BufReader::new(input_from_client),
            outgoing,
            catalog: model.is_some(),
        })
        .ok()
        .unwrap();
        let pipe = CliPipe::scripted(
            input,
            output,
            &profile.profile.limits,
            ExitStatus::from_raw(0),
        );
        Box::pin(async move { Ok(Worker::new(pipe, None)) })
    });
    (
        Codex {
            launch,
            pool: Arc::default(),
            retained: None,
        },
        recv,
    )
}

fn profile(dirs: &FixtureDirs) -> Profile {
    Profile {
        id: "codex-fixture".into(),
        revision: 0,
        model: "fixture-model".into(),
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable: "/bin/sh".into(),
                search_path: vec!["/bin".into(), "/usr/bin".into()],
                workspace: dirs.second.clone(),
                login_home: dirs.first.clone(),
                environment: BTreeMap::new(),
                credential: None,
                policy: CliPolicy::default(),
            },
            home: None,
            filesystem: None,
        }),
        limits: Limits::default(),
    }
}

fn scoped(thread: &str, turn: &str, data: Value) -> Value {
    let mut data = data;
    data["threadId"] = json!(thread);
    data["turnId"] = json!(turn);
    data
}

#[tokio::test]
async fn codex_completes_text_through_connector_and_reuses_worker() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0 (synthetic; arm64)").await;
        for (thread, effort) in [
            ("thread-off", "none"),
            ("thread-minimal", "minimal"),
            ("thread-max", "max"),
            ("thread-low", "low"),
            ("thread-medium", "medium"),
            ("thread-high", "high"),
            ("thread-extra", "xhigh"),
        ] {
            let turn = "turn";
            peer.prepare("overridden", thread).await;
            let request = peer.expect("turn/start").await;
            assert_eq!(
                request["params"],
                json!({"input":[{"type":"text","text":"first"},{"type":"text","text":"second"}],
                "threadId":thread,"effort":effort})
            );
            let scope = |data| scoped(thread, turn, data);
            let item = |id, phase, text| {
                scope(json!({"item":{"type":"agentMessage","id":id,"phase":phase,"text":text}}))
            };
            let delta = |id, text| scope(json!({"itemId":id,"delta":text}));
            peer.notify(
                "item/agentMessage/delta",
                delta("comment", "private commentary"),
            )
            .await;
            peer.notify("item/agentMessage/delta", delta("answer", "hel"))
                .await;
            peer.notify(
                "item/agentMessage/delta",
                scoped("wrong", turn, json!({"itemId":"answer","delta":"ignored"})),
            )
            .await;
            peer.complete(thread, "wrong", "failed").await;
            peer.accept(&request, turn).await;
            peer.notify(
                "item/completed",
                item("comment", "commentary", "private commentary"),
            )
            .await;
            peer.notify("item/agentMessage/delta", delta("answer", "lo"))
                .await;
            peer.notify("item/completed", item("answer", "final_answer", "hello"))
                .await;
            for (input, output) in [(9, 2), (12, 3)] {
                peer.notify(
                    "thread/tokenUsage/updated",
                    scope(
                        json!({"tokenUsage":{"total":{"inputTokens":input,"outputTokens":output},
                    "last":{"inputTokens":1,"outputTokens":1}}}),
                    ),
                )
                .await;
            }
            peer.notify("model/rerouted", scope(json!({"toModel":"effective"})))
                .await;
            peer.complete(thread, turn, "completed").await;
            peer.unsubscribe(thread).await;
        }
        peer.closed().await;
    });
    for effort in [
        ReasoningEffort::Off,
        ReasoningEffort::Minimal,
        ReasoningEffort::Max,
        ReasoningEffort::Low,
        ReasoningEffort::Medium,
        ReasoningEffort::High,
        ReasoningEffort::ExtraHigh,
    ] {
        let mut request = Request::text("first");
        request.messages.extend(Request::text("second").messages);
        request.model = Some("overridden".into());
        request.options = ProviderOptions::Codex(CodexOptions {
            reasoning_effort: Some(effort),
        });
        let operation = client.run(profile(&dirs), request).await.unwrap();
        let mut stream = operation.events().unwrap();
        let mut text = String::new();
        while let Some(event) = stream.recv().await {
            if let Event::Text(part) = event {
                text.push_str(&part);
            }
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.text, "hello");
        assert_eq!(text, "hello");
        assert_eq!(outcome.effective_model.as_deref(), Some("effective"));
        assert_eq!(
            (outcome.usage.input_tokens, outcome.usage.output_tokens),
            (Some(12), Some(3))
        );
    }
    drop(client);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_denies_request_before_acceptance() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        for (id, method) in [
            (json!(4), "mcpServer/elicitation/request"),
            (json!("tool-id"), "unknown/request"),
        ] {
            peer.send(json!({"id":id,"method":method,"params":{"secret":"synthetic"}}))
                .await;
            let reply = peer.message().await;
            assert_eq!(reply["id"], id);
            assert!(reply.get("error").is_some());
        }
        peer.accept(&start, "turn").await;
        peer.complete("thread", "turn", "completed").await;
        peer.closed().await;
    });
    let operation = client
        .run(profile(&dirs), Request::text("hello"))
        .await
        .unwrap();
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolDenied));
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_waits_for_matching_interrupt() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let (ready, streaming) = tokio::sync::oneshot::channel();
    let (finished, may_finish) = tokio::sync::oneshot::channel();
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        ready.send(()).unwrap();
        let interrupt = peer.expect("turn/interrupt").await;
        assert_eq!(
            interrupt["params"],
            json!({"threadId":"thread","turnId":"turn"})
        );
        peer.reply(
            &interrupt,
            json!({"turn":{"id":"turn","status":"inProgress"}}),
        )
        .await;
        peer.complete("thread", "different", "interrupted").await;
        may_finish.await.unwrap();
        peer.complete("thread", "turn", "interrupted").await;
        peer.closed().await;
    });
    let operation = client
        .run(profile(&dirs), Request::text("hello"))
        .await
        .unwrap();
    streaming.await.unwrap();
    let mut cancellation = Box::pin(operation.cancel());
    assert!(
        timeout(Duration::from_millis(50), &mut cancellation)
            .await
            .is_err()
    );
    finished.send(()).unwrap();
    assert_eq!(cancellation.await.status, FinalStatus::Cancelled);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_readiness_uses_a_fresh_worker_without_a_turn() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        let account = peer.expect("account/read").await;
        assert_eq!(account["params"]["refreshToken"], false);
        peer.reply(&account, json!({"requiresOpenaiAuth":false,"account":null}))
            .await;
        let models = peer.expect("model/list").await;
        peer.reply(&models, json!({"data":[],"nextCursor":"next"}))
            .await;
        let models = peer.expect("model/list").await;
        assert_eq!(models["params"]["cursor"], "next");
        peer.reply(&models, json!({"data":[{"model":"fixture-model"}]}))
            .await;
        peer.closed().await;
    });
    let report = client.check(&profile(&dirs)).await;
    assert_eq!(
        (
            report.transport,
            report.authentication,
            report.model,
            report.tools,
            report.inference
        ),
        (
            StageStatus::Passed,
            StageStatus::Passed,
            StageStatus::Passed,
            StageStatus::Inapplicable,
            StageStatus::Unknown
        )
    );
    assert_eq!(report.provider_version.as_deref(), Some("0.172.0"));
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_readiness_retires_an_invalid_rpc_stream() {
    for (reply, can_continue) in [
        (
            json!({"id":"provider","method":"unknown/server/request"}),
            false,
        ),
        (json!({"id":0,"result":{}}), false),
        (json!({"error":{"code":-32000,"message":"synthetic"}}), true),
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            let account = peer.expect("account/read").await;
            let mut reply = reply;
            if can_continue {
                reply["id"] = account["id"].clone();
            }
            peer.send(reply).await;
            if can_continue {
                let models = peer.expect("model/list").await;
                peer.reply(&models, json!({"data":[{"model":"fixture-model"}]}))
                    .await;
            }
            peer.closed().await;
        });
        let report = client.check(&profile(&dirs)).await;
        assert_eq!(report.transport, StageStatus::Passed);
        assert_eq!(report.provider_version.as_deref(), Some("0.172.0"));
        assert_eq!(report.authentication, StageStatus::Unknown);
        assert_eq!(
            report.model,
            if can_continue {
                StageStatus::Passed
            } else {
                StageStatus::Unknown
            }
        );
        provider.await.unwrap();
    }
}

#[test]
fn codex_maps_terminal_statuses_and_limits_resources() {
    for (status, error, result) in [
        ("completed", json!(null), (FinalStatus::Completed, None)),
        ("interrupted", json!(null), (FinalStatus::Cancelled, None)),
        (
            "failed",
            json!("usageLimitExceeded"),
            (FinalStatus::Failed, Some(Diagnostic::RateLimited)),
        ),
        (
            "failed",
            json!({"rateLimitExceeded":{}}),
            (FinalStatus::Failed, Some(Diagnostic::RateLimited)),
        ),
        (
            "failed",
            json!("unauthorized"),
            (FinalStatus::Failed, Some(Diagnostic::AuthenticationFailed)),
        ),
        (
            "failed",
            json!("modelNotFound"),
            (FinalStatus::Failed, Some(Diagnostic::ModelUnavailable)),
        ),
        ("failed", json!("cyberPolicy"), (FinalStatus::Refused, None)),
        ("failed", json!("bioPolicy"), (FinalStatus::Refused, None)),
        (
            "failed",
            json!("misalignmentPolicyViolation"),
            (FinalStatus::Refused, None),
        ),
        ("failed", json!("unknown"), (FinalStatus::Failed, None)),
        ("failed", json!(null), (FinalStatus::Failed, None)),
    ] {
        assert_eq!(
            turn::terminal(&json!({"status":status,"error":{"codexErrorInfo":error}})),
            Ok(result)
        );
    }
    for status in [json!("inProgress"), json!("unknown"), json!(4), json!(null)] {
        assert_eq!(
            turn::terminal(&json!({"status":status})),
            Err(Diagnostic::InvalidTerminal)
        );
    }
    for filesystem in [false, true] {
        for server in [policy::FILESYSTEM_SERVER, "codex", "other", ""] {
            for tool in [
                "list_mcp_resources",
                "list_mcp_resource_templates",
                "read_mcp_resource",
            ] {
                let allowed = filesystem
                    && (server == policy::FILESYSTEM_SERVER
                        || (server == "codex" && tool != "read_mcp_resource"));
                let item = json!({"type":"mcpToolCall","server":server,"tool":tool});
                for completed in [false, true] {
                    let result =
                        turn::tool_record(&item, completed, &Default::default(), filesystem);
                    assert_eq!(matches!(result, Ok(ConnectorEventKind::Progress)), allowed);
                }
            }
        }
    }
}

#[test]
fn validates_codex_filesystem() {
    use crate::CodexFilesystem;
    use std::{
        fs,
        os::unix::{
            ffi::OsStringExt,
            fs::{PermissionsExt, symlink},
        },
        path::PathBuf,
    };
    let dirs = FixtureDirs::new();
    let command = dirs.root.join("server");
    fs::write(&command, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&command, fs::Permissions::from_mode(0o700)).unwrap();
    let command_alias = dirs.root.join("server alias");
    let folder_alias = dirs.root.join("folder alias");
    symlink(&command, &command_alias).unwrap();
    symlink(&dirs.first, &folder_alias).unwrap();
    let mut profile = profile(&dirs);
    let ConnectorConfig::Codex(config) = &mut profile.config else {
        unreachable!()
    };
    config.filesystem = Some(CodexFilesystem {
        command: command_alias,
        extra_folders: vec![
            dirs.second.clone(),
            folder_alias,
            dirs.first.clone(),
            "/".into(),
        ],
    });
    let resolved = ResolvedProfile::resolve(&profile).unwrap();
    let filesystem = policy::config(&resolved).filesystem.as_ref().unwrap();
    assert_eq!(filesystem.command, command.canonicalize().unwrap());
    assert_eq!(
        filesystem.extra_folders,
        [PathBuf::from("/"), dirs.first.canonicalize().unwrap()]
    );

    let private = dirs.root.join("unreadable");
    fs::create_dir(&private).unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o0)).unwrap();
    let not_executable = dirs.root.join("not executable");
    fs::write(&not_executable, "synthetic").unwrap();
    let invalid_utf = dirs
        .root
        .join(std::ffi::OsString::from_vec(vec![b'x', 0xff]));
    let _ = fs::create_dir(&invalid_utf);
    let mut bad_folders = vec![
        PathBuf::from("relative"),
        dirs.root.join("missing"),
        command.clone(),
        invalid_utf,
    ];
    if private.read_dir().is_err() {
        bad_folders.push(private.clone());
    }
    for folder in bad_folders {
        let mut invalid = profile.clone();
        let ConnectorConfig::Codex(config) = &mut invalid.config else {
            unreachable!()
        };
        config.filesystem.as_mut().unwrap().extra_folders = vec![folder];
        assert!(matches!(
            ResolvedProfile::resolve(&invalid),
            Err(Error::InvalidProfile)
        ));
    }
    fs::set_permissions(private, fs::Permissions::from_mode(0o700)).unwrap();
    for command in [
        PathBuf::from("relative"),
        dirs.root.join("missing"),
        not_executable,
    ] {
        let mut invalid = profile.clone();
        let ConnectorConfig::Codex(config) = &mut invalid.config else {
            unreachable!()
        };
        config.filesystem.as_mut().unwrap().command = command;
        assert!(matches!(
            ResolvedProfile::resolve(&invalid),
            Err(Error::InvalidProfile)
        ));
    }
    for name in [
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "CODEX_ACCESS_TOKEN",
        "NODE_OPTIONS",
        "BASH_ENV",
        "ENV",
        "ZDOTDIR",
        "DYLD_INSERT_LIBRARIES",
    ] {
        let mut invalid = profile.clone();
        let ConnectorConfig::Codex(config) = &mut invalid.config else {
            unreachable!()
        };
        config
            .cli
            .environment
            .insert(name.into(), "synthetic".into());
        assert!(matches!(
            ResolvedProfile::resolve(&invalid),
            Err(Error::InvalidProfile)
        ));
    }
}

fn work(profile: &Profile, request: Request) -> Turn {
    Turn {
        profile: ResolvedProfile::resolve(profile).unwrap(),
        shape: crate::runtime::TurnShape::new(&request, crate::runtime::Mode::OneShot, false),
        request,
        model: profile.model.clone(),
        operation_id: 42,
        native_session: None,
        compact: false,
        audio: None,
    }
}

#[test]
fn scopes_workers_to_process_settings() {
    let dirs = FixtureDirs::new();
    let mut fixed = profile(&dirs);
    let ConnectorConfig::Codex(settings) = &mut fixed.config else {
        unreachable!()
    };
    settings.filesystem = Some(crate::CodexFilesystem {
        command: "/bin/sh".into(),
        extra_folders: Vec::new(),
    });
    let key = |profile: &Profile| work(profile, Request::text("synthetic")).worker_key();
    let base = key(&fixed);
    let changes: [fn(&mut Profile); 4] = [
        |profile| profile.revision += 1,
        |profile| profile.limits.stderr_bytes += 1,
        |profile| profile.model.push_str("-changed"),
        |profile| profile.id.push_str("-changed"),
    ];
    for change in changes {
        let mut modified = fixed.clone();
        change(&mut modified);
        assert!(key(&modified) != base);
    }
    for change in [0, 1, 2, 3] {
        let mut modified = fixed.clone();
        let ConnectorConfig::Codex(config) = &mut modified.config else {
            unreachable!()
        };
        match change {
            0 => config.filesystem.as_mut().unwrap().command = "/bin/cat".into(),
            1 => config
                .filesystem
                .as_mut()
                .unwrap()
                .extra_folders
                .push(dirs.first.clone()),
            2 => {
                config
                    .cli
                    .policy
                    .allowed_tools
                    .insert("read_text_file".into());
            }
            _ => {
                config.cli.policy.allowed_tools.insert("web_search".into());
            }
        }
        assert!(key(&modified) != base);
    }
    fixed.limits.wire_bytes += 1;
    assert!(key(&fixed) == base);
}

#[tokio::test]
async fn rejects_unsupported_codex_roles() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    for role in [crate::Role::System, crate::Role::Assistant] {
        let mut request = Request::text("synthetic");
        request.messages[0].role = role;
        assert!(matches!(
            client.run(profile(&dirs), request).await,
            Err(Error::InvalidRequest)
        ));
    }
    assert!(launches.try_recv().is_err());
    let _operation = client
        .run(profile(&dirs), Request::text("synthetic"))
        .await
        .unwrap();
    assert!(launches.recv().await.is_some());
}

#[tokio::test]
async fn codex_sends_turn_once_on_first_poll() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let (release, wait) = tokio::sync::oneshot::channel();
    let (started, confirmed) = tokio::sync::oneshot::channel();
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        assert!(
            timeout(Duration::from_millis(40), peer.message())
                .await
                .is_err()
        );
        release.send(()).unwrap();
        let start = peer.expect("turn/start").await;
        assert!(start.to_string().contains("not-before-poll"));
        assert!(
            timeout(Duration::from_millis(40), peer.message())
                .await
                .is_err(),
            "duplicated turn"
        );
        confirmed.await.unwrap();
        peer.accept(&start, "turn").await;
        peer.complete("thread", "turn", "completed").await;
        peer.unsubscribe("thread").await;
    });
    let mut exchange = connector
        .open(work(&profile(&dirs), Request::text("not-before-poll")))
        .await
        .unwrap();
    drop(exchange.next());
    wait.await.unwrap();
    for _ in 0..2 {
        assert!(
            timeout(Duration::from_millis(25), exchange.next())
                .await
                .is_err()
        );
    }
    started.send(()).unwrap();
    let result = exchange.next().await.unwrap().unwrap();
    assert!(matches!(result.kind, ConnectorEventKind::Accepted));
    let terminal = exchange.next().await.unwrap().unwrap();
    assert!(matches!(
        terminal.kind,
        ConnectorEventKind::Terminal {
            status: FinalStatus::Completed,
            ..
        }
    ));
    assert!(exchange.next().await.unwrap().is_none());
    assert!(exchange.cleanup().await);
    provider.await.unwrap();
}

#[tokio::test]
async fn worker_rejects_reply_before_request_is_written() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let profile = ResolvedProfile::resolve(&profile(&dirs)).unwrap();
    let mut worker = (connector.launch)(&profile, None).await.unwrap();
    let mut peer = launches.recv().await.unwrap();
    // The peer never reads from the 1024-byte pipe.
    let id = worker
        .request("turn/start", json!({"input":"x".repeat(4096)}))
        .unwrap();
    peer.send(json!({"id":id,"result":{"turn":{"id":"turn"}}}))
        .await;
    assert!(matches!(
        worker.recv().await,
        Err(Diagnostic::InvalidTerminal)
    ));
}

#[tokio::test]
async fn worker_rejects_unmatched_responses_and_keeps_notifications() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let profile = ResolvedProfile::resolve(&profile(&dirs)).unwrap();
    let mut worker = (connector.launch)(&profile, Some(&profile.profile.model))
        .await
        .unwrap();
    let mut peer = launches.recv().await.unwrap();
    let provider = tokio::spawn(async move {
        let request = peer.expect("known").await;
        peer.notify("first", json!({})).await;
        peer.reply(&request, json!({"ok":true})).await;
        let request = peer.expect("duplicate").await;
        peer.reply(&request, json!({})).await;
        peer.reply(&request, json!({})).await;
    });
    assert_eq!(
        worker.call("known", json!({})).await,
        Ok(Ok(json!({"ok":true})))
    );
    assert!(
        matches!(worker.deferred.pop_front(),Some(Message::Notification { method,.. }) if method == "first")
    );
    assert_eq!(worker.call("duplicate", json!({})).await, Ok(Ok(json!({}))));
    assert!(matches!(
        worker.recv().await,
        Err(Diagnostic::InvalidTerminal)
    ));
    provider.await.unwrap();
}

#[tokio::test]
async fn policy_rejects_unconfirmed_threads() {
    for variant in [
        "hook",
        "hook-error",
        "hook-workspace",
        "hook-start",
        "disallowed-tool-start",
        "sandbox",
        "approval",
        "ephemeral",
        "cwd",
        "model",
        "thread-id",
        "server-conflict",
        "unexpected-start",
        "remote-change",
        "remote-missing",
        "remote-connecting",
        "remote-errored",
        "remote-invalid",
        "server-request",
        "cursor",
        "resources",
        "resource-templates",
        "tools",
        "required-server",
        "missing-read-tool",
        "eleventh-page",
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            if variant == "remote-missing" {
                let init = peer.expect("initialize").await;
                peer.reply(&init, json!({"userAgent":"alt-ai/0.172.0"}))
                    .await;
                peer.expect("initialized").await;
            } else {
                peer.initialize("alt-ai/0.172.0").await;
            }
            let hooks = peer.expect("hooks/list").await;
            let cwd = &hooks["params"]["cwds"][0];
            let mut data = json!({"data":[{"cwd":cwd,"hooks":[],"errors":[]}]});
            if variant == "hook" {
                data["data"][0]["hooks"] = json!([{"name":"synthetic"}]);
            }
            if variant == "hook-error" {
                data["data"][0]["errors"] = json!([{"error":"synthetic"}]);
            }
            if variant == "hook-workspace" {
                data["data"][0]["cwd"] = json!("/");
            }
            peer.reply(&hooks, data).await;
            if matches!(variant, "hook" | "hook-error" | "hook-workspace") {
                return peer.closed().await;
            }
            let config = peer.expect("config/read").await;
            let config_data = if variant == "server-conflict" {
                json!({"config":{"mcp_servers":{"alt_ai_filesystem":{}}}})
            } else {
                json!({"config":{}})
            };
            peer.reply(&config, config_data).await;
            if variant == "server-conflict" {
                return peer.closed().await;
            }
            let thread = peer.expect("thread/start").await;
            let mut data = json!({"cwd":cwd,"model":"fixture-model","sandbox":{"type":"readOnly"},
                "approvalPolicy":"never","thread":{"ephemeral":true,"id":"thread"}});
            match variant {
                "sandbox" => data["sandbox"]["type"] = json!("dangerFullAccess"),
                "approval" => data["approvalPolicy"] = json!("on-request"),
                "ephemeral" => data["thread"]["ephemeral"] = json!(false),
                "cwd" => data["cwd"] = json!("/"),
                "model" => data["model"] = json!("incorrect"),
                "thread-id" => data["thread"]["id"] = json!(""),
                _ => {}
            }
            peer.reply(&thread, data).await;
            if matches!(
                variant,
                "sandbox" | "approval" | "ephemeral" | "cwd" | "model" | "thread-id"
            ) {
                return peer.closed().await;
            }
            let inventory = peer.expect("mcpServerStatus/list").await;
            match variant {
                "unexpected-start" => {
                    peer.notify(
                        "mcpServer/startupStatus/updated",
                        json!({"name":"unexpected","status":"ready"}),
                    )
                    .await;
                    peer.reply(&inventory, json!({"data":[]})).await;
                }
                "hook-start" => {
                    peer.notify("hook/started", json!({"threadId":"thread"}))
                        .await;
                    peer.reply(&inventory, json!({"data":[]})).await;
                }
                "disallowed-tool-start" => {
                    peer.notify(
                        "item/started",
                        scoped(
                            "thread",
                            "unexpected-turn",
                            json!({"item":{"type":"commandExecution"}}),
                        ),
                    )
                    .await;
                    peer.reply(&inventory, json!({"data":[]})).await;
                }
                "remote-missing" => peer.reply(&inventory, json!({"data":[]})).await,
                "remote-change" | "remote-connecting" | "remote-errored" | "remote-invalid" => {
                    let status = match variant {
                        "remote-change" => json!("connected"),
                        "remote-connecting" => json!("connecting"),
                        "remote-errored" => json!("errored"),
                        _ => json!(21),
                    };
                    peer.notify("remoteControl/status/changed", json!({"status":status}))
                        .await;
                }
                "server-request" => {
                    peer.send(json!({"id":"request","method":"synthetic/request"}))
                        .await;
                }
                "eleventh-page" => {
                    let mut page = inventory;
                    for i in 0..10 {
                        peer.reply(&page, json!({"data":[],"nextCursor":i.to_string()}))
                            .await;
                        if i < 9 {
                            page = peer.expect("mcpServerStatus/list").await;
                        }
                    }
                }
                "required-server" | "missing-read-tool" => {
                    let tools = if variant == "required-server" {
                        peer.notify("mcpServer/startupStatus/updated",
                            json!({"threadId":"thread","name":"alt_ai_filesystem","status":"failed"})).await;
                        json!({"read_text_file":{"name":"read_text_file"},"read_media_file":{"name":"read_media_file"}})
                    } else {
                        json!({"read_text_file":{"name":"read_text_file"}})
                    };
                    peer.reply(&inventory,json!({"data":[{
                        "name":"alt_ai_filesystem","tools":tools,"resources":[],"resourceTemplates":[]
                    }]})).await;
                }
                "cursor" => {
                    peer.reply(&inventory, json!({"data":[],"nextCursor":"repeated"}))
                        .await;
                    let next = peer.expect("mcpServerStatus/list").await;
                    peer.reply(&next, json!({"data":[],"nextCursor":"repeated"}))
                        .await;
                }
                "resources" | "resource-templates" | "tools" => {
                    peer.reply(&inventory, json!({"data":[],"nextCursor":"next"}))
                        .await;
                    let next = peer.expect("mcpServerStatus/list").await;
                    let mut entry =
                        json!({"name":"other","tools":{},"resources":[],"resourceTemplates":[]});
                    match variant {
                        "resources" => entry["resources"] = json!([{}]),
                        "resource-templates" => entry["resourceTemplates"] = json!([{}]),
                        _ => entry["tools"] = json!({"unlisted":{}}),
                    }
                    peer.reply(&next, json!({"data":[entry]})).await;
                }
                _ => unreachable!(),
            }
            peer.closed().await;
        });
        let mut profile = profile(&dirs);
        if matches!(variant, "required-server" | "missing-read-tool") {
            let ConnectorConfig::Codex(config) = &mut profile.config else {
                unreachable!()
            };
            config.filesystem = Some(crate::CodexFilesystem {
                command: "/bin/sh".into(),
                extra_folders: Vec::new(),
            });
            config
                .cli
                .policy
                .allowed_tools
                .extend(["read_text_file".into(), "read_media_file".into()]);
        }
        let outcome = client
            .run(profile, Request::text("not-dispatched"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(
            outcome.status,
            FinalStatus::Rejected,
            "{variant}: {outcome:?}"
        );
        assert_eq!(
            outcome.diagnostics,
            [Diagnostic::ToolUnavailable],
            "{variant}"
        );
        provider.await.unwrap();
    }
}

#[tokio::test]
async fn codex_pool_retires_idle_policy_changes() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let (parked, wait_for_parked) = tokio::sync::oneshot::channel();
    let (retired, wait_for_retired) = tokio::sync::oneshot::channel();
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread-old").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.complete("thread-old", "turn", "completed").await;
        peer.unsubscribe("thread-old").await;
        wait_for_parked.await.unwrap();
        peer.notify(
            "remoteControl/status/changed",
            json!({"status":"connecting"}),
        )
        .await;
        peer.closed().await;
        retired.send(()).unwrap();

        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread-new").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.complete("thread-new", "turn", "completed").await;
        peer.unsubscribe("thread-new").await;
        peer.closed().await;
    });
    let operation = client
        .run(profile(&dirs), Request::text("synthetic"))
        .await
        .unwrap();
    assert_eq!(operation.result().await.status, FinalStatus::Completed);
    parked.send(()).unwrap();
    wait_for_retired.await.unwrap();
    let operation = client
        .run(profile(&dirs), Request::text("synthetic"))
        .await
        .unwrap();
    assert_eq!(operation.result().await.status, FinalStatus::Completed);
    drop(client);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_drops_worker_if_unsubscribe_receives_request() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        for thread in ["disqualified", "new"] {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("fixture-model", thread).await;
            let start = peer.expect("turn/start").await;
            peer.accept(&start, "turn").await;
            peer.complete(thread, "turn", "completed").await;
            peer.expect("thread/unsubscribe").await;
            peer.send(json!({"id":"blocked","method":"unknown/server/request"}))
                .await;
            peer.closed().await;
        }
    });
    for _ in 0..2 {
        let operation = client
            .run(profile(&dirs), Request::text("synthetic"))
            .await
            .unwrap();
        assert_eq!(operation.result().await.status, FinalStatus::Completed);
    }
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_retries_once_if_a_reused_worker_loses_transport_before_thread() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "original").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.complete("original", "turn", "completed").await;
        peer.unsubscribe("original").await;
        peer.expect("hooks/list").await;
        peer.notify("hook/started", json!({"threadId":"original"}))
            .await;
        drop(peer);
        let mut retry = launches.recv().await.unwrap();
        retry.initialize("alt-ai/0.172.0").await;
        retry.prepare("fixture-model", "retry").await;
        let start = retry.expect("turn/start").await;
        retry.accept(&start, "turn").await;
        retry.complete("retry", "turn", "failed").await;
        retry.closed().await;
    });
    for expected in [FinalStatus::Completed, FinalStatus::Failed] {
        let operation = client
            .run(profile(&dirs), Request::text("synthetic"))
            .await
            .unwrap();
        assert_eq!(operation.result().await.status, expected);
    }
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_replaces_a_reused_worker_that_exceeds_new_limits() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let (partial, sent) = tokio::sync::oneshot::channel();
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "original").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.complete("original", "turn", "completed").await;
        peer.unsubscribe("original").await;
        peer.outgoing
            .write_all("x".repeat(700).as_bytes())
            .await
            .unwrap();
        partial.send(()).unwrap();
        peer.closed().await;
        let mut retry = launches.recv().await.unwrap();
        retry.initialize("alt-ai/0.172.0").await;
        retry.prepare("fixture-model", "retry").await;
        let start = retry.expect("turn/start").await;
        retry.accept(&start, "turn").await;
        retry.complete("retry", "turn", "completed").await;
        retry.unsubscribe("retry").await;
    });
    let mut profile = profile(&dirs);
    let first = client
        .run(profile.clone(), Request::text("first"))
        .await
        .unwrap();
    assert_eq!(first.result().await.status, FinalStatus::Completed);
    sent.await.unwrap();
    // Let the idle task read the partial record.
    tokio::time::sleep(Duration::from_millis(50)).await;
    profile.limits.record_bytes = 600;
    let second = client
        .run(profile, Request::text("second"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(second.status, FinalStatus::Completed, "{second:?}");
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_does_not_interrupt_after_an_invalid_completion() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        // A delta with no phase and no completed item leaves the answer unfinished.
        peer.notify(
            "item/agentMessage/delta",
            scoped("thread", "turn", json!({"itemId":"item","delta":"partial"})),
        )
        .await;
        peer.complete("thread", "turn", "completed").await;
        peer.closed().await;
    });
    let outcome = client
        .run(profile(&dirs), Request::text("synthetic"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_does_not_retry_transport_loss_after_observing_a_policy_violation() {
    for params in [json!({}), json!({"threadId":"unacknowledged"})] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("fixture-model", "original").await;
            let start = peer.expect("turn/start").await;
            peer.accept(&start, "first").await;
            peer.complete("original", "first", "completed").await;
            peer.unsubscribe("original").await;
            let hooks = peer.expect("hooks/list").await;
            peer.reply(
                &hooks,
                json!({"data":[{
                    "cwd":hooks["params"]["cwds"][0],"errors":[],"hooks":[]
                }]}),
            )
            .await;
            let config = peer.expect("config/read").await;
            peer.reply(&config, json!({"config":{}})).await;
            peer.expect("thread/start").await;
            peer.notify("hook/started", params).await;
            drop(peer);
            launches
        });
        let profile = profile(&dirs);
        let first = client
            .run(profile.clone(), Request::text("first"))
            .await
            .unwrap();
        assert_eq!(first.result().await.status, FinalStatus::Completed);
        let second = client.run(profile, Request::text("second")).await.unwrap();
        let outcome = second.result().await;
        assert_eq!(outcome.status, FinalStatus::Rejected);
        assert_eq!(outcome.diagnostics, [Diagnostic::ToolUnavailable]);
        assert!(provider.await.unwrap().try_recv().is_err());
    }
}

#[tokio::test]
async fn codex_maps_rpc_rejection_and_missing_terminal() {
    for (mode, status) in [
        ("rpc", FinalStatus::Failed),
        ("eof", FinalStatus::Uncertain),
        ("malformed", FinalStatus::Uncertain),
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("fixture-model", "thread").await;
            let start = peer.expect("turn/start").await;
            match mode {
                "rpc" => {
                    peer.send(
                        json!({"id":start["id"],"error":{"code":-32000,"message":"PRIVATE_RPC"}}),
                    )
                    .await
                }
                "malformed" => {
                    peer.accept(&start, "turn").await;
                    peer.outgoing.write_all(b"}\n").await.unwrap();
                }
                _ => peer.accept(&start, "turn").await,
            }
        });
        let outcome = client
            .run(profile(&dirs), Request::text("synthetic"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, status, "{mode}: {outcome:?}");
        match mode {
            "rpc" => assert!(outcome.diagnostics.is_empty()),
            "malformed" => assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal)),
            _ => assert!(outcome.diagnostics.contains(&Diagnostic::TransportFailed)),
        }
        provider.await.unwrap();
    }
}

#[tokio::test]
async fn codex_record_limit_excludes_the_line_feed() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let mut profile = profile(&dirs);
    let done = json!({"method":"turn/completed","params":{"threadId":"thread",
        "turn":{"id":"turn","status":"completed","extra":"x".repeat(512)}}})
    .to_string();
    profile.limits.record_bytes = done.len();
    let operation = client.run(profile, Request::text("fixture")).await.unwrap();
    let mut peer = launches.recv().await.unwrap();
    peer.initialize("alt-ai/0.172.0").await;
    peer.prepare("fixture-model", "thread").await;
    let start = peer.expect("turn/start").await;
    peer.accept(&start, "turn").await;
    peer.outgoing
        .write_all(format!("{done}\n").as_bytes())
        .await
        .unwrap();
    peer.unsubscribe("thread").await;
    assert_eq!(operation.result().await.status, FinalStatus::Completed);
}

#[tokio::test]
async fn codex_rejects_duplicate_terminals_on_either_side_of_acceptance() {
    for early in [true, false] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let operation = client
            .run(profile(&dirs), Request::text("fixture"))
            .await
            .unwrap();
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        let accepted = json!({"id":start["id"],"result":{"turn":{"id":"turn"}}});
        let done = json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":"turn","status":"completed"}}});
        let batch = if early {
            format!("{done}\n{done}\n{accepted}\n")
        } else {
            format!("{accepted}\n{done}\n{done}\n")
        };
        peer.outgoing.write_all(batch.as_bytes()).await.unwrap();
        drop(peer);
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Uncertain, "{outcome:?}");
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
    }
}

#[tokio::test]
async fn codex_accepts_before_delivering_early_messages_and_counts_crlf() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let peer = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        let scope = |data| scoped("thread", "turn", data);
        let frames = [
            json!({"method":"item/agentMessage/delta","params":scope(json!({"itemId":"answer","phase":"final_answer","delta":"a"}))}),
            json!({"method":"item/completed","params":scope(json!({"item":{"type":"agentMessage","id":"answer","phase":"final_answer","text":"a"}}))}),
            json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":"turn","status":"completed"}}}),
            json!({"id":start["id"],"result":{"turn":{"id":"turn"}}}),
        ];
        let mut sizes = Vec::new();
        for frame in frames {
            let frame = format!("{frame}\r\n");
            sizes.push(frame.len());
            peer.outgoing.write_all(frame.as_bytes()).await.unwrap();
        }
        assert_ne!(sizes[0], sizes[3]);
        peer.unsubscribe("thread").await;
        sizes
    });
    let mut exchange = connector
        .open(work(&profile(&dirs), Request::text("synthetic")))
        .await
        .unwrap();
    let accepted = exchange.next().await.unwrap().unwrap();
    assert!(matches!(accepted.kind, ConnectorEventKind::Accepted));
    let text = exchange.next().await.unwrap().unwrap();
    assert!(matches!(text.kind,ConnectorEventKind::Text(text) if text == "a"));
    let completed_item = exchange.next().await.unwrap().unwrap();
    let terminal = exchange.next().await.unwrap().unwrap();
    assert!(matches!(
        terminal.kind,
        ConnectorEventKind::Terminal {
            status: FinalStatus::Completed,
            ..
        }
    ));
    assert!(exchange.next().await.unwrap().is_none());
    assert!(exchange.cleanup().await);
    let sizes = peer.await.unwrap();
    assert_eq!(
        [
            accepted.bytes,
            text.bytes,
            completed_item.bytes,
            terminal.bytes
        ],
        [sizes[3], sizes[0], sizes[1], sizes[2]]
    );
}

#[tokio::test]
async fn codex_does_not_dispatch_if_stopped_before_poll() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let peer = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        peer.closed().await;
    });
    let mut exchange = connector
        .open(work(&profile(&dirs), Request::text("synthetic")))
        .await
        .unwrap();
    exchange.stop().await;
    assert!(exchange.next().await.unwrap().is_none());
    assert!(exchange.cleanup().await);
    peer.await.unwrap();
}

#[tokio::test]
async fn worker_writes_large_prompt_while_reading_notifications() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let profile = ResolvedProfile::resolve(&profile(&dirs)).unwrap();
    let mut worker = (connector.launch)(&profile, Some(&profile.profile.model))
        .await
        .unwrap();
    let mut peer = launches.recv().await.unwrap();
    let payload = "p".repeat(1024 * 1024);
    let provider = tokio::spawn(async move {
        let data = "x".repeat(64 * 1024);
        for i in 0..16 {
            peer.notify("noise", json!({"data":data,"i":i})).await;
        }
        assert_eq!(
            peer.expect("turn/start").await["params"]["text"]
                .as_str()
                .unwrap()
                .len(),
            1024 * 1024
        );
    });
    worker
        .request("turn/start", json!({"text":payload}))
        .unwrap();
    for index in 0..16 {
        let frame = timeout(Duration::from_secs(4), worker.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(frame,Some(Message::Notification{params,..}) if params["i"] == index));
    }
    assert!(
        timeout(Duration::from_secs(4), worker.recv())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    provider.await.unwrap();
}

#[tokio::test]
async fn pool_separates_simultaneous_turns_and_retires_after_twenty() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peers = [
            launches.recv().await.unwrap(),
            launches.recv().await.unwrap(),
        ];
        for peer in &mut peers {
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("fixture-model", "first").await;
        }
        let first = peers[0].expect("turn/start").await;
        let second = peers[1].expect("turn/start").await;
        for (peer, request) in peers.iter_mut().zip([first, second]) {
            peer.accept(&request, "turn").await;
            peer.complete("first", "turn", "completed").await;
            peer.unsubscribe("first").await;
        }

        // Give the newer worker nineteen more turns; the older one remains idle.
        for i in 2..=20 {
            let thread = format!("thread-{i}");
            let peer = &mut peers[1];
            peer.prepare("fixture-model", &thread).await;
            let request = peer.expect("turn/start").await;
            peer.accept(&request, "turn").await;
            peer.complete(&thread, "turn", "completed").await;
            if i < 20 {
                peer.unsubscribe(&thread).await;
            } else {
                peer.closed().await;
            }
        }
        peers[0].closed().await;
    });
    let prof = profile(&dirs);
    let first = client
        .run(prof.clone(), Request::text("one"))
        .await
        .unwrap();
    let second = client
        .run(prof.clone(), Request::text("two"))
        .await
        .unwrap();
    assert_eq!(first.result().await.status, FinalStatus::Completed);
    assert_eq!(second.result().await.status, FinalStatus::Completed);
    for _ in 2..=20 {
        let operation = client
            .run(prof.clone(), Request::text("continue"))
            .await
            .unwrap();
        assert_eq!(operation.result().await.status, FinalStatus::Completed);
    }
    drop(client);
    provider.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn pool_enforces_idle_capacity_and_deadline() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    for same_key in [false, true] {
        let total = if same_key { 3 } else { 5 };
        let mut peers = Vec::with_capacity(total);
        let mut keys = Vec::with_capacity(total);
        for revision in 0..total {
            let mut profile = profile(&dirs);
            profile.revision = if same_key { 0 } else { revision as u64 };
            let key = work(&profile, Request::text("synthetic")).worker_key();
            let profile = ResolvedProfile::resolve(&profile).unwrap();
            let mut worker = (connector.launch)(&profile, Some(&profile.profile.model))
                .await
                .unwrap();
            let mut peer = launches.recv().await.unwrap();
            let reply = async {
                let request = peer.expect("initialize").await;
                peer.notify("remoteControl/status/changed", json!({"status":"disabled"}))
                    .await;
                peer.reply(&request, json!({"userAgent":"alt-ai/0.172.0"}))
                    .await;
            };
            let (result, _) = tokio::join!(worker.initialize(), reply);
            result.unwrap();
            connector
                .pool
                .park(key.clone(), worker, Default::default(), false);
            peer.expect("initialized").await;
            peers.push(peer);
            keys.push(key);
        }
        peers[0].closed().await;
        assert!(
            connector
                .pool
                .checkout(keys.last().unwrap())
                .await
                .is_some()
        );
        peers[total - 1].closed().await;
        if !same_key {
            for peer in &mut peers[1..total - 1] {
                let payload = "x".repeat(2048);
                peer.notify("idle/noise", json!({"data":payload})).await;
            }
        }
        tokio::time::advance(Duration::from_secs(301)).await;
        for peer in &mut peers[1..total - 1] {
            peer.closed().await;
        }
        assert!(connector.pool.checkout(&keys[1]).await.is_none());
    }
}

#[tokio::test]
async fn codex_optional_requests_do_not_start_threads() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        for _ in 0..3 {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            let account = peer.expect("account/read").await;
            peer.reply(&account, json!({"requiresOpenaiAuth":true,"account":null}))
                .await;
            let models = peer.expect("model/list").await;
            peer.reply(&models, json!({"data":[]})).await;
            peer.closed().await;
        }
    });
    let profile = profile(&dirs);
    let mut request = Request::text("synthetic");
    request.messages[0].parts.push(Part::Image {
        media_type: "image/png".into(),
        bytes: crate::media::RED_PNG.to_vec(),
    });
    assert!(matches!(
        client.run(profile.clone(), request).await,
        Err(Error::CapabilityUnavailable(crate::Capability::ImageInput))
    ));
    let request = Request {
        output: crate::OutputMode::JsonSchema(json!({"type":"string"})),
        ..Request::text("synthetic")
    };
    assert!(matches!(
        client.run(profile.clone(), request).await,
        Err(Error::CapabilityUnavailable(
            crate::Capability::StructuredOutput
        ))
    ));
    assert!(matches!(
        client
            .start_session(profile.clone(), Default::default())
            .await,
        Err(Error::CapabilityUnavailable(
            crate::Capability::NativeSession
        ))
    ));
    assert!(matches!(
        client
            .start_session(
                profile,
                crate::SessionOptions {
                    persistent: true,
                    ..Default::default()
                }
            )
            .await,
        Err(Error::SessionUnavailable)
    ));
    provider.await.unwrap();
}

#[test]
fn codex_diagnostics_are_private() {
    crate::testing::run_isolated_test("connector::codex::tests::capture_codex_diagnostics", &[]);
}

#[tokio::test]
#[ignore = "runs with an isolated global tracing subscriber"]
async fn capture_codex_diagnostics() {
    let logs = crate::testing::capture_logs();
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0 (PRIVATE_ACCOUNT)").await;
        peer.prepare("fixture-model", "PRIVATE_FIRST_THREAD").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.notify(
            "item/completed",
            scoped(
                "PRIVATE_FIRST_THREAD",
                "turn",
                json!({
                    "item":{"id":"synthetic","type":"agentMessage","text":"PRIVATE_RESPONSE"}
                }),
            ),
        )
        .await;
        peer.complete("PRIVATE_FIRST_THREAD", "turn", "completed")
            .await;
        peer.unsubscribe("PRIVATE_FIRST_THREAD").await;
        peer.prepare("fixture-model", "PRIVATE_SECOND_THREAD").await;
        let start = peer.expect("turn/start").await;
        peer.send(json!({"id":"private-id","method":"PRIVATE_TOOL",
            "params":{"secret":"PRIVATE_ARGUMENT","result":"PRIVATE_RESULT"}}))
            .await;
        let denied = peer.message().await;
        assert!(denied.get("error").is_some());
        peer.send(json!({"id":start["id"],"error":{"code":-32000,"message":"PRIVATE_ERROR"}}))
            .await;
        peer.closed().await;
    });
    for expected in [FinalStatus::Completed, FinalStatus::Failed] {
        let operation = client
            .run(profile(&dirs), Request::text("PRIVATE_PROMPT"))
            .await
            .unwrap();
        let outcome = operation.result().await;
        assert_eq!(outcome.status, expected);
        assert!(!format!("{outcome:?}").contains("PRIVATE_RESPONSE"));
    }
    provider.await.unwrap();
    let output = logs.lock().unwrap();
    assert!(
        output.contains("reused=false")
            && output.contains("reused=true")
            && output.contains("ToolDenied")
    );
    assert!(!output.contains("PRIVATE_"));
    assert!(!output.contains(dirs.second.to_str().unwrap()));
}

#[tokio::test]
async fn codex_keeps_a_completion_that_precedes_interrupt_acceptance() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let (submitted, submitted_rx) = tokio::sync::oneshot::channel();
    let (allow_finish, allow_finish_rx) = tokio::sync::oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("fixture-model", "thread").await;
        let start = peer.expect("turn/start").await;
        submitted.send(()).unwrap();
        allow_finish_rx.await.unwrap();
        peer.complete("thread", "turn", "completed").await;
        peer.accept(&start, "turn").await;
        peer.closed().await;
    });
    let operation = client
        .run(profile(&dirs), Request::text("synthetic"))
        .await
        .unwrap();
    submitted_rx.await.unwrap();
    let mut cancel = Box::pin(operation.cancel());
    assert!(
        timeout(Duration::from_millis(20), &mut cancel)
            .await
            .is_err()
    );
    allow_finish.send(()).unwrap();
    assert_eq!(cancel.await.status, FinalStatus::Completed);
    peer.await.unwrap();
}

#[tokio::test]
async fn pool_applies_current_record_and_wire_limits() {
    for record_limit in [true, false] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let peer = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            for thread in ["first", "second"] {
                peer.prepare("fixture-model", thread).await;
                let start = peer.expect("turn/start").await;
                peer.accept(&start, "turn").await;
                peer.notify(
                    "synthetic/noise",
                    scoped(thread, "turn", json!({"data":"x".repeat(768)})),
                )
                .await;
                if record_limit && thread == "second" {
                    peer.expect("turn/interrupt").await;
                    peer.closed().await;
                    return;
                }
                peer.complete(thread, "turn", "completed").await;
                peer.unsubscribe(thread).await;
            }
            peer.closed().await;
        });
        let profile = profile(&dirs);
        let mut limits = profile.clone();
        limits.limits.wire_bytes = 2200;
        let first = client
            .run(limits.clone(), Request::text("synthetic"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(first.status, FinalStatus::Completed);
        if record_limit {
            limits.limits.record_bytes = 600;
            // The pipe keeps the oversized record buffered, so interrupt may
            // race its failure. Treat shutdown as the definitive observation.
        }
        let second = client
            .run(limits, Request::text("synthetic"))
            .await
            .unwrap()
            .result()
            .await;
        if record_limit {
            assert_eq!(second.status, FinalStatus::Uncertain);
            assert!(second.diagnostics.contains(&Diagnostic::RecordLimit));
        } else {
            assert_eq!(second.status, FinalStatus::Completed, "{second:?}");
        }
        drop(client);
        peer.await.unwrap();
    }
}

#[test]
fn pool_stops_real_child_on_runtime_drop() {
    use crate::transport::{Inspector, SystemInspector};
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    let resolved = ResolvedProfile::resolve(&profile).unwrap();
    let key = work(&profile, Request::text("synthetic")).worker_key();
    let pool = Pool::default();
    let parked = dirs.second.join("idle-pid");
    let runtime = || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    };
    let mut previous = None;
    for _ in 0..2 {
        let rt = runtime();
        let pid = rt.block_on(async {
            assert!(pool.checkout(&key).await.is_none());
            let script = r#"
                printf '%s\n' "$$" > idle-pid
                IFS= read -r initialize
                printf '%s\n' '{"method":"remoteControl/status/changed","params":{"status":"disabled"}}' '{"id":1,"result":{"userAgent":"alt-ai/0.172.0"}}'
                while IFS= read -r control; do :; done
            "#;
            let args = ["-c".into(),script.into()];
            let mut worker = Worker::new(CliPipe::spawn(launch(&resolved, &[]), &args).unwrap(),None);
            worker.initialize().await.unwrap();
            pool.park(key.clone(),worker,Default::default(),false);
            std::fs::read_to_string(&parked).unwrap().trim().parse::<i32>().unwrap()
        });
        assert_ne!(previous, Some(pid));
        previous = Some(pid);
        drop(rt);
        let started = std::time::Instant::now();
        while SystemInspector.inspect(pid).unwrap().is_some() {
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "idle child remains live"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn policy_requires_both_reads_and_versioned_tool_evidence() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    let stage = |profile: &Profile, version| {
        policy::tools(&ResolvedProfile::resolve(profile).unwrap(), version)
    };
    assert_eq!(stage(&profile, None), StageStatus::Inapplicable);
    let configure = |profile: &mut Profile, filesystem: bool, tools: &[&str]| {
        let ConnectorConfig::Codex(config) = &mut profile.config else {
            unreachable!()
        };
        config.filesystem = filesystem.then(|| crate::CodexFilesystem {
            command: "/bin/sh".into(),
            extra_folders: Vec::new(),
        });
        config.cli.policy.allowed_tools = tools.iter().map(|tool| (*tool).to_owned()).collect();
    };
    for (filesystem, tools) in [
        (false, &["read_text_file"][..]),
        (false, &["read_mcp_resource"][..]),
        (false, &["web_search(pattern)"][..]),
        (true, &[][..]),
        (true, &["read_text_file"][..]),
        (true, &["read_media_file"][..]),
        (
            true,
            &["read_text_file", "read_media_file", "list_directory"][..],
        ),
    ] {
        configure(&mut profile, filesystem, tools);
        assert_eq!(
            stage(&profile, Some(Version(0, 172, 0))),
            StageStatus::Failed
        );
    }
    configure(&mut profile, true, &["read_text_file", "read_media_file"]);
    assert_eq!(stage(&profile, None), StageStatus::Unknown);
    for (version, result) in [
        (Version(0, 171, 9), StageStatus::Failed),
        (Version(0, 172, 0), StageStatus::Passed),
        (Version(0, 173, 0), StageStatus::Passed),
        (Version(1, 0, 0), StageStatus::Failed),
    ] {
        assert_eq!(stage(&profile, Some(version)), result);
    }
}

#[tokio::test]
async fn codex_readiness_checks_reported_versions_and_authentication() {
    for (agent, expected_version, expected_transport) in [
        (
            "alt-ai/0.172.0 (Mac OS 27.2.1; arm64) synthetic-terminal (alt-ai; 0.1.0)",
            Some("0.172.0"),
            StageStatus::Passed,
        ),
        ("alt-ai/0.171.9", None, StageStatus::Failed),
        ("unreadable-client", None, StageStatus::Passed),
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            let request = peer.expect("initialize").await;
            peer.reply(&request, json!({"userAgent":agent})).await;
            if expected_transport == StageStatus::Passed {
                peer.expect("initialized").await;
                let account = peer.expect("account/read").await;
                peer.reply(&account, json!({"requiresOpenaiAuth":true,"account":null}))
                    .await;
                let models = peer.expect("model/list").await;
                peer.reply(&models, json!({"data":[],"nextCursor":null}))
                    .await;
            }
            peer.closed().await;
        });
        let report = client.check(&profile(&dirs)).await;
        assert_eq!(report.transport, expected_transport);
        assert_eq!(report.provider_version.as_deref(), expected_version);
        assert_eq!(
            report.authentication,
            if expected_transport == StageStatus::Passed {
                StageStatus::Failed
            } else {
                StageStatus::Unknown
            }
        );
        assert_eq!(report.model, StageStatus::Unknown);
        assert_eq!(report.inference, StageStatus::Unknown);
        provider.await.unwrap();
    }
}

#[test]
fn codex_reports_exact_allowed_tool_names_and_known_results() {
    let allowed = ["read_text_file".to_owned(), "web_search".to_owned()]
        .into_iter()
        .collect();
    for (kind, status, name, succeeded) in [
        ("mcpToolCall", "completed", "read_text_file", Some(true)),
        ("mcpToolCall", "failed", "read_text_file", Some(false)),
        ("webSearch", "unknown", "web_search", None),
    ] {
        let item = json!({"type":kind,"status":status,"server":policy::FILESYSTEM_SERVER,
            "tool":name,"arguments":{"text":"PRIVATE_ARG"},"result":{"text":"PRIVATE_RESULT"}});
        for completed in [false, true] {
            let record = turn::tool_record(&item, completed, &allowed, true).unwrap();
            let ConnectorEventKind::Tool {
                name: actual,
                status,
            } = record
            else {
                panic!("result must be a tool event")
            };
            assert_eq!(actual, name);
            assert_eq!(
                status,
                if completed {
                    crate::ToolStatus::Finished { succeeded }
                } else {
                    crate::ToolStatus::Started
                }
            );
        }
    }
}

#[tokio::test]
async fn codex_stops_on_inflight_policy_violations() {
    for (method, params) in [
        (
            "remoteControl/status/changed",
            json!({"status":"connecting"}),
        ),
        (
            "mcpServer/startupStatus/updated",
            json!({"name":"unlisted","status":"starting"}),
        ),
        ("hook/started", json!({"threadId":"thread","turnId":"turn"})),
        (
            "item/started",
            scoped(
                "thread",
                "turn",
                json!({"item":{"type":"commandExecution"}}),
            ),
        ),
        (
            "item/completed",
            scoped(
                "thread",
                "turn",
                json!({"item":{"type":"mcpToolCall",
            "status":"failed","server":"unlisted","tool":"unlisted"}}),
            ),
        ),
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("fixture-model", "thread").await;
            let start = peer.expect("turn/start").await;
            peer.accept(&start, "turn").await;
            peer.notify(method, params).await;
            let interrupt = peer.expect("turn/interrupt").await;
            peer.reply(&interrupt, json!({})).await;
            // Acknowledgement without the matching terminal is inconclusive.
        });
        let outcome = client
            .run(profile(&dirs), Request::text("synthetic"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert!(outcome.diagnostics.contains(&Diagnostic::ToolViolation));
        provider.await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn codex_readiness_times_out_with_partial_results_and_closes_worker() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.expect("account/read").await;
        peer.closed().await;
    });
    let mut profile = profile(&dirs);
    profile.limits.startup = Duration::from_secs(1);
    let report = client.check(&profile).await;
    assert_eq!(report.transport, StageStatus::Passed);
    assert_eq!(report.authentication, StageStatus::Unknown);
    assert_eq!(report.model, StageStatus::Unknown);
    assert_eq!(report.inference, StageStatus::Unknown);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_dropped_readiness_closes_pending_worker() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let profile = profile(&dirs);
    let (sent, received) = tokio::sync::oneshot::channel();
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.expect("initialize").await;
        sent.send(()).unwrap();
        peer.closed().await;
    });
    let mut check = Box::pin(client.check(&profile));
    tokio::select! {
        _ = &mut check => panic!("check finished without initialize response"),
        result = received => result.unwrap(),
    }
    drop(check);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_compaction_requires_a_completed_item_on_the_matching_turn() {
    for (started, marker, id, valid) in [
        (true, None, "marker", false),
        (true, Some("other-turn"), "marker", false),
        (true, Some("compaction-turn"), "", false),
        (true, Some("compaction-turn"), "marker", true),
        (false, None, "marker", false),
    ] {
        let dirs = FixtureDirs::new();
        let (connector, mut launches) = fixture();
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            let thread = "retained";
            let turn = "compaction-turn";
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare_conversation("gpt-5.6-luna", thread, Conversation::Resume(thread))
                .await;
            let start = peer.expect("thread/compact/start").await;
            assert_eq!(start["params"], json!({"threadId":thread}));
            if started {
                peer.notify(
                    "turn/started",
                    json!({"threadId":thread,"turn":{"id":turn,"status":"inProgress"}}),
                )
                .await;
            }
            peer.reply(&start, json!({})).await;
            if let Some(marker_turn) = marker {
                peer.notify(
                    "item/completed",
                    scoped(
                        thread,
                        marker_turn,
                        json!({"item":{"id":id,"type":"contextCompaction"}}),
                    ),
                )
                .await;
            }
            if started && !id.is_empty() {
                peer.complete(thread, turn, "completed").await;
            } else if !started {
                for (method, params) in [
                    (
                        "item/completed",
                        json!({"item":{"id":"marker","type":"contextCompaction"}}),
                    ),
                    ("turn/completed", json!({"turn":{"status":"completed"}})),
                ] {
                    peer.notify(
                        method,
                        json!({"threadId":thread,"item":params["item"],"turn":params["turn"]}),
                    )
                    .await;
                }
                peer.outgoing.shutdown().await.unwrap();
            }
            peer.closed().await;
        });
        let mut profile = profile(&dirs);
        profile.model = "gpt-5.6-luna".into();
        let ConnectorConfig::Codex(config) = &mut profile.config else {
            unreachable!()
        };
        config.cli.policy.allow_persistence = true;
        let mut work = work(&profile, Request::default());
        work.native_session = Some(SessionIdentity::Loaded("retained".into()));
        work.compact = true;
        work.shape = TurnShape::new(&work.request, Mode::Retained, true);
        let mut exchange = connector.open(work).await.unwrap();
        loop {
            match exchange.next().await {
                Ok(Some(ConnectorEvent {
                    kind: ConnectorEventKind::Terminal { status, .. },
                    ..
                })) => {
                    assert!(valid);
                    assert_eq!(status, FinalStatus::Completed);
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    assert!(valid);
                    break;
                }
                Err(error) => {
                    assert!(!valid);
                    assert_eq!(
                        error,
                        if started {
                            Diagnostic::InvalidTerminal
                        } else {
                            Diagnostic::TransportFailed
                        }
                    );
                    break;
                }
            }
        }
        assert!(exchange.cleanup().await);
        provider.await.unwrap();
    }
}

#[tokio::test]
async fn codex_preserves_inline_image_order_and_enforces_the_encoded_limit() {
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    let mut request = Request::text("before");
    request.messages[0].parts.extend([
        Part::Image {
            media_type: "image/png".into(),
            bytes: crate::media::RED_PNG.to_vec(),
        },
        Part::Text("after".into()),
    ]);
    let mut webp = request.clone();
    webp.messages[0].parts[1] = Part::webp(crate::media::PLACEHOLDER_WEBP).unwrap();
    let webp = work(&profile, webp);
    let work = work(&profile, request);
    let thread = Thread {
        id: "fixture".into(),
        model: profile.model,
    };
    let params = turn_params(&work, &thread).unwrap();
    assert_eq!(
        params["input"],
        json!([
            {"type":"text","text":"before"},
            {"type":"image","url":format!("data:image/png;base64,{}", crate::media::base64(crate::media::RED_PNG))},
            {"type":"text","text":"after"},
        ])
    );
    assert_eq!(
        turn_params(&webp, &thread).unwrap()["input"][1],
        json!({"type":"image","url":format!("data:image/webp;base64,{}", crate::media::base64(crate::media::PLACEHOLDER_WEBP))})
    );
    let (connector, _launches) = fixture();
    let worker = (connector.launch)(&work.profile, Some(&work.model))
        .await
        .unwrap();
    let frame_bytes = json!({"id":1,"method":"turn/start","params":params})
        .to_string()
        .len()
        + 1;
    assert!(
        worker
            .check_prompt_size("turn/start", &params, frame_bytes)
            .is_ok()
    );
    assert_eq!(
        worker.check_prompt_size("turn/start", &params, frame_bytes - 1),
        Err(Diagnostic::RequestLimit)
    );
}

#[tokio::test]
async fn codex_only_binds_a_retained_id_if_first_send_may_have_changed_history() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    profile.model = "gpt-5.6-luna".into();
    let ConnectorConfig::Codex(config) = &mut profile.config else {
        unreachable!()
    };
    config.cli.policy.allow_persistence = true;
    let (connector, mut launches) = fixture();
    let provider = tokio::spawn(async move {
        for thread in ["unpolled", "rejected", "ambiguous"] {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare_conversation("gpt-5.6-luna", thread, Conversation::Retained)
                .await;
            if thread != "unpolled" {
                let start = peer.expect("turn/start").await;
                assert_eq!(start["params"]["threadId"], thread);
                if thread == "rejected" {
                    peer.send(json!({"id":start["id"],"error":{"code":-32602}}))
                        .await;
                } else {
                    peer.outgoing.shutdown().await.unwrap();
                }
            }
            peer.closed().await;
        }
    });
    let identity = SessionIdentity::Deferred {
        key: 1,
        provider_id: Arc::default(),
    };
    for (index, expected) in [None, None, Some("ambiguous")].into_iter().enumerate() {
        let mut work = work(&profile, Request::text("synthetic input"));
        work.native_session = Some(identity.clone());
        work.shape = TurnShape::new(&work.request, Mode::Retained, false);
        let mut exchange = connector.open(work).await.unwrap();
        match index {
            0 => {
                exchange.stop().await;
                assert!(exchange.next().await.unwrap().is_none());
            }
            1 => assert!(matches!(
                exchange.next().await.unwrap().unwrap().kind,
                ConnectorEventKind::Terminal {
                    status: FinalStatus::Failed,
                    ..
                }
            )),
            _ => assert!(matches!(
                exchange.next().await,
                Err(Diagnostic::TransportFailed)
            )),
        }
        assert!(exchange.cleanup().await);
        drop(exchange);
        assert_eq!(identity.provider_id(), expected);
    }
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_optional_mode_remembers_a_scoped_model_reroute() {
    for completed in [true, false] {
        let dirs = FixtureDirs::new();
        let mut profile = profile(&dirs);
        profile.model = "gpt-5.6-luna".into();
        let (connector, mut launches) = fixture();
        let client = Client::test_connector(connector);
        let provider = tokio::spawn(async move {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            let account = peer.expect("account/read").await;
            peer.reply(&account, json!({"requiresOpenaiAuth":false}))
                .await;
            let models = peer.expect("model/list").await;
            peer.reply(&models, json!({"data":[{"model":"gpt-5.6-luna"}]}))
                .await;
            peer.closed().await;
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            peer.prepare("gpt-5.6-luna", "thread").await;
            let start = peer.expect("turn/start").await;
            assert_eq!(start["params"]["outputSchema"], json!({"type":"boolean"}));
            peer.accept(&start, "turn").await;
            for model in ["intermediate", "fallback"] {
                peer.notify(
                    "model/rerouted",
                    scoped("thread", "turn", json!({"toModel":model})),
                )
                .await;
            }
            if completed {
                peer.complete("thread", "turn", "completed").await;
                peer.closed().await;
            }
        });
        let request = Request {
            output: OutputMode::JsonSchema(json!({"type":"boolean"})),
            ..Request::text("synthetic input")
        };
        let outcome = client.run(profile, request).await.unwrap().result().await;
        assert_eq!(outcome.requested_model, "gpt-5.6-luna");
        assert_eq!(outcome.effective_model.as_deref(), Some("fallback"));
        assert_eq!(
            outcome.provider_status,
            completed.then_some(FinalStatus::Completed)
        );
        if completed {
            assert_eq!(outcome.status, FinalStatus::Failed);
            assert_eq!(outcome.diagnostics, [Diagnostic::ModelUnavailable]);
        } else {
            assert_eq!(outcome.status, FinalStatus::Uncertain);
            assert!(outcome.diagnostics.contains(&Diagnostic::ModelUnavailable));
        }
        provider.await.unwrap();
    }
}

#[tokio::test]
async fn codex_png_uses_selected_model_and_never_borrows_schema_evidence() {
    const QUALIFIED: &str = "gpt-5.6-luna";
    const UNQUALIFIED: &str = "unqualified";
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        for model in [UNQUALIFIED, QUALIFIED, QUALIFIED] {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            let account = peer.expect("account/read").await;
            peer.reply(&account, json!({"requiresOpenaiAuth":false}))
                .await;
            let models = peer.expect("model/list").await;
            peer.reply(&models, json!({"data":[{"model":model}]})).await;
            peer.closed().await;
        }
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare(QUALIFIED, "thread").await;
        let start = peer.expect("turn/start").await;
        assert_eq!(start["params"]["effort"], "low");
        let input = start["params"]["input"].as_array().unwrap();
        assert_eq!(input[0]["type"], "image");
        assert_eq!(input[1]["text"], "synthetic");
        assert_eq!(input[2]["type"], "image");
        peer.accept(&start, "turn").await;
        peer.complete("thread", "turn", "completed").await;
        peer.unsubscribe("thread").await;
        peer.closed().await;
    });
    let mut profile = profile(&dirs);
    profile.model = QUALIFIED.into();
    let mut request = Request::text("synthetic");
    let image = Part::png(crate::media::RED_PNG).unwrap();
    request.messages[0].parts.insert(0, image.clone());
    request.messages[0].parts.push(image);
    request.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::Low),
    });
    request.model = Some(UNQUALIFIED.into());
    assert_eq!(
        client.run(profile.clone(), request.clone()).await.err(),
        Some(Error::CapabilityUnavailable(crate::Capability::ImageInput))
    );
    profile.model = UNQUALIFIED.into();
    request.model = Some(QUALIFIED.into());
    let mut combined = request.clone();
    combined.output = OutputMode::JsonSchema(json!({"type":"object"}));
    let error = client.run(profile.clone(), combined).await.err().unwrap();
    let Error::CapabilityCombinationUnavailable(combination) = error else {
        panic!("{error:?}");
    };
    assert_eq!(
        combination.iter().collect::<Vec<_>>(),
        [
            crate::Capability::ImageInput,
            crate::Capability::StructuredOutput
        ]
    );
    let result = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(result.status, FinalStatus::Completed, "{result:?}");
    assert_eq!(result.requested_model, QUALIFIED);
    assert_eq!(result.effective_model.as_deref(), Some(QUALIFIED));
    drop(client);
    provider.await.unwrap();
}

#[tokio::test]
async fn opt_in_allows_codex_image_schema_on_another_model_and_effort() {
    const MODEL: &str = "another-vision-model";
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    profile.model = MODEL.into();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector).allow_unqualified_one_shot();
    let provider = tokio::spawn(async move {
        for _ in 0..2 {
            inspected(
                &mut launches,
                "alt-ai/0.178.0",
                json!({"model": MODEL, "inputModalities": ["text", "image"]}),
            )
            .await;
        }
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.178.0").await;
        peer.prepare(MODEL, "thread").await;
        let start = peer.expect("turn/start").await;
        assert_eq!(start["params"]["effort"], "high");
        assert_eq!(start["params"]["outputSchema"], json!({"const":42}));
        assert_eq!(start["params"]["input"][1]["type"], "image");
        peer.accept(&start, "turn").await;
        peer.notify("item/completed", scoped("thread", "turn", json!({"item":{"id":"answer", "type":"agentMessage", "phase":"final_answer", "text":"42"}}))).await;
        peer.complete("thread", "turn", "completed").await;
        peer.unsubscribe("thread").await;
        peer.closed().await;
    });
    let mut request = Request::text("synthetic");
    request.messages[0]
        .parts
        .push(Part::png(crate::media::RED_PNG).unwrap());
    request.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::High),
    });
    request.output = OutputMode::JsonSchema(json!({"const":42}));
    let mut request_shape = shape(vec![
        crate::PartShape::Text,
        crate::PartShape::Image {
            media_type: "image/png".into(),
        },
    ]);
    request_shape.json_schema = true;
    request_shape.options = request.options.clone();
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(
        report.support(&request_shape),
        Ok(crate::Support::AllowedUnqualified)
    );
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.structured, Some(json!(42)));
    drop(client);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_schema_validates_the_completed_item_independently_of_streamed_text() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    profile.model = "gpt-5.6-luna".into();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        for model in ["unqualified-default", "gpt-5.6-luna"] {
            let mut peer = launches.recv().await.unwrap();
            peer.initialize("alt-ai/0.172.0").await;
            let account = peer.expect("account/read").await;
            peer.reply(&account, json!({"requiresOpenaiAuth":false}))
                .await;
            let models = peer.expect("model/list").await;
            peer.reply(&models, json!({"data":[{"model":model}]})).await;
            peer.closed().await;
        }

        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        peer.prepare("gpt-5.6-luna", "thread").await;
        let start = peer.expect("turn/start").await;
        peer.accept(&start, "turn").await;
        peer.notify(
            "item/agentMessage/delta",
            scoped(
                "thread",
                "turn",
                json!({"itemId":"answer","phase":"final_answer","delta":"0"}),
            ),
        )
        .await;
        peer.notify(
            "item/completed",
            scoped(
                "thread",
                "turn",
                json!({"item":{
                    "id":"answer","type":"agentMessage","phase":"final_answer","text":"42"
                }}),
            ),
        )
        .await;
        peer.complete("thread", "turn", "completed").await;
        peer.unsubscribe("thread").await;
        peer.closed().await;
    });
    let request = Request {
        model: Some("gpt-5.6-luna".into()),
        output: OutputMode::JsonSchema(json!({"const":42})),
        ..Request::text("synthetic input")
    };
    let mut wrong = request.clone();
    wrong.model = Some("unqualified-default".into());
    assert_eq!(
        client.run(profile.clone(), wrong).await.err(),
        Some(Error::CapabilityUnavailable(
            crate::Capability::StructuredOutput
        ))
    );
    profile.model = "unqualified-default".into();
    let operation = client.run(profile, request).await.unwrap();
    let mut events = operation.events().unwrap();
    let mut provisional = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            provisional.push_str(&delta);
        }
    }
    let outcome = operation.result().await;
    assert_eq!(provisional, "0");
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.structured, Some(json!(42)));
    drop(client);
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_lists_models_without_the_catalog_or_a_turn() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        assert!(!peer.catalog);
        peer.initialize("alt-ai/0.172.0").await;
        let models = peer.expect("model/list").await;
        peer.reply(
            &models,
            json!({"data":[{"model":"first","displayName":"First",
                "supportedReasoningEfforts":[{"reasoningEffort":"none"},{"reasoningEffort":"low"},
                    {"reasoningEffort":"xhigh"},{"reasoningEffort":"max"},{"reasoningEffort":"ultra"}],
                    "defaultReasoningEffort":"none"},
                {"displayName":"malformed"},{"model":"  "},{"model":"bad\u{0000}id"}],"nextCursor":"next"}),
        )
        .await;
        let models = peer.expect("model/list").await;
        assert_eq!(models["params"]["cursor"], "next");
        peer.reply(
            &models,
            json!({"data":[{"model":"second","supportedReasoningEfforts":[{"reasoningEffort":"medium"}],
                "defaultReasoningEffort":"medium"}],"nextCursor":null}),
        )
        .await;
        peer.closed().await;
    });
    let models = client.list_models(&profile(&dirs)).await.unwrap();
    provider.await.unwrap();
    assert_eq!(
        models,
        [
            ModelInfo {
                model: "first".into(),
                display_name: Some("First".into()),
                reasoning: ModelReasoning::Codex {
                    supported: vec![
                        ReasoningEffort::Off,
                        ReasoningEffort::Low,
                        ReasoningEffort::ExtraHigh,
                        ReasoningEffort::Max
                    ],
                    default: Some(ReasoningEffort::Off),
                    display_only: vec!["ultra".into()],
                },
            },
            ModelInfo {
                model: "second".into(),
                display_name: None,
                reasoning: ModelReasoning::Codex {
                    supported: vec![ReasoningEffort::Medium],
                    default: Some(ReasoningEffort::Medium),
                    display_only: Vec::new(),
                },
            },
        ]
    );
}

#[tokio::test]
async fn codex_model_list_fails_on_a_failed_page() {
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let provider = tokio::spawn(async move {
        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        let models = peer.expect("model/list").await;
        peer.send(json!({"id":models["id"],"error":{"code":-32603,"message":"failed"}}))
            .await;
        peer.closed().await;

        let mut peer = launches.recv().await.unwrap();
        peer.initialize("alt-ai/0.172.0").await;
        let account = peer.expect("account/read").await;
        peer.reply(&account, json!({"requiresOpenaiAuth":false}))
            .await;
        let models = peer.expect("model/list").await;
        peer.reply(
            &models,
            json!({"data":[{"model":"gpt-5.6-luna"}],"nextCursor":1}),
        )
        .await;
        peer.closed().await;
    });
    let mut profile = profile(&dirs);
    profile.model = "gpt-5.6-luna".into();
    assert_eq!(
        client.list_models(&profile).await,
        Err(Error::ModelListUnavailable)
    );
    let report = client.check(&profile).await;
    assert_eq!(report.model, StageStatus::Unknown);
    assert!(
        report
            .capabilities
            .iter()
            .all(|(_, status)| *status == crate::CapabilityStatus::Unknown)
    );
    provider.await.unwrap();
}

fn shape(parts: Vec<crate::PartShape>) -> crate::RequestShape {
    crate::RequestShape::new(
        crate::OperationShape::OneShot,
        vec![crate::MessageShape::new(crate::Role::User, parts)],
    )
}

/// Answers one readiness check or inspection with the given model entry.
async fn inspected(launches: &mut mpsc::UnboundedReceiver<Peer>, agent: &str, entry: Value) {
    let mut peer = launches.recv().await.unwrap();
    peer.initialize(agent).await;
    let account = peer.expect("account/read").await;
    peer.reply(&account, json!({"requiresOpenaiAuth":false}))
        .await;
    let models = peer.expect("model/list").await;
    peer.reply(&models, json!({"data":[entry]})).await;
    peer.closed().await;
}

#[tokio::test]
async fn codex_0_178_qualifies_one_shot_and_retained_scope() {
    use crate::{Capability, CapabilityStatus, PartShape, Support};

    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let mut profile = profile(&dirs);
    profile.model = "gpt-5.6-luna".into();
    let ConnectorConfig::Codex(config) = &mut profile.config else {
        unreachable!();
    };
    config.cli.policy.allow_persistence = true;
    let (report, ()) = tokio::join!(
        client.capabilities(&profile, None),
        inspected(
            &mut launches,
            "alt-ai/0.178.0",
            json!({"model":"gpt-5.6-luna","inputModalities":["text","image"]}),
        ),
    );
    let report = report.unwrap();
    for (capability, verified) in [
        (Capability::StructuredOutput, true),
        (Capability::ImageInput, true),
        (Capability::NativeSession, true),
        (Capability::Compaction, true),
    ] {
        assert_eq!(
            report
                .check
                .capabilities
                .contains(&(capability, CapabilityStatus::Verified)),
            verified,
            "{capability:?}"
        );
    }
    let mut combined = shape(vec![
        PartShape::Text,
        PartShape::Image {
            media_type: "image/png".into(),
        },
    ]);
    combined.json_schema = true;
    combined.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::Low),
    });
    assert_eq!(report.support(&combined), Ok(Support::Verified));
}

#[tokio::test]
async fn codex_inspection_agrees_with_submission() {
    use crate::{
        Capability, DeclarationSource, MessageShape, OperationShape, PartShape, RequestShape, Role,
        Support, UnknownReason, UnsupportedReason,
    };
    const MODEL: &str = "gpt-5.6-luna";
    let png = || PartShape::Image {
        media_type: "image/png".into(),
    };
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let mut retained = profile(&dirs);
    retained.model = MODEL.into();
    let ConnectorConfig::Codex(config) = &mut retained.config else {
        unreachable!()
    };
    config.cli.policy.allow_persistence = true;
    let entry = json!({"model":MODEL,"inputModalities":["text","image"],
        "supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"ultra"}]});
    let provider = tokio::spawn(async move {
        inspected(&mut launches, "alt-ai/0.172.0", entry).await;
        // The combined submission stops after its own check.
        inspected(&mut launches, "alt-ai/0.172.0", json!({"model":MODEL})).await;
        // An absent field declares nothing.
        inspected(&mut launches, "alt-ai/0.172.0", json!({"model":MODEL})).await;
        // A tool proven on 0.x doesn't cover the next major version.
        inspected(&mut launches, "alt-ai/1.0.0", json!({"model":MODEL})).await;
        let mut peer = launches.recv().await.unwrap();
        // The rejected version ends startup before any policy or turn request.
        let init = peer.expect("initialize").await;
        peer.reply(&init, json!({"userAgent":"alt-ai/1.0.0"})).await;
        let mut rest = String::new();
        while peer.incoming.read_line(&mut rest).await.unwrap() != 0 {}
        assert!(
            !rest.contains("thread/") && !rest.contains("turn/"),
            "{rest}"
        );
    });
    let report = client.capabilities(&retained, None).await.unwrap();
    let declared = report.image_input.unwrap();
    assert!(declared.supported);
    assert_eq!(declared.source, DeclarationSource::Model);
    assert_eq!(
        report.reasoning,
        ModelReasoning::Codex {
            supported: vec![ReasoningEffort::Low],
            default: None,
            display_only: vec!["ultra".into()],
        }
    );
    assert_eq!(
        report.support(&shape(vec![PartShape::Text, png()])),
        Ok(Support::Verified)
    );
    for shape in [
        RequestShape::new(
            OperationShape::SessionTurn { persistent: true },
            vec![MessageShape::new(Role::User, vec![PartShape::Text])],
        ),
        RequestShape::new(OperationShape::Compaction { persistent: true }, vec![]),
    ] {
        assert_eq!(report.support(&shape), Ok(Support::Verified));
    }
    assert!(
        report
            .check
            .capabilities
            .contains(&(Capability::Compaction, crate::CapabilityStatus::Verified))
    );
    let mut combined = shape(vec![PartShape::Text, png()]);
    combined.json_schema = true;
    let Ok(Support::Unknown(UnknownReason::Unqualified(expected))) = report.support(&combined)
    else {
        panic!("{:?}", report.support(&combined));
    };
    combined.options = ProviderOptions::Codex(CodexOptions {
        reasoning_effort: Some(ReasoningEffort::Low),
    });
    assert_eq!(report.support(&combined), Ok(Support::Verified));
    combined.messages[0].parts.reverse();
    assert_eq!(
        report.support(&combined),
        Ok(Support::Unknown(UnknownReason::Unqualified(expected)))
    );
    let mut request = Request::text("synthetic");
    request.messages[0]
        .parts
        .push(Part::png(crate::media::RED_PNG).unwrap());
    request.output = OutputMode::JsonSchema(json!({"type":"object"}));
    assert_eq!(
        client.run(retained.clone(), request).await.err(),
        Some(Error::CapabilityCombinationUnavailable(expected))
    );
    let report = client.capabilities(&retained, None).await.unwrap();
    assert_eq!(report.image_input, None);

    let mut searching = retained;
    let ConnectorConfig::Codex(config) = &mut searching.config else {
        unreachable!()
    };
    config.cli.policy.allowed_tools = ["web_search".to_owned()].into();
    let report = client.capabilities(&searching, None).await.unwrap();
    assert_eq!(
        report.support(&shape(vec![PartShape::Text])),
        Ok(Support::Unsupported(UnsupportedReason::ProviderVersion))
    );
    let outcome = client
        .run(searching, Request::text("synthetic"))
        .await
        .unwrap()
        .result()
        .await;
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolUnavailable));
    provider.await.unwrap();
}

#[tokio::test]
async fn codex_missing_catalog_entry_is_a_model_failure() {
    use crate::{PartShape, Support, UnsupportedReason};
    let dirs = FixtureDirs::new();
    let client = Client::test_connector(Codex {
        launch: Arc::new(|_: &ResolvedProfile, _: Option<&str>| {
            Box::pin(async { Err(Diagnostic::ModelUnavailable) })
        }),
        pool: Arc::default(),
        retained: None,
    });
    let profile = profile(&dirs);
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(report.check.model, StageStatus::Failed);
    assert_eq!(report.check.transport, StageStatus::Unknown);
    assert_eq!(
        report.support(&shape(vec![PartShape::Text])),
        Ok(Support::Unsupported(UnsupportedReason::ModelUnavailable))
    );
    let outcome = client
        .run(profile, Request::text("synthetic"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.provider_status, None);
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolUnavailable));
}

#[tokio::test]
async fn codex_search_receives_only_the_public_topic() {
    const TOPIC: &str = "When did the synthetic festival begin?";
    let dirs = FixtureDirs::new();
    let (connector, mut launches) = fixture();
    let client = Client::test_connector(connector);
    let mut searching = profile(&dirs);
    let ConnectorConfig::Codex(config) = &mut searching.config else {
        unreachable!()
    };
    config.cli.policy.allowed_tools = ["web_search".to_owned()].into();
    let mut private = profile(&dirs);
    private.id = "private".into();
    let provider = tokio::spawn(async move {
        // The comparison gets its own worker. A later search must not join it.
        let mut workers: Vec<Peer> = Vec::new();
        for (index, worker) in [0, 1, 0].into_iter().enumerate() {
            if worker == workers.len() {
                let mut peer = launches.recv().await.unwrap();
                peer.initialize("alt-ai/0.172.0").await;
                workers.push(peer);
            }
            let peer = &mut workers[worker];
            let thread = format!("thread-{index}");
            peer.prepare("fixture-model", &thread).await;
            let start = peer.expect("turn/start").await;
            let input = start["params"]["input"].to_string();
            assert_eq!(input.contains("PRIVATE-MARKER"), worker == 1);
            if worker == 0 {
                assert_eq!(
                    start["params"],
                    json!({"threadId":thread,"input":[{"type":"text","text":TOPIC}]})
                );
            }
            peer.accept(&start, "turn").await;
            peer.complete(&thread, "turn", "completed").await;
            peer.unsubscribe(&thread).await;
        }
    });
    for (profile, prompt) in [
        (&searching, TOPIC),
        (&private, "Compare PRIVATE-MARKER with the finding."),
        (&searching, TOPIC),
    ] {
        let outcome = client
            .run(profile.clone(), Request::text(prompt))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    }
    provider.await.unwrap();
}
