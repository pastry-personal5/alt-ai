use super::*;
use crate::{
    Client, Event, FinalStatus, Message, Part, Request, Role,
    testing::FixtureDirs,
    testing::{cli_profile as profile, executable},
};
use std::fs;

const STARTUP: &str = include_str!("../../../tests/fixtures/cli/qwen/startup.ndjson");
const SESSION: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"session","modes":{"currentModeId":"default"},"models":{"currentModelId":"fixture-model"}}}"#;

#[tokio::test]
async fn ready_transport_does_not_open_a_session_or_send_a_prompt() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let script = format!(
        r#"
        if [ "$1" = --version ]; then
            touch version-probed
            exit 1
        fi
        printf '%s\n' "$@" > arguments
        printf '%s\n' "$PWD" "$HOME" "$QWEN_HOME" "$QWEN_TELEMETRY_ENABLED" > environment
        IFS= read -r request
        printf '%s\n' "$request" > requests
        printf '%s\n' '{init}'
        cat >> requests
    "#
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let client = Client::new();
    let report = client.check(&profile).await;
    assert_eq!(report.transport, StageStatus::Passed);
    assert_eq!(report.authentication, StageStatus::Unknown);
    assert_eq!(report.model, StageStatus::Unknown);
    assert_eq!(report.inference, StageStatus::Unknown);
    assert_eq!(report.tools, StageStatus::Unknown);
    assert_eq!(report.provider_version.as_deref(), Some("0.26.4"));
    assert!(!dirs.second.join("version-probed").exists());
    let args = fs::read_to_string(dirs.second.join("arguments")).unwrap();
    let prefix = [
        "--acp",
        "--safe-mode",
        "--approval-mode",
        "default",
        "--chat-recording=false",
        "--model=fixture-model",
    ];
    assert_eq!(args.lines().collect::<Vec<_>>(), prefix);
    let env = fs::read_to_string(dirs.second.join("environment")).unwrap();
    let home = dirs.first.canonicalize().unwrap();
    let workspace = dirs.second.canonicalize().unwrap();
    assert_eq!(
        env,
        format!(
            "{}\n{}\n{}\n0\n",
            workspace.display(),
            home.display(),
            home.join(".qwen").display()
        )
    );
    let requests = fs::read_to_string(dirs.second.join("requests")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&requests).unwrap(),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":1,"clientCapabilities":{}}})
    );
}

#[test]
fn a_flag_shaped_model_stays_in_the_model_argument() {
    let args = arguments("--yolo", false);
    assert!(args.contains(&OsString::from("--model=--yolo")));
    assert!(!args.contains(&OsString::from("--yolo")));
}

#[tokio::test]
async fn acp_confirms_explicit_reasoning_before_sending_the_prompt() {
    for confirmed in [true, false] {
        let dirs = FixtureDirs::new();
        let init = STARTUP.lines().next().unwrap();
        let reply = json!({"jsonrpc":"2.0","id":4,"result":{"configOptions":[
            {"id":"reasoning_effort","currentValue":if confirmed { "none" } else { "low" }}
        ]}});
        let script = format!(
            r#"
            IFS= read -r request
            printf '%s\n' '{init}'
            IFS= read -r request
            printf '%s\n' '{SESSION}'
            IFS= read -r request
            printf '%s\n' "$request" > reasoning
            printf '%s\n' '{reply}'
            if IFS= read -r request; then
                printf '%s\n' "$request" > prompt
                printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'
            fi
        "#
        );
        let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        let request = Request {
            options: ProviderOptions::Qwen(crate::QwenOptions {
                reasoning_effort: Some(QwenReasoningEffort::Off),
            }),
            ..Request::text("fixture")
        };
        let outcome = Client::new()
            .run(profile, request)
            .await
            .unwrap()
            .result()
            .await;
        let config: Value =
            serde_json::from_slice(&fs::read(dirs.second.join("reasoning")).unwrap()).unwrap();
        assert_eq!(config["method"], "session/set_config_option");
        assert_eq!(
            config["params"],
            json!({
                "sessionId":"session","configId":"reasoning_effort","value":"none"
            })
        );
        assert_eq!(
            outcome.status == FinalStatus::Completed,
            confirmed,
            "{outcome:?}"
        );
        assert_eq!(dirs.second.join("prompt").exists(), confirmed);
    }
}

