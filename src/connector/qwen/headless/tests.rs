use super::*;
use crate::{
    Client, ConnectorConfig, Event,
    testing::{FixtureDirs, cli_profile, executable},
};
use serde_json::json;
use std::fs;

const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"session","model":"qwen3.6:35b-a3b","qwen_code_version":"0.28.4"}"#;
const TEXT: &str = r#"{"type":"stream_event","session_id":"session","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"orchid"}}}"#;
const TEXT_RESULT: &str = r#"{"type":"result","subtype":"success","session_id":"session","is_error":false,"result":"orchid"}"#;
const TOOL: &str = r#"{"type":"assistant","session_id":"session","message":{"content":[{"type":"tool_use","name":"structured_output","id":"call"}]}}"#;
const TOOL_RESULT: &str = r#"{"type":"user","session_id":"session","message":{"content":[{"type":"tool_result","tool_use_id":"call","is_error":false}]}}"#;

const SCRIPT: &str = r#"
    if [ "$1" = --version ]; then cat version; exit; fi
    test "${QWEN_ALT_AI_LITERAL_INPUT:-}" = 1
    printf '%s\n' "$@" > arguments
    cat > prompt
    cat replay
"#;

fn replay(dirs: &FixtureDirs, records: &[&str]) {
    fs::write(dirs.second.join("replay"), records.join("\n") + "\n").unwrap();
}

fn profile(dirs: &FixtureDirs) -> crate::Profile {
    fs::write(dirs.second.join("version"), BUILD_VERSION).unwrap();
    let mut profile = cli_profile(
        dirs,
        ConnectorConfig::QwenHeadless,
        &executable(dirs, SCRIPT),
    );
    profile.model = MODEL.into();
    profile
}

#[tokio::test]
async fn text_reconciles_and_rejects_ordinary_tools() {
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    let client = Client::new();
    let prompt = "Contact user@example.com about @existing-fixture.txt.";
    replay(&dirs, &[INIT, TEXT, TEXT_RESULT]);
    let operation = client
        .run(profile.clone(), Request::text(prompt))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    let mut deltas = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            deltas.push_str(&delta);
        }
    }
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.text, "orchid");
    assert_eq!(outcome.text, deltas);
    assert_eq!(
        fs::read_to_string(dirs.second.join("prompt")).unwrap(),
        prompt
    );
    let args = fs::read_to_string(dirs.second.join("arguments")).unwrap();
    assert!(args.contains("--max-tool-calls\n0\n"));
    assert!(args.contains("--include-partial-messages\n"));

    let forbidden = TOOL.replace(SCHEMA_TOOL, "read_file");
    replay(&dirs, &[INIT, &forbidden, TEXT_RESULT]);
    let outcome = client
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolViolation));
    assert_ne!(outcome.status, FinalStatus::Completed);
}

#[tokio::test]
async fn schema_requires_the_correlated_result_and_local_validation() {
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    let client = Client::new();
    let request = Request {
        output: OutputMode::JsonSchema(json!({
            "type":"object","properties":{"answer":{"type":"string"}},"required":["answer"]
        })),
        ..Request::text("fixture")
    };
    for (value, expected) in [
        (json!({"answer":"orchid"}), FinalStatus::Completed),
        (json!({"answer":5}), FinalStatus::Failed),
    ] {
        let terminal = json!({
            "type":"result","subtype":"success","session_id":"session","is_error":false,
            "result":value.to_string(),"structured_result":value
        });
        replay(&dirs, &[INIT, TOOL, TOOL_RESULT, &terminal.to_string()]);
        let outcome = client
            .run(profile.clone(), request.clone())
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, expected, "{outcome:?}");
        assert_eq!(
            outcome.structured,
            (expected == FinalStatus::Completed).then_some(value)
        );
    }
    let args = fs::read_to_string(dirs.second.join("arguments")).unwrap();
    assert!(args.contains("--json-schema\n"));
    assert!(!args.contains("--include-partial-messages\n"));
    fs::remove_file(dirs.second.join("prompt")).unwrap();
    fs::write(dirs.second.join("version"), VERSION).unwrap();
    assert_eq!(
        client.run(profile, request).await.err(),
        Some(Error::CapabilityUnavailable(Capability::StructuredOutput))
    );
    assert!(!dirs.second.join("prompt").exists());
}
