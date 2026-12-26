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
    printf '%s\n' "${QWEN_ALT_AI_REASONING_EFFORT:-}" > reasoning
    cat > prompt
    cat replay
"#;

fn replay(dirs: &FixtureDirs, records: &[&str]) {
    fs::write(dirs.second.join("replay"), records.join("\n") + "\n").unwrap();
}

#[tokio::test]
async fn headless_sends_reasoning_only_to_the_build_that_applies_it() {
    for version in [BUILD_VERSION, REASONING_BUILD_VERSION] {
        let dirs = FixtureDirs::new();
        let profile = profile(&dirs);
        fs::write(dirs.second.join("version"), version).unwrap();
        replay(&dirs, &[INIT, TEXT, TEXT_RESULT]);
        let request = Request {
            options: crate::ProviderOptions::Qwen(crate::QwenOptions {
                reasoning_effort: Some(crate::QwenReasoningEffort::Off),
            }),
            ..Request::text("fixture")
        };
        let report = Client::new().capabilities(&profile, None).await.unwrap();
        for schema in [false, true] {
            let mut shape = crate::RequestShape::new(
                crate::OperationShape::OneShot,
                vec![crate::MessageShape::new(
                    crate::Role::User,
                    vec![crate::PartShape::Text],
                )],
            );
            shape.json_schema = schema;
            let supported = if schema {
                Support::Verified
            } else {
                Support::Baseline
            };
            assert_eq!(report.support(&shape), Ok(supported));
            shape.options = request.options.clone();
            let expected = if version == REASONING_BUILD_VERSION {
                supported
            } else {
                Support::Unsupported(UnsupportedReason::ProviderVersion)
            };
            assert_eq!(report.support(&shape), Ok(expected));
        }
        let outcome = Client::new()
            .run(profile, request)
            .await
            .unwrap()
            .result()
            .await;
        if version == REASONING_BUILD_VERSION {
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            assert_eq!(
                fs::read_to_string(dirs.second.join("reasoning")).unwrap(),
                "none\n"
            );
        } else {
            assert!(
                outcome
                    .diagnostics
                    .contains(&Diagnostic::CapabilityUnverified)
            );
            assert!(!dirs.second.join("prompt").exists());
        }
    }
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
async fn headless_rejects_success_before_the_prompt_is_written() {
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    executable(&dirs, &SCRIPT.replace("cat > prompt", "exec 0<&-"));
    replay(&dirs, &[INIT, TEXT_RESULT]);
    let outcome = Client::new()
        .run(profile, Request::text("x".repeat(1024 * 1024)))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain, "{outcome:?}");
    assert!(outcome.diagnostics.contains(&Diagnostic::TransportFailed));
    assert!(outcome.text.is_empty());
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
async fn contradictory_schema_results_cannot_confirm_success() {
    let dirs = FixtureDirs::new();
    let profile = profile(&dirs);
    let request = Request {
        output: OutputMode::JsonSchema(json!({"type":"integer"})),
        ..Request::text("fixture")
    };
    let terminal = json!({
        "type":"result","subtype":"success","session_id":"session","is_error":false,
        "structured_result":42
    })
    .to_string();
    let error = TOOL_RESULT.replace("false", "true");
    let wrong_role = TOOL_RESULT.replace("\"user\"", "\"assistant\"");
    for frames in [
        vec![INIT, TOOL, &error, TOOL_RESULT, &terminal],
        vec![INIT, TOOL, TOOL_RESULT, &error, &terminal],
        vec![INIT, TOOL, &wrong_role, &terminal],
    ] {
        replay(&dirs, &frames);
        let outcome = Client::new()
            .run(profile.clone(), request.clone())
            .await
            .unwrap()
            .result()
            .await;
        assert_ne!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(outcome.structured.is_none());
    }
}

#[tokio::test]
async fn schema_requires_the_correlated_result_and_local_validation() {
    let dirs = FixtureDirs::new();
    let mut profile = profile(&dirs);
    let client = Client::new();
    let request = Request {
        model: Some(MODEL.into()),
        output: OutputMode::JsonSchema(json!({
            "type":"object","properties":{"answer":{"type":"string"}},"required":["answer"]
        })),
        ..Request::text("fixture")
    };
    let mut wrong = request.clone();
    wrong.model = Some("unqualified".into());
    assert_eq!(
        client.run(profile.clone(), wrong).await.err(),
        Some(Error::CapabilityUnavailable(Capability::StructuredOutput))
    );
    assert!(!dirs.second.join("prompt").exists());
    profile.model = "unqualified".into();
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
    let terminal = json!({
        "type":"result","subtype":"success","session_id":"session","is_error":false,
        "structured_result":{"answer":"orchid"}
    });
    let mut rerouted: Value = serde_json::from_str(TOOL).unwrap();
    rerouted["message"]["model"] = json!("different-model");
    replay(
        &dirs,
        &[
            INIT,
            &rerouted.to_string(),
            TOOL_RESULT,
            &terminal.to_string(),
        ],
    );
    let outcome = client
        .run(profile.clone(), request.clone())
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Failed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert_eq!(outcome.requested_model, MODEL);
    assert_eq!(outcome.effective_model.as_deref(), Some("different-model"));
    assert!(outcome.diagnostics.contains(&Diagnostic::ModelUnavailable));
    assert_eq!(outcome.structured, None);

    replay(&dirs, &[&INIT.replace(MODEL, "different-model")]);
    let outcome = client
        .run(profile.clone(), request.clone())
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.provider_status, None);
    assert_eq!(outcome.effective_model.as_deref(), Some("different-model"));
    assert!(outcome.diagnostics.contains(&Diagnostic::ModelUnavailable));
    fs::remove_file(dirs.second.join("prompt")).unwrap();
    fs::write(dirs.second.join("version"), VERSION).unwrap();
    assert_eq!(
        client.run(profile, request).await.err(),
        Some(Error::CapabilityUnavailable(Capability::StructuredOutput))
    );
    assert!(!dirs.second.join("prompt").exists());
}

