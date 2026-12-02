use super::*;
use crate::{
    Connector, FinalStatus, Request,
    cli::tests::{executable, profile},
    transport::tests::FixtureDirs,
};
use std::fs;

const STARTUP: &str = include_str!("../../tests/fixtures/cli/qwen/startup.ndjson");
const SESSION: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"session","modes":{"currentModeId":"default"},"models":{"currentModelId":"fixture-model"}}}"#;

#[tokio::test]
async fn ready_transport_does_not_open_a_session_or_send_a_prompt() {
    let dirs = FixtureDirs::new();
    let init = STARTUP.lines().next().unwrap();
    let script = format!(
        r#"
        printf '%s\n' "$@" > arguments
        printf '%s\n' "$PWD" "$HOME" "$QWEN_HOME" "$QWEN_TELEMETRY_ENABLED" > environment
        IFS= read -r request
        printf '%s\n' "$request" > requests
        printf '%s\n' '{init}'
        cat >> requests
    "#
    );
    let profile = profile(&dirs, ProfileConfig::Qwen, &executable(&dirs, &script));
    let connector = Connector::test_adapter(Qwen);
    let report = connector.check(&profile).await;
    assert_eq!(report.transport, StageStatus::Passed);
    assert_eq!(report.tools, StageStatus::Inapplicable);
    assert_eq!(report.provider_version.as_deref(), Some("0.26.4"));
    let args = fs::read_to_string(dirs.second.join("arguments")).unwrap();
    let prefix = [
        "--acp",
        "--safe-mode",
        "--approval-mode",
        "default",
        "--chat-recording=false",
        "--model=fixture-model",
        "--exclude-tools",
    ];
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        prefix
            .into_iter()
            .chain(KNOWN_TOOLS.iter().copied())
            .collect::<Vec<_>>()
    );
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
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs, ProfileConfig::Qwen, Path::new("/bin/sh"));
    let profile = ResolvedProfile::resolve(&profile).unwrap();
    let args = arguments(&profile, "--yolo");
    assert!(args.contains(&OsString::from("--model=--yolo")));
    assert!(!args.contains(&OsString::from("--yolo")));
}

#[tokio::test]
async fn rejects_unproven_tools_before_starting_qwen() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(
        &dirs,
        ProfileConfig::Qwen,
        &executable(&dirs, "touch started"),
    );
    let ProfileConfig::Qwen(cli) = &mut profile.config else {
        unreachable!();
    };
    cli.policy.allowed_tools.insert("read_file".into());

    let outcome = Connector::test_adapter(Qwen)
        .run_once(profile, Request::text("PRIVATE_PROMPT"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.diagnostics, [Diagnostic::ToolUnavailable]);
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
        let profile = profile(&dirs, ProfileConfig::Qwen, &executable(&dirs, &script));
        let outcome = Connector::test_adapter(Qwen)
            .run_once(profile, Request::text("PRIVATE_PROMPT"))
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
    }
}

#[test]
fn respects_the_resolved_configuration_override() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs, ProfileConfig::Qwen, Path::new("/bin/sh"));
    let config = dirs.root.join("custom Qwen configuration");
    fs::create_dir(&config).unwrap();
    let ProfileConfig::Qwen(cli) = &mut profile.config else {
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
async fn rejects_missing_session_inventory_without_dispatching() {
    let init = STARTUP.lines().next().unwrap();
    let auth_error = STARTUP.lines().nth(1).unwrap();
    for (reply, expected) in [
        (SESSION.to_owned(), Diagnostic::ToolUnavailable),
        (
            SESSION.replace("fixture-model", "fixture-model(openai-responses)"),
            Diagnostic::ToolUnavailable,
        ),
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
            cat >> requests
        "#
        );
        let profile = profile(&dirs, ProfileConfig::Qwen, &executable(&dirs, &script));
        let operation = Connector::test_adapter(Qwen)
            .run_once(profile, Request::text("PRIVATE_PROMPT"))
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

#[tokio::test]
#[ignore = "requires a configured Qwen CLI and verified ACP session tools"]
async fn qwen_text_live() {
    let dirs = FixtureDirs::new();
    let profile = crate::cli::tests::live_profile("QWEN", ProfileConfig::Qwen, &dirs);
    crate::cli::tests::live_text(&Connector::test_adapter(Qwen), &profile).await;
}