#[tokio::test]
async fn acp_bounds_the_encoded_prompt_before_dispatch() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let script = format!(
        r#"
        IFS= read -r request
        printf '%s\n' '{init}'
        IFS= read -r request
        printf '%s\n' '{SESSION}'
        if IFS= read -r request; then
            printf '%s\n' "$request" > prompt
            printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'
        fi
    "#
    );
    let mut profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let client = Client::new();
    let text = "quote \" and newline\n in a synthetic prompt";
    let exact = prompt_frame("session", text).len();
    profile.limits.request_bytes = exact - 1;
    let outcome = client
        .run(profile.clone(), Request::text(text))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [Diagnostic::RequestLimit]);
    assert!(!dirs.second.join("prompt").exists());
    profile.limits.request_bytes = exact;
    let outcome = client
        .run(profile, Request::text(text))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(
        fs::read(dirs.second.join("prompt")).unwrap(),
        prompt_frame("session", text)
    );
}

#[tokio::test]
async fn rejects_nonempty_tool_allowlist_before_starting_qwen() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(
        &dirs,
        ConnectorConfig::Qwen,
        &executable(&dirs, "touch started"),
    );
    let ConnectorConfig::Qwen(cli) = &mut profile.config else {
        unreachable!();
    };
    cli.policy.allowed_tools.insert("read_file".into());

    let client = Client::test_connector(Qwen);
    assert_eq!(
        client.check(&profile).await.configuration,
        StageStatus::Failed
    );
    assert!(matches!(
        client.run(profile, Request::text("PRIVATE_PROMPT")).await,
        Err(Error::InvalidProfile)
    ));
    assert!(!dirs.second.join("started").exists());
}

#[tokio::test]
async fn rejects_leading_slash_commands_before_starting_qwen() {
    let dirs = FixtureDirs::new();
    let profile = profile(
        &dirs,
        ConnectorConfig::Qwen,
        &executable(&dirs, "touch started"),
    );
    let client = Client::new();
    for text in ["/compact", " \u{feff}\n/compact"] {
        assert!(matches!(
            client.run(profile.clone(), Request::text(text)).await,
            Err(Error::InvalidRequest)
        ));
    }
    assert!(!dirs.second.join("started").exists());
}

#[tokio::test]
async fn rejects_invalid_initialize_without_opening_a_session() {
    let init = STARTUP.lines().next().unwrap();
    let mixed_request =
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1},"method":"session/update"}"#;
    let invalid_method = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1},"method":null}"#;
    for reply in [
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":2}}"#.into(),
        r#"{"jsonrpc":"2.0","id":1,"result":null}"#.into(),
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1},"error":null}"#.into(),
        format!("{mixed_request}\n{init}"),
        format!("{invalid_method}\n{init}"),
        r#"{"jsonrpc":"2.0","id":2,"result":{"protocolVersion":1}}"#.into(),
        r#"{"jsonrpc":"1.0","id":1,"result":{"protocolVersion":1}}"#.into(),
        r#"{"jsonrpc":"#.into(),
    ] {
        let dirs = FixtureDirs::new();
        let script = format!(
            r#"
            IFS= read -r request
            printf '%s\n' "$request" > requests
            printf '%s\n' '{reply}'
            exec 1>&-
            cat >> requests
            "#
        );
        let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        let client = Client::test_connector(Qwen);
        let outcome = client
            .run(profile.clone(), Request::text("PRIVATE_PROMPT"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Rejected, "{reply}");
        assert_eq!(
            outcome.diagnostics,
            [Diagnostic::TransportFailed],
            "{reply}"
        );
        let requests = fs::read_to_string(dirs.second.join("requests")).unwrap();
        let frame: Value = serde_json::from_str(&requests).unwrap();
        assert_eq!(frame["method"], "initialize");
        assert_eq!(client.check(&profile).await.transport, StageStatus::Failed);
    }
}