#[tokio::test]
#[ignore = "requires the pinned Qwen literal-input build and local Ollama"]
async fn qwen_headless_literal_schema_live() {
    let dirs = FixtureDirs::new();
    let bin = std::env::var_os("ALT_AI_QWEN_LITERAL_BIN").expect("pinned Qwen executable");
    let mut profile = cli_profile(
        &dirs,
        ConnectorConfig::QwenHeadless,
        std::path::Path::new(&bin),
    );
    profile.model = MODEL.into();
    let ConnectorConfig::QwenHeadless(cli) = &mut profile.config else {
        unreachable!()
    };
    crate::testing::use_local_qwen_inference(&dirs, cli, MODEL);
    cli.search_path = std::env::split_paths(&std::env::var_os("PATH").unwrap()).collect();
    crate::testing::record_live_processes(&dirs, cli);

    let client = Client::new();
    let report = client.check(&profile).await;
    assert!(matches!(
        report.provider_version.as_deref(),
        Some(BUILD_VERSION | REASONING_BUILD_VERSION)
    ));
    let request = Request {
        output: OutputMode::JsonSchema(json!({
            "type":"object","properties":{"answer":{"type":"string"}},"required":["answer"]
        })),
        ..Request::text(
            "Return the word orchid as the answer. The text fixture is user@example.com.",
        )
    };
    let outcome = client
        .run(profile.clone(), request)
        .await
        .unwrap()
        .result()
        .await;
    crate::testing::live_outcome("Qwen literal schema", &profile, &outcome);
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.effective_model.as_deref(), Some(MODEL));
    assert_eq!(outcome.structured, Some(json!({"answer":"orchid"})));
    crate::testing::assert_live_process_groups_cleaned(&dirs);
}