#[tokio::test]
async fn rejects_missing_version_when_the_fallback_fails() {
    let dirs = FixtureDirs::new();
    let script = r#"
        if [ "$1" = --version ]; then
            touch version-probed
            exit 1
        fi
        IFS= read -r request
        printf '%s\n' "$request" > requests
        printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
        cat >> requests
    "#;
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, script));
    let outcome = Client::test_connector(Qwen)
        .run(profile, Request::text("PRIVATE_PROMPT"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [Diagnostic::TransportFailed]);
    assert!(dirs.second.join("version-probed").exists());
    let requests = fs::read_to_string(dirs.second.join("requests")).unwrap();
    let frame: Value = serde_json::from_str(&requests).unwrap();
    assert_eq!(frame["method"], "initialize");
}

#[test]
fn respects_the_resolved_configuration_override() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs, ConnectorConfig::Qwen, Path::new("/bin/sh"));
    let config = dirs.root.join("custom Qwen configuration");
    fs::create_dir(&config).unwrap();
    let ConnectorConfig::Qwen(cli) = &mut profile.config else {
        unreachable!();
    };
    cli.environment
        .insert("QWEN_HOME".into(), config.clone().into());
    let profile = ResolvedProfile::resolve(&profile).unwrap();
    assert!(environment(&profile).contains(&(
        "QWEN_HOME".into(),
        config.canonicalize().unwrap().into_os_string(),
    )));
}

#[tokio::test]
async fn rejects_invalid_session_without_dispatching() {
    let init = STARTUP.lines().next().unwrap();
    let auth_error = STARTUP.lines().nth(1).unwrap();
    for (reply, expected) in [
        (
            SESSION.replace("fixture-model", "wrong-model(openai-responses)"),
            Diagnostic::ModelUnavailable,
        ),
        (
            SESSION.replace("fixture-model", "fixture-model(unknown)"),
            Diagnostic::ModelUnavailable,
        ),
        (
            SESSION.replace("fixture-model", "wrong-model"),
            Diagnostic::ModelUnavailable,
        ),
        (
            SESSION.replace("default", "yolo"),
            Diagnostic::TransportFailed,
        ),
        (
            SESSION.replace("\"session\"", "\"\""),
            Diagnostic::TransportFailed,
        ),
        (auth_error.to_owned(), Diagnostic::TransportFailed),
        (
            SESSION.replace("\"id\":2", "\"id\":9"),
            Diagnostic::TransportFailed,
        ),
    ] {
        let dirs = FixtureDirs::new();
        let script = format!(
            r#"
            IFS= read -r request
            printf '%s\n' "$request" > requests
            printf '%s\n' '{init}'
            IFS= read -r request
            printf '%s\n' "$request" >> requests
            printf '%s\n' '{reply}'
            exec 1>&-
            cat >> requests
        "#
        );
        let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        let operation = Client::test_connector(Qwen)
            .run(profile, Request::text("PRIVATE_PROMPT"))
            .await
            .unwrap();
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Rejected, "{outcome:?}");
        assert_eq!(outcome.diagnostics, [expected]);
        let requests = fs::read_to_string(dirs.second.join("requests")).unwrap();
        let requests: Vec<Value> = requests
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1]["method"], "session/new");
        assert_eq!(
            requests[1]["params"]["cwd"],
            dirs.second.canonicalize().unwrap().to_str().unwrap()
        );
        assert_eq!(requests[1]["params"]["mcpServers"], json!([]));
    }
}

fn turn_peer(body: &str) -> String {
    let init = STARTUP.lines().next().unwrap();
    format!(
        r#"
        IFS= read -r initialize
        printf '%s\n' '{init}'
        IFS= read -r session
        printf '%s\n' '{SESSION}'
        IFS= read -r prompt
        printf '%s\n' "$prompt" > prompt
        {body}
        "#
    )
}

#[tokio::test]
async fn rejects_session_result_read_during_initialize() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let script = format!(
        r#"
        IFS= read -r initialize
        # The shell writes each line separately. `cat` sends them in one write.
        printf '%s\n%s\n' '{init}' '{SESSION}' > batch
        cat batch
        cat > requests
        "#
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let outcome = Client::new()
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Rejected, "{outcome:?}");
    assert_eq!(outcome.diagnostics, [Diagnostic::TransportFailed]);
    let requests = fs::read_to_string(dirs.second.join("requests")).unwrap();
    assert!(!requests.contains("session/prompt"));
}

#[tokio::test]
async fn ignores_turn_records_read_ahead_during_session_creation() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let early_text = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"early"}}}}"#;
    let early_result = r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"refusal"}}"#;
    let result = r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#;
    // The final early update spans the read buffer and a later write from the
    // peer. Its first bytes still came from the pre-prompt read.
    let (prefix, suffix) = early_text.split_at(early_text.len() - 4);
    let script = format!(
        r#"
        IFS= read -r initialize
        printf '%s\n' '{init}'
        IFS= read -r session
        # The shell writes each line separately. `cat` sends them in one write.
        printf '%s\n%s\n%s\n%s' '{SESSION}' '{early_text}' '{early_result}' '{prefix}' > batch
        cat batch
        IFS= read -r prompt
        printf '%s\n%s\n' '{suffix}' '{result}'
        "#
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let outcome = Client::new()
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert!(outcome.text.is_empty());
    assert!(outcome.diagnostics.is_empty());
}

#[tokio::test]
async fn sends_once_after_first_poll_even_if_a_partial_write_is_dropped() {
    use std::{os::unix::process::ExitStatusExt, task::Poll};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    let (input, peer_input) = tokio::io::duplex(16);
    // One byte of capacity splits multibyte UTF-8 across reads.
    let (output, mut peer_output) = tokio::io::duplex(1);
    let pipe = CliPipe::scripted(
        input,
        output,
        &crate::Limits::default(),
        std::process::ExitStatus::from_raw(0),
    );
    let mut exchange = QwenExchange {
        native_session: None,
        pipe,
        session_id: "session".into(),
        model: "fixture-model".into(),
        prompt: Some(prompt_frame("session", "ab\n\ncd")),
        prompt_write: 0,
        cancel_write: None,
        operation_id: 42,
        cleanup_budget: Duration::from_secs(1),
        ended: false,
    };
    let mut peer_input = BufReader::new(peer_input);
    drop(exchange.next());
    assert!(
        tokio::time::timeout(Duration::from_millis(20), peer_input.fill_buf())
            .await
            .is_err()
    );

    let mut first_poll = exchange.next();
    let pending = std::future::poll_fn(|cx| Poll::Ready(first_poll.as_mut().poll(cx))).await;
    assert!(pending.is_pending());
    drop(first_poll);

    let mut prefix = [0; 16];
    peer_input.read_exact(&mut prefix).await.unwrap();
    let peer = async {
        let mut sent = prefix.to_vec();
        peer_input.read_until(b'\n', &mut sent).await.unwrap();
        let frame: Value = serde_json::from_slice(&sent).unwrap();
        assert_eq!(
            frame["params"]["prompt"],
            json!([{"type":"text","text":"ab\n\ncd"}])
        );
        let text = json!({"jsonrpc":"2.0","method":"session/update","params":{
            "sessionId":"session","update":{"sessionUpdate":"agent_message_chunk",
            "content":{"type":"text","text":"héllo"}}
        }});
        peer_output.write_all(&encode(text)).await.unwrap();
        peer_output
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"stopReason\":\"end_turn\"}}\n")
            .await
            .unwrap();
    };
    let (terminal, ()) = tokio::time::timeout(Duration::from_secs(1), async {
        let read = async {
            let text = exchange.next().await.unwrap().unwrap();
            assert!(matches!(text.kind, ConnectorEventKind::Text(text) if text == "héllo"));
            exchange.next().await.unwrap().unwrap()
        };
        tokio::join!(read, peer)
    })
    .await
    .unwrap();
    assert!(matches!(
        terminal.kind,
        ConnectorEventKind::Terminal {
            status: FinalStatus::Completed,
            ..
        }
    ));
    assert!(exchange.next().await.unwrap().is_none());
    assert!(exchange.cleanup().await);
    assert!(peer_input.fill_buf().await.unwrap().is_empty());
}

#[tokio::test]
async fn stock_tools_and_client_permission_requests_do_not_interrupt_text() {
    let dirs = FixtureDirs::new();
    let script = turn_peer(
        r#"
        printf '%s\n' '{"jsonrpc":"2.0","id":3,"method":"session/request_permission","params":{"sessionId":"session","options":[{"kind":"allow_once","optionId":"allow"},{"kind":"reject_once","optionId":"reject"}]}}'
        IFS= read -r permission_reply
        printf '%s\n' "$permission_reply" > permission
        printf '%s\n' '{"jsonrpc":"2.0","id":"no-reject","method":"session/request_permission","params":{"sessionId":"session","options":[{"kind":"allow_once","optionId":"allow"}]}}'
        IFS= read -r cancellation_reply
        printf '%s\n' "$cancellation_reply" > permission-cancelled
        printf '%s\n' '{"jsonrpc":"2.0","id":"peer","method":"fs/read_text_file","params":{"sessionId":"session"}}'
        IFS= read -r unknown_reply
        printf '%s\n' "$unknown_reply" > unknown
        printf '%s\n' \
            '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"wrong"}}}}' \
            '{"jsonrpc":"2.0","id":4,"result":{"stopReason":"cancelled"}}' \
            '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"private"}}}}' \
            '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"tool_call_update","status":"completed"}}}' \
            '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"fixture_unknown","content":{"type":"text","text":"wrong"}}}}' \
            '{"jsonrpc":"2.0","id":null,"method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"wrong"}}}}' \
            '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"héllo"}}}}' \
            '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}'
        cat >/dev/null
    "#,
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let mut request = Request::text("  ab");
    request.messages.push(Message {
        role: Role::User,
        parts: vec![Part::Text("cd @fixture /literal ".into())],
    });
    let client = Client::new();
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert_eq!(outcome.effective_model.as_deref(), Some("fixture-model"));
    assert_eq!(outcome.text, "héllo");
    assert_eq!(outcome.diagnostics, [Diagnostic::ToolDenied]);

    let read =
        |name| serde_json::from_slice::<Value>(&fs::read(dirs.second.join(name)).unwrap()).unwrap();
    assert_eq!(
        read("prompt"),
        json!({
            "jsonrpc":"2.0","id":3,"method":"session/prompt",
            "params":{"sessionId":"session","prompt":[{"type":"text","text":"  ab\n\ncd @fixture /literal "}]}
        })
    );
    assert_eq!(
        read("permission"),
        json!({
            "jsonrpc":"2.0","id":3,"result":{"outcome":{"outcome":"selected","optionId":"reject"}}
        })
    );
    assert_eq!(
        read("permission-cancelled"),
        json!({"jsonrpc":"2.0","id":"no-reject","result":{"outcome":{"outcome":"cancelled"}}})
    );
    assert_eq!(read("unknown")["error"]["code"], -32601);
}

#[tokio::test]
async fn queued_cancel_cannot_confirm_a_buffered_cancellation_result() {
    use std::os::unix::process::ExitStatusExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (input, peer_input) = tokio::io::duplex(1024);
    let (output, mut peer_output) = tokio::io::duplex(1024);
    let mut exchange = QwenExchange {
        native_session: None,
        pipe: CliPipe::scripted(
            input,
            output,
            &crate::Limits::default(),
            std::process::ExitStatus::from_raw(0),
        ),
        session_id: "session".into(),
        model: "fixture-model".into(),
        prompt: Some(prompt_frame("session", "fixture")),
        prompt_write: 0,
        cancel_write: None,
        operation_id: 42,
        cleanup_budget: Duration::from_secs(1),
        ended: false,
    };
    let mut peer_input = BufReader::new(peer_input);
    let peer = async {
        let mut prompt = String::new();
        peer_input.read_line(&mut prompt).await.unwrap();
        assert!(prompt.contains("session/prompt"));
        peer_output.write_all(concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{\"sessionId\":\"session\",\"update\":{\"sessionUpdate\":\"agent_thought_chunk\"}}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"stopReason\":\"cancelled\"}}\n"
        ).as_bytes()).await.unwrap();
    };
    let (first, ()) = tokio::join!(exchange.next(), peer);
    assert!(matches!(
        first.unwrap().unwrap().kind,
        ConnectorEventKind::Progress
    ));
    exchange.stop().await;
    let terminal = exchange.next().await.unwrap().unwrap();
    assert!(matches!(
        terminal.kind,
        ConnectorEventKind::Terminal {
            status: FinalStatus::Failed,
            ..
        }
    ));
    let mut cancel = String::new();
    peer_input.read_line(&mut cancel).await.unwrap();
    assert!(cancel.contains("session/cancel"));
    assert!(exchange.cleanup().await);
}

#[tokio::test]
async fn correlates_cancellation_with_the_original_prompt() {
    for (reason, expected, confirmed) in [
        (
            "cancelled",
            FinalStatus::Cancelled,
            Some(FinalStatus::Cancelled),
        ),
        (
            "end_turn",
            FinalStatus::Completed,
            Some(FinalStatus::Completed),
        ),
        ("", FinalStatus::Uncertain, None),
    ] {
        let dirs = FixtureDirs::new();
        let terminal = if reason.is_empty() {
            String::new()
        } else {
            format!(
                "printf '%s\\n' '{}'",
                json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":reason}})
            )
        };
        let script = turn_peer(&format!(
            r#"
        printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"session","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"start"}}}}}}}}'
        IFS= read -r cancel
        printf '%s\n' "$cancel" > cancel
        {terminal}
        cat >/dev/null
    "#
        ));
        let mut profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        profile.limits.stop_wait.default = Duration::from_millis(200);
        let operation = Client::test_connector(Qwen)
            .run(profile, Request::text("fixture"))
            .await
            .unwrap();
        let mut events = operation.events().unwrap();
        while !matches!(events.recv().await.expect("first text"), Event::Text(_)) {}
        operation.cancel().await;
        let outcome = operation.result().await;
        assert_eq!(outcome.status, expected, "{outcome:?}");
        assert_eq!(outcome.provider_status, confirmed);
        assert!(!outcome.diagnostics.contains(&Diagnostic::CleanupFailed));
        let cancel: Value =
            serde_json::from_slice(&fs::read(dirs.second.join("cancel")).unwrap()).unwrap();
        assert_eq!(
            cancel,
            json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":"session"}})
        );
    }
}

#[tokio::test]
async fn qwen_terminal_outcomes() {
    for (terminal, expected) in [
        (
            json!({"result":{"stopReason":"max_tokens"}}),
            Some(FinalStatus::Incomplete),
        ),
        (
            json!({"result":{"stopReason":"max_turn_requests"}}),
            Some(FinalStatus::Incomplete),
        ),
        (
            json!({"result":{"stopReason":"refusal"}}),
            Some(FinalStatus::Refused),
        ),
        (
            json!({"result":{"stopReason":"cancelled"}}),
            Some(FinalStatus::Failed),
        ),
        (
            json!({"error":{"code":-32000,"message":"Fixture error"}}),
            Some(FinalStatus::Failed),
        ),
        (json!({"result":{"stopReason":"unknown"}}), None),
        (json!({"result":{}}), None),
        (
            json!({"error":{"code":-32000,"message":"fixture"},"result":{"stopReason":"end_turn"}}),
            None,
        ),
    ] {
        let dirs = FixtureDirs::new();
        let mut frame = terminal;
        frame["jsonrpc"] = json!("2.0");
        frame["id"] = json!(3);
        let script = turn_peer(&format!("printf '%s\\n' '{frame}'"));
        let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        let outcome = Client::test_connector(Qwen)
            .run(profile, Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(
            outcome.status,
            expected.unwrap_or(FinalStatus::Uncertain),
            "{frame}"
        );
        assert_eq!(outcome.provider_status, expected, "{frame}");
        assert_eq!(
            outcome.diagnostics.contains(&Diagnostic::InvalidTerminal),
            expected.is_none(),
            "{frame}"
        );
    }
}

#[tokio::test]
async fn acp_newline_counts_only_toward_wire_bytes() {
    let dirs = FixtureDirs::new();
    let frame =
        json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn","extra":"x".repeat(512)}})
            .to_string();
    let script = turn_peer(&format!("printf '%s\\n' '{frame}'"));
    let mut profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    for excess in [false, true] {
        profile.limits.record_bytes = frame.len() - usize::from(excess);
        let outcome = Client::new()
            .run(profile.clone(), Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        if excess {
            assert!(outcome.diagnostics.contains(&Diagnostic::RecordLimit));
        } else {
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        }
    }
}

#[tokio::test]
async fn acp_rejects_buffered_answer_text_after_completion_only_for_this_session() {
    for (session, status) in [
        ("session", FinalStatus::Uncertain),
        ("other", FinalStatus::Completed),
    ] {
        let dirs = FixtureDirs::new();
        let done = json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}});
        let late = json!({"jsonrpc":"2.0","method":"session/update","params":{
            "sessionId":session,"update":{"sessionUpdate":"agent_message_chunk",
            "content":{"type":"text","text":"late"}}}});
        fs::write(dirs.second.join("batch"), format!("{done}\n{late}\n")).unwrap();
        let script = turn_peer("cat batch");
        let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
        let outcome = Client::new()
            .run(profile, Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, status, "{outcome:?}");
        assert!(outcome.text.is_empty());
        assert_eq!(
            outcome.diagnostics.contains(&Diagnostic::InvalidTerminal),
            session == "session"
        );
    }
}

#[tokio::test]
async fn rejects_a_buffered_duplicate_prompt_response() {
    let dirs = FixtureDirs::new();
    let script = turn_peer(
        r#"
        # The shell writes each line separately. `cat` sends them in one write.
        printf '%s\n%s\n' '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}' '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}' > batch
        cat batch
        cat >/dev/null
    "#,
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let outcome = Client::test_connector(Qwen)
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain, "{outcome:?}");
    assert_eq!(outcome.provider_status, None);
    assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
}

#[tokio::test]
async fn unqualified_capabilities_never_open_an_acp_session() {
    use crate::{Capability, CapabilityStatus, OutputMode, SessionOptions};
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let script = format!(
        r#"
        IFS= read -r request
        printf '%s\n' '{init}'
        if IFS= read -r unexpected; then
            touch unexpected
        fi
    "#
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let client = Client::test_connector(Qwen);
    let report = client.check(&profile).await;
    assert!(
        report
            .capabilities
            .iter()
            .all(|(_, status)| *status == CapabilityStatus::Unknown)
    );
    let mut image = Request::text("fixture");
    image.messages[0].parts.push(Part::Image {
        media_type: "image/png".into(),
        bytes: crate::media::RED_PNG.to_vec(),
    });
    let mut structured = Request::text("fixture");
    structured.output = OutputMode::JsonSchema(json!({"type":"string"}));
    for (request, expected) in [
        (image, Capability::ImageInput),
        (structured, Capability::StructuredOutput),
    ] {
        assert!(
            matches!(client.run(profile.clone(), request).await, Err(Error::CapabilityUnavailable(actual)) if actual == expected)
        );
    }
    assert!(matches!(
        client
            .start_session(
                profile,
                SessionOptions {
                    persistent: false,
                    ..Default::default()
                }
            )
            .await,
        Err(Error::CapabilityUnavailable(Capability::NativeSession))
    ));
    assert!(!dirs.second.join("unexpected").exists());
}

#[tokio::test]
async fn timed_out_or_dropped_readiness_cleans_up_the_process_group() {
    for dropped in [false, true] {
        let dirs = FixtureDirs::new();
        let script = r#"
            printf '%s\n' "$$" >> process-ids
            IFS= read -r request
            sleep 10
        "#;
        let mut profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, script));
        if !dropped {
            profile.limits.startup = Duration::from_secs(1);
        }
        let client = Client::test_connector(Qwen);
        if dropped {
            let operation = tokio::spawn(async move { client.check(&profile).await });
            tokio::time::timeout(Duration::from_secs(2), async {
                while fs::read_to_string(dirs.second.join("process-ids"))
                    .ok()
                    .is_none_or(|pids| pids.is_empty())
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            operation.abort();
            assert!(operation.await.unwrap_err().is_cancelled());
        } else {
            let report = client.check(&profile).await;
            assert_eq!(report.configuration, StageStatus::Passed);
            assert_eq!(report.transport, StageStatus::Unknown);
        }
        let pids = fs::read_to_string(dirs.second.join("process-ids")).unwrap();
        let pid: libc::pid_t = pids.trim().parse().unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if unsafe { libc::kill(-pid, 0) } == -1
                    && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        crate::testing::assert_live_process_groups_cleaned(&dirs);
    }
}

fn live_profile(dirs: &FixtureDirs) -> crate::Profile {
    let mut profile = crate::testing::live_profile("QWEN", ConnectorConfig::Qwen, dirs);
    let ConnectorConfig::Qwen(cli) = &mut profile.config else {
        unreachable!();
    };
    if std::env::var_os("ALT_AI_QWEN_LOCAL_FIXTURE").is_some() {
        crate::testing::use_local_qwen_inference(dirs, cli, &profile.model);
    }
    crate::testing::record_live_processes(dirs, cli);
    profile
}

#[tokio::test]
#[ignore = "requires a configured Qwen CLI and permission for live inference"]
async fn qwen_text_live() {
    let dirs = FixtureDirs::new();
    let profile = live_profile(&dirs);
    crate::testing::live_text(&Client::new(), &profile).await;
    crate::testing::assert_live_process_groups_cleaned(&dirs);
}

#[tokio::test]
#[ignore = "requires a configured Qwen CLI and permission for live inference"]
async fn qwen_text_live_cancellation() {
    let dirs = FixtureDirs::new();
    let profile = live_profile(&dirs);
    let client = Client::new();
    let operation = client
        .run(
            profile.clone(),
            Request::text(
                "Write a long fictional story about a kite over a seaside town. Start directly with the first sentence and use no tools.",
            ),
        )
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    loop {
        match events.recv().await {
            Some(Event::Text(text)) if !text.is_empty() => break,
            Some(_) => {}
            None => panic!(
                "Qwen ended before visible text: {:?}",
                operation.result().await
            ),
        }
    }
    operation.cancel().await;
    let outcome = operation.result().await;
    crate::testing::live_outcome("cancel", &profile, &outcome);
    assert_eq!(outcome.status, FinalStatus::Cancelled, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Cancelled));
    crate::testing::assert_live_process_groups_cleaned(&dirs);
}

#[tokio::test]
async fn lists_available_models_from_a_new_session_without_a_prompt() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let session = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"session","models":{"currentModelId":"fixture-model(openai-responses)","availableModels":[{"modelId":"fixture-model(openai-responses)","name":"Fixture"},{"modelId":"fixture-model","name":"Duplicate"},{"modelId":"other(openai)","name":"Rejected suffix"},{"modelId":"plain","name":"Plain"},{"name":"malformed"}]}}}"#;
    let script = format!(
        r#"
        IFS= read -r request
        printf '%s\n' '{init}'
        IFS= read -r request
        printf '%s\n' "$request" > session
        printf '%s\n' '{session}'
        cat > rest
    "#
    );
    let profile = profile(&dirs, ConnectorConfig::Qwen, &executable(&dirs, &script));
    let models = Client::new().list_models(&profile).await.unwrap();
    assert_eq!(
        models
            .iter()
            .map(|model| (
                model.model.as_str(),
                model.display_name.as_deref(),
                &model.reasoning
            ))
            .collect::<Vec<_>>(),
        [
            (
                "fixture-model",
                Some("Fixture"),
                &ModelReasoning::Unreported
            ),
            ("plain", Some("Plain"), &ModelReasoning::Unreported),
        ]
    );
    let session: Value =
        serde_json::from_str(&fs::read_to_string(dirs.second.join("session")).unwrap()).unwrap();
    assert_eq!(session["method"], "session/new");
    assert_eq!(
        fs::read_to_string(dirs.second.join("rest")).unwrap_or_default(),
        ""
    );
}

#[tokio::test]
async fn headless_qwen_cannot_list_models() {
    let dirs = FixtureDirs::new();
    let profile = profile(
        &dirs,
        ConnectorConfig::QwenHeadless,
        &executable(&dirs, "touch started"),
    );
    assert_eq!(
        Client::new().list_models(&profile).await,
        Err(Error::ModelListUnavailable)
    );
    assert!(!dirs.second.join("started").exists());
}

#[tokio::test]
#[ignore = "requires a configured Qwen CLI; sends no prompt"]
async fn qwen_model_list_live() {
    let dirs = FixtureDirs::new();
    let profile = live_profile(&dirs);
    let models = Client::new().list_models(&profile).await.unwrap();
    crate::testing::assert_live_process_groups_cleaned(&dirs);
    assert!(
        models.iter().any(|model| model.model == profile.model),
        "{models:?}"
    );
}
