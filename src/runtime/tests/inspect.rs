//! Local access, request support lookup, and agreement with submission.
use super::*;
use crate::{
    ClaudeConfig, CodexFilesystem, CredentialRef, OllamaLocalOptions, ProviderOptions,
    media::{PLACEHOLDER_JPEG, PLACEHOLDER_WEBP, RED_PNG},
    runtime::Observation,
    testing::{FixtureDirs, cli_profile as cli_fixture, executable},
};
use serde_json::json;
use std::{fs, path::Path};

const MARKER: &str = "PRIVATE_CONTENT";
const NO_PATH: Support = Support::Unsupported(UnsupportedReason::NoConnectorPath);
const POLICY: Support = Support::Unsupported(UnsupportedReason::ProfilePolicy);
const FAILED: Support = Support::Unknown(UnknownReason::ObservationFailed);

fn part(kind: &PartShape) -> Part {
    match kind {
        PartShape::Text => Part::Text(MARKER.into()),
        PartShape::Image { media_type } => Part::Image {
            media_type: media_type.clone(),
            bytes: match media_type.as_str() {
                "image/jpeg" => PLACEHOLDER_JPEG,
                "image/webp" => PLACEHOLDER_WEBP,
                _ => RED_PNG,
            }
            .into(),
        },
    }
}

fn request(shape: &RequestShape) -> Request {
    Request {
        messages: shape
            .messages
            .iter()
            .map(|message| Message {
                role: message.role,
                parts: message.parts.iter().map(part).collect(),
            })
            .collect(),
        output: if shape.json_schema {
            OutputMode::JsonSchema(json!({"type":"object"}))
        } else {
            OutputMode::Text
        },
        options: shape.options.clone(),
        ..Request::default()
    }
}

fn image(media_type: &str) -> PartShape {
    PartShape::Image {
        media_type: media_type.into(),
    }
}

fn parts(parts: Vec<PartShape>) -> RequestShape {
    RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(Role::User, parts)],
    )
}

fn text_shape() -> RequestShape {
    parts(vec![PartShape::Text])
}

fn schema_shape() -> RequestShape {
    RequestShape {
        json_schema: true,
        ..text_shape()
    }
}

fn turn_shape(persistent: bool) -> RequestShape {
    RequestShape {
        operation: OperationShape::SessionTurn { persistent },
        ..text_shape()
    }
}

fn compaction(persistent: bool) -> RequestShape {
    RequestShape::new(OperationShape::Compaction { persistent }, vec![])
}

/// Looks up a shape, submits the same request, and checks that they agree.
///
/// Returns the lookup and what submission did: a rejection, or an outcome.
async fn compare(
    client: &Client,
    profile: &Profile,
    shape: &RequestShape,
) -> (Result<Support, Error>, Result<Outcome, Error>) {
    let report = client.capabilities(profile, None).await.unwrap();
    let support = report.support(shape);
    let submitted = match shape.operation {
        OperationShape::OneShot => match client.run(profile.clone(), request(shape)).await {
            Ok(operation) => Ok(operation.result().await),
            Err(error) => Err(error),
        },
        OperationShape::SessionTurn { persistent } | OperationShape::Compaction { persistent } => {
            // Every session case here must fail before it opens a session.
            Err(client
                .start_session(
                    profile.clone(),
                    SessionOptions {
                        persistent,
                        ..SessionOptions::default()
                    },
                )
                .await
                .err()
                .expect("session rejection"))
        }
    };
    match support {
        Err(error) => assert_eq!(submitted.as_ref().err(), Some(&error), "{shape:?}"),
        Ok(Support::Unsupported(_) | Support::Unknown(_)) => {
            if let Ok(outcome) = &submitted {
                assert_ne!(outcome.status, FinalStatus::Completed, "{shape:?}");
                assert_eq!(outcome.provider_status, None, "{shape:?}");
            }
        }
        Ok(_) => assert!(
            !matches!(
                submitted,
                Err(Error::InvalidRequest
                    | Error::CapabilityUnavailable(_)
                    | Error::CapabilityCombinationUnavailable(_))
            ),
            "{shape:?} {submitted:?}"
        ),
    }
    (support, submitted)
}

fn codex(cli: CliConfig) -> ConnectorConfig {
    ConnectorConfig::Codex(CodexConfig {
        cli,
        home: None,
        filesystem: None,
    })
}

fn managed(cli: CliConfig) -> ConnectorConfig {
    ConnectorConfig::Claude(ClaudeConfig {
        managed_tools: true,
        ..cli.into()
    })
}

fn cli(profile: &mut Profile) -> &mut CliConfig {
    match &mut profile.config {
        ConnectorConfig::Codex(config) => &mut config.cli,
        ConnectorConfig::Claude(config) => &mut config.cli,
        ConnectorConfig::Qwen(cli) | ConnectorConfig::QwenHeadless(cli) => cli,
        _ => unreachable!(),
    }
}

/// A loopback port with nothing listening.
fn closed_endpoint() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

fn ollama(local: bool, endpoint: String) -> Profile {
    Profile {
        config: if local {
            ConnectorConfig::OllamaLocal { endpoint }
        } else {
            ConnectorConfig::Ollama(OllamaConfig {
                endpoint,
                credential: None,
            })
        },
        ..profile()
    }
}

fn local(mut shape: RequestShape) -> RequestShape {
    shape.options = ProviderOptions::OllamaLocal(OllamaLocalOptions::new(1024, 0, false, 16, 0.0));
    shape
}

#[tokio::test]
async fn connector_and_policy_limits_hold_while_the_provider_is_offline() {
    let dirs = FixtureDirs::new();
    let peer = executable(&dirs, "head -n 1 > received; exit 1");
    let cli_profile = |config| cli_fixture(&dirs, config, &peer);
    let png = || parts(vec![PartShape::Text, image("image/png")]);
    let sessions = || {
        [
            (turn_shape(true), NO_PATH),
            (turn_shape(false), NO_PATH),
            (compaction(true), NO_PATH),
            (compaction(false), NO_PATH),
        ]
    };
    let mut cases = Vec::new();

    let codex_profile = cli_profile(codex);
    cases.extend([
        (codex_profile.clone(), turn_shape(false), NO_PATH),
        (codex_profile.clone(), turn_shape(true), POLICY),
        (codex_profile.clone(), compaction(true), POLICY),
        (codex_profile.clone(), text_shape(), Support::Baseline),
        (codex_profile.clone(), png(), FAILED),
    ]);
    let mut unproven = codex_profile.clone();
    cli(&mut unproven).policy.allowed_tools = ["shell".to_owned()].into();
    cases.push((unproven, text_shape(), POLICY));
    let mut searching = codex_profile;
    cli(&mut searching).policy.allowed_tools = ["web_search".to_owned()].into();
    cases.push((searching, text_shape(), FAILED));

    let claude = cli_profile(crate::testing::claude);
    cases.extend(sessions().map(|(shape, support)| (claude.clone(), shape, support)));
    cases.extend([
        (claude.clone(), png(), NO_PATH),
        (claude.clone(), schema_shape(), FAILED),
        (claude.clone(), text_shape(), Support::Baseline),
        (cli_profile(managed), schema_shape(), POLICY),
        (cli_profile(managed), text_shape(), Support::Baseline),
    ]);
    let mut listed = claude;
    cli(&mut listed).policy.allowed_tools = ["Read".to_owned()].into();
    cases.push((listed, text_shape(), POLICY));

    let acp = cli_profile(ConnectorConfig::Qwen);
    cases.extend([
        (acp.clone(), turn_shape(true), POLICY),
        (acp.clone(), turn_shape(false), NO_PATH),
        (acp.clone(), compaction(true), NO_PATH),
        (acp.clone(), compaction(false), NO_PATH),
        (acp.clone(), png(), NO_PATH),
        (acp.clone(), schema_shape(), NO_PATH),
        (acp, text_shape(), Support::Baseline),
    ]);
    let headless = cli_profile(ConnectorConfig::QwenHeadless);
    cases.extend(sessions().map(|(shape, support)| (headless.clone(), shape, support)));
    cases.extend([
        (headless.clone(), png(), NO_PATH),
        (headless.clone(), schema_shape(), FAILED),
        (headless, text_shape(), FAILED),
    ]);

    let chat = ollama(false, closed_endpoint());
    cases.extend(sessions().map(|(shape, support)| (chat.clone(), shape, support)));
    cases.extend([
        (chat.clone(), schema_shape(), NO_PATH),
        (chat.clone(), png(), FAILED),
        (chat, text_shape(), Support::Baseline),
    ]);
    let local_only = ollama(true, closed_endpoint());
    cases.extend([
        (local_only.clone(), local(turn_shape(false)), NO_PATH),
        (local_only.clone(), local(turn_shape(true)), NO_PATH),
        (local_only.clone(), compaction(false), NO_PATH),
        (local_only.clone(), compaction(true), NO_PATH),
        (local_only.clone(), local(text_shape()), Support::Baseline),
        (
            local_only.clone(),
            local(parts(vec![PartShape::Text, image("image/jpeg")])),
            FAILED,
        ),
        (local_only.clone(), local(png()), FAILED),
        (
            local_only,
            local(parts(vec![PartShape::Text, image("image/webp")])),
            FAILED,
        ),
    ]);

    let client = Client::new();
    for (profile, shape, expected) in cases {
        let received = dirs.second.join("received");
        let _ = fs::remove_file(&received);
        let (support, _) = compare(&client, &profile, &shape).await;
        assert_eq!(
            support,
            Ok(expected),
            "{:?} {shape:?}",
            profile.config.connector()
        );
        if !matches!(expected, Support::Baseline) {
            let received = fs::read_to_string(received).unwrap_or_default();
            assert!(!received.contains(MARKER), "{shape:?}");
        }
    }
}

#[tokio::test]
async fn unrepresentable_shapes_return_the_submission_error() {
    let dirs = FixtureDirs::new();
    let peer = executable(&dirs, "exit 1");
    let assistant = RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(Role::Assistant, vec![PartShape::Text])],
    );
    let chat = ollama(false, closed_endpoint());
    let local_only = ollama(true, closed_endpoint());
    let claude = cli_fixture(&dirs, crate::testing::claude, &peer);
    let mut foreign = text_shape();
    foreign.options = ProviderOptions::Codex(CodexOptions::default());
    for (profile, shape) in [
        (cli_fixture(&dirs, codex, &peer), assistant.clone()),
        (claude.clone(), assistant),
        (claude.clone(), foreign),
        (claude, parts(vec![])),
        (
            chat.clone(),
            parts(vec![PartShape::Text, image("image/jpeg")]),
        ),
        (
            chat.clone(),
            parts(vec![
                PartShape::Text,
                image("image/png"),
                PartShape::Text,
                image("image/png"),
            ]),
        ),
        (local_only.clone(), text_shape()),
        (local_only.clone(), local(schema_shape())),
        (
            local_only.clone(),
            local(parts(vec![PartShape::Text, image("image/heic")])),
        ),
    ] {
        let (support, _) = compare(&Client::new(), &profile, &shape).await;
        assert_eq!(support, Err(Error::InvalidRequest), "{shape:?}");
    }
    // A local-only profile rejects an override before any contact.
    assert_eq!(
        Client::new()
            .capabilities(&local_only, Some("other"))
            .await
            .err(),
        Some(Error::InvalidRequest)
    );
    let mut filled = compaction(true);
    filled.messages = text_shape().messages;
    let report = Client::new().capabilities(&local_only, None).await.unwrap();
    assert_eq!(report.support(&filled), Err(Error::InvalidRequest));
}

fn observed(profile: &Profile, evidence: Vec<CapabilityEvidence>) -> CapabilityReport {
    let resolved = ResolvedProfile::resolve(profile).unwrap();
    let check = CheckReport {
        authentication: StageStatus::Passed,
        model: StageStatus::Passed,
        provider_version: Some("0.172.0".into()),
        ..CheckReport::default()
    };
    CapabilityReport {
        model: profile.model.clone(),
        check: check.clone(),
        access: profile.access().unwrap(),
        image_input: None,
        reasoning: Default::default(),
        conditions: vec![],
        observation: Arc::new(Observation {
            checked: ConnectorCheck {
                report: check,
                evidence,
            },
            profile: resolved,
            started: Instant::now(),
        }),
    }
}

#[tokio::test(start_paused = true)]
async fn lookup_uses_exact_current_evidence_and_keeps_summaries() {
    let profile = super::cli_profile();
    let resolved = ResolvedProfile::resolve(&profile).unwrap();
    let row = |mode, capabilities: &[Capability]| {
        CapabilityEvidence::verified(&resolved, "0.172.0", mode, capabilities)
    };
    let rows = || {
        vec![
            row(Mode::OneShot, &[Capability::ImageInput]),
            row(Mode::OneShot, &[Capability::StructuredOutput]),
            row(Mode::Retained, &[Capability::NativeSession]),
            row(
                Mode::Retained,
                &[Capability::NativeSession, Capability::Compaction],
            ),
        ]
    };
    let png = parts(vec![PartShape::Text, image("image/png")]);
    let mut both = png.clone();
    both.json_schema = true;
    let combination =
        CapabilityCombination::new(&[Capability::ImageInput, Capability::StructuredOutput]);

    let webp = parts(vec![PartShape::Text, image("image/webp")]);
    let report = observed(&profile, rows());
    for shape in [
        &png,
        &webp,
        &schema_shape(),
        &turn_shape(true),
        &compaction(true),
    ] {
        assert_eq!(report.support(shape), Ok(Support::Verified), "{shape:?}");
    }
    assert_eq!(
        report.support(&both),
        Ok(Support::Unknown(UnknownReason::Unqualified(combination)))
    );

    let mut ambiguous = rows();
    ambiguous.push(row(Mode::OneShot, &[Capability::ImageInput]));
    assert!(matches!(
        observed(&profile, ambiguous).support(&png),
        Ok(Support::Unknown(UnknownReason::Ambiguous(_)))
    ));

    // A failed combination leaves both single capabilities verified.
    let mut incompatible = rows();
    incompatible.push(CapabilityEvidence {
        status: CapabilityStatus::Unsupported,
        ..row(
            Mode::OneShot,
            &[Capability::ImageInput, Capability::StructuredOutput],
        )
    });
    let failed = observed(&profile, incompatible);
    assert_eq!(
        failed.support(&both),
        Ok(Support::Unsupported(UnsupportedReason::Incompatible(
            combination
        )))
    );
    for capability in [
        Capability::ImageInput,
        Capability::StructuredOutput,
        Capability::NativeSession,
        Capability::Compaction,
    ] {
        assert_eq!(
            status(
                &failed.observation.checked,
                &resolved.scope,
                &profile.model,
                capability
            ),
            CapabilityStatus::Verified,
            "{capability:?}"
        );
    }

    assert!(!report.is_expired());
    tokio::time::advance(Duration::from_secs(60)).await;
    assert!(report.is_expired());
    assert_eq!(
        report.support(&png),
        Ok(Support::Unknown(UnknownReason::Expired))
    );
    assert_eq!(report.support(&text_shape()), Ok(Support::Baseline));
    assert_eq!(report.support(&turn_shape(false)), Ok(NO_PATH));
}

#[tokio::test]
async fn access_is_local_and_reports_hide_private_values() {
    let dirs = FixtureDirs::new();
    let peer = executable(&dirs, "touch started; exit 1");
    let fixture = |config| cli_fixture(&dirs, config, &peer);
    let started = dirs.second.join("started");
    let private = |output: String| {
        for value in [
            dirs.root.to_str().unwrap(),
            "FIXTURE_ENTRY",
            "CREDENTIAL_NAME",
        ] {
            assert!(!output.contains(value), "{output}");
        }
    };

    let off = fixture(codex).access().unwrap();
    assert_eq!(off.files.access, Access::Off);
    assert_eq!(off.web_search.access, Access::Off);
    assert_eq!(
        off.history.provider_stored,
        HistorySupport::NeedsPersistence
    );
    assert_eq!(off.history.caller_roles, [Role::User]);

    let mut granted = fixture(codex);
    let policy = &mut cli(&mut granted).policy;
    policy.allow_persistence = true;
    policy.allowed_tools = ["read_text_file", "read_media_file", "web_search"]
        .map(str::to_owned)
        .into();
    let ConnectorConfig::Codex(config) = &mut granted.config else {
        unreachable!()
    };
    let extra = dirs.root.join("extra folder");
    fs::create_dir(&extra).unwrap();
    // Keep the login outside every granted folder.
    config.filesystem = Some(CodexFilesystem {
        command: peer.clone(),
        extra_folders: vec![extra],
    });
    let access = granted.access().unwrap();
    assert_eq!(access.files.access, Access::ReadOnly);
    assert_eq!(access.files.enforced_by, Enforcer::ToolServer);
    assert_eq!(access.readable_folders, Some(2));
    assert_eq!(access.web_search.access, Access::CachedSearch);
    assert_eq!(access.commands.access, Access::Off);
    assert_eq!(access.history.process_reload, HistorySupport::Permitted);
    assert_eq!(
        access.history.application_restart,
        HistorySupport::Unavailable
    );
    private(format!("{access:?}"));

    for (config, delegated) in [
        (
            crate::testing::claude as fn(CliConfig) -> ConnectorConfig,
            false,
        ),
        (managed, true),
        (ConnectorConfig::Qwen, true),
        (ConnectorConfig::QwenHeadless, false),
    ] {
        let profile = fixture(config);
        let access = profile.access().unwrap();
        for limit in [
            access.files,
            access.commands,
            access.web_search,
            access.hooks,
        ] {
            assert_eq!(
                limit.access == Access::ProviderDecides,
                delegated,
                "{access:?}"
            );
            if delegated {
                assert_eq!(limit.control, AccessControl::Provider);
                assert_eq!(limit.checked, AccessCheck::Never);
            }
        }
        assert_eq!(access.readable_folders, (!delegated).then_some(0));
        let retention = if matches!(profile.config, ConnectorConfig::Qwen(_)) {
            HistorySupport::NeedsPersistence
        } else {
            HistorySupport::Unavailable
        };
        assert_eq!(access.history.provider_stored, retention);
        private(format!("{access:?}"));
    }
    assert!(!started.exists());

    let mut chat = ollama(false, closed_endpoint());
    let ConnectorConfig::Ollama(config) = &mut chat.config else {
        unreachable!()
    };
    config.credential = Some(CredentialRef("CREDENTIAL_NAME".into()));
    let access = chat.access().unwrap();
    assert_eq!(access.inference, InferenceDestination::Endpoint);
    assert_eq!(access.history.caller_roles.len(), 3);
    private(format!(
        "{:?}",
        Client::new().capabilities(&chat, None).await.unwrap()
    ));
    let local_only = ollama(true, closed_endpoint()).access().unwrap();
    assert_eq!(local_only.inference, InferenceDestination::LocalEndpoint);
    assert_eq!(local_only.approvals, ApprovalHandling::Inapplicable);

    let report = Client::new()
        .capabilities(&fixture(codex), None)
        .await
        .unwrap();
    private(format!("{report:?}"));
    let mut missing = fixture(codex);
    cli(&mut missing).workspace = Path::new("/nonexistent").into();
    assert_eq!(missing.access(), Err(Error::InvalidProfile));
    assert_eq!(
        Client::new().capabilities(&missing, None).await.err(),
        Some(Error::InvalidProfile)
    );
    assert_eq!(
        Client::new()
            .capabilities(&fixture(codex), Some(" "))
            .await
            .err(),
        Some(Error::InvalidRequest)
    );
}

#[tokio::test]
async fn claude_inspection_reads_levels_and_skips_managed_launches() {
    let dirs = FixtureDirs::new();
    let control = json!({"type":"control_response","response":{"subtype":"success",
        "request_id":"models","response":{"models":[
            {"value":"default","resolvedModel":"claude-sonnet-4-6","supportedEffortLevels":["max"]},
            {"value":"sonnet","resolvedModel":"claude-sonnet-4-6","supportedEffortLevels":["max"]},
            {"value":"plain"}]}}});
    let script = format!(
        r#"
        case "$1" in
            --version) cat version; exit ;;
            auth) printf '{{"loggedIn":true}}\n'; exit ;;
        esac
        printf 'launched\n' >> launches
        IFS= read -r line || exit 1
        printf '%s\n' "$line" >> received
        printf '%s\n' '{control}'
        cat >> received
    "#
    );
    let peer = executable(&dirs, &script);
    let version = |value: &str| {
        fs::write(
            dirs.second.join("version"),
            format!("{value} (Claude Code)\n"),
        )
        .unwrap();
    };
    version("2.1.334");
    let client = Client::new();
    let profile = cli_fixture(&dirs, crate::testing::claude, &peer);
    let report = client
        .capabilities(&profile, Some("claude-sonnet-4-6"))
        .await
        .unwrap();
    assert_eq!(report.model, "claude-sonnet-4-6");
    assert_eq!(report.support(&schema_shape()), Ok(Support::Verified));
    assert_eq!(
        report.reasoning,
        crate::ModelReasoning::Claude {
            supported: vec![crate::ClaudeReasoningEffort::Max]
        }
    );
    let received = fs::read_to_string(dirs.second.join("received")).unwrap();
    assert_eq!(received.lines().count(), 1, "{received}");
    let report = client.capabilities(&profile, Some("plain")).await.unwrap();
    assert_eq!(report.reasoning, crate::ModelReasoning::Unreported);
    assert!(matches!(
        report.support(&schema_shape()),
        Ok(Support::Unknown(UnknownReason::Unqualified(_)))
    ));

    // A later version within the qualified major version keeps the qualification.
    version("2.4.0");
    let report = client
        .capabilities(&profile, Some("claude-sonnet-4-6"))
        .await
        .unwrap();
    assert_eq!(report.support(&schema_shape()), Ok(Support::Verified));
    assert!(
        report
            .conditions
            .contains(&SubmissionCondition::MentionNeedsVersionFrom("2.1.334"))
    );

    for unqualified in ["2.1.333", "3.0.0"] {
        version(unqualified);
        let report = client
            .capabilities(&profile, Some("claude-sonnet-4-6"))
            .await
            .unwrap();
        assert_eq!(report.support(&text_shape()), Ok(Support::Baseline));
        assert!(
            matches!(
                report.support(&schema_shape()),
                Ok(Support::Unknown(UnknownReason::Unqualified(_)))
            ),
            "{unqualified}"
        );
    }

    fs::remove_file(dirs.second.join("launches")).unwrap();
    let report = client
        .capabilities(&cli_fixture(&dirs, managed, &peer), None)
        .await
        .unwrap();
    assert_eq!(report.check.tools, StageStatus::Unknown);
    assert_eq!(report.support(&text_shape()), Ok(Support::Baseline));
    assert_eq!(report.reasoning, crate::ModelReasoning::Unreported);
    assert!(!dirs.second.join("launches").exists());
}

/// Records each process of a scripted peer, so a test can check its cleanup.
fn record_peer(dirs: &FixtureDirs, profile: &mut Profile, script: &str) {
    crate::testing::record_live_processes(dirs, cli(profile));
    // The recorder replaces the usual fixture path, so the peer needs its own.
    let path = dirs.root.join("recorded peer");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}")).unwrap();
    fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    cli(profile)
        .environment
        .insert("ALT_AI_TEST_EXECUTABLE".into(), path.into());
}

#[tokio::test]
async fn qwen_inspection_checks_the_session_and_sends_no_prompt() {
    let dirs = FixtureDirs::new();
    let script = r#"
        IFS= read -r line
        printf '%s\n' "$line" > received
        printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentInfo":{"version":"0.29.4"},"agentCapabilities":{"promptCapabilities":{"image":true}}}}'
        IFS= read -r line
        printf '%s\n' "$line" >> received
        cat session
        cat >> received
    "#;
    let mut profile = cli_fixture(&dirs, ConnectorConfig::Qwen, &executable(&dirs, script));
    let session = |mode: &str, current: &str, available: &[&str]| {
        let available: Vec<_> = available.iter().map(|id| json!({"modelId":id})).collect();
        fs::write(
            dirs.second.join("session"),
            format!(
                "{}\n",
                json!({"jsonrpc":"2.0","id":2,"result":{"sessionId":"session",
                    "modes":{"currentModeId":mode},
                    "models":{"currentModelId":current,"availableModels":available}}})
            ),
        )
        .unwrap();
    };
    let client = Client::new();
    for (mode, current, available, expected) in [
        (
            "default",
            "fixture-model(openai-responses)",
            &["fixture-model(openai-responses)", "fixture-model-2"][..],
            StageStatus::Passed,
        ),
        (
            "default",
            "fixture-model",
            &["fixture-model(openai)", "fixture-model(openai-responses)"],
            StageStatus::Unknown,
        ),
        ("default", "other", &[], StageStatus::Failed),
        ("auto", "fixture-model", &[], StageStatus::Unknown),
    ] {
        session(mode, current, available);
        let report = client.capabilities(&profile, None).await.unwrap();
        assert_eq!(report.check.transport, StageStatus::Passed);
        assert_eq!(report.check.model, expected, "{current}");
        assert_eq!(report.check.provider_version.as_deref(), Some("0.29.4"));
        let declared = report.image_input.unwrap();
        assert!(declared.supported);
        assert_eq!(declared.source, DeclarationSource::Agent);
        assert_eq!(
            report.support(&parts(vec![image("image/png")])),
            Ok(NO_PATH)
        );
        assert_eq!(report.support(&text_shape()), Ok(Support::Baseline));
        let received = fs::read_to_string(dirs.second.join("received")).unwrap();
        assert_eq!(received.lines().count(), 2, "{received}");
        assert!(!received.contains("session/prompt"));
    }

    // A session that never opens keeps the version already observed.
    fs::remove_file(dirs.second.join("session")).unwrap();
    let stalled = script.replace("cat session", "sleep 30");
    record_peer(&dirs, &mut profile, &stalled);
    profile.limits.startup = Duration::from_secs(2);
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(report.check.provider_version.as_deref(), Some("0.29.4"));
    assert_eq!(report.check.transport, StageStatus::Passed);
    assert_eq!(report.check.model, StageStatus::Unknown);
    crate::testing::assert_live_process_groups_cleaned(&dirs);
}

#[tokio::test]
async fn headless_text_needs_the_literal_build() {
    let dirs = FixtureDirs::new();
    let script = r#"
        if [ "$1" = --version ]; then cat version; exit; fi
        cat > received
    "#;
    let mut profile = cli_fixture(
        &dirs,
        ConnectorConfig::QwenHeadless,
        &executable(&dirs, script),
    );
    profile.model = "qwen3.6:35b-a3b".into();
    fs::write(dirs.second.join("version"), "0.29.4\n").unwrap();
    let client = Client::new();
    let (support, submitted) = compare(&client, &profile, &text_shape()).await;
    assert_eq!(
        support,
        Ok(Support::Unsupported(UnsupportedReason::ProviderVersion))
    );
    assert!(
        submitted
            .unwrap()
            .diagnostics
            .contains(&Diagnostic::ToolUnavailable)
    );
    assert!(!dirs.second.join("received").exists());

    fs::write(dirs.second.join("version"), "0.28.4-alt-ai-literal.1\n").unwrap();
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(report.check.model, StageStatus::Unknown);
    assert_eq!(report.support(&text_shape()), Ok(Support::Baseline));
    assert_eq!(report.support(&schema_shape()), Ok(Support::Verified));
}

#[tokio::test]
async fn broken_or_dropped_cli_inspections_report_unknown_and_exit() {
    for (reply, login, dropped) in [
        ("printf 'not json\\n'", true, false),
        ("head -c 300000 /dev/zero | tr '\\0' x", true, false),
        ("printf 'not json\\n'", false, false),
        ("touch stalled; sleep 60", true, true),
    ] {
        for config in [
            crate::testing::claude as fn(CliConfig) -> ConnectorConfig,
            ConnectorConfig::Qwen,
        ] {
            let dirs = FixtureDirs::new();
            let script = format!(
                r#"
                case "$1" in
                    --version) printf '2.1.334 (Claude Code)\n'; exit ;;
                    auth) printf '{{"loggedIn":{login}}}\n'; exit {} ;;
                esac
                IFS= read -r line
                {reply}
            "#,
                u8::from(!login)
            );
            let mut profile = cli_fixture(&dirs, config, &executable(&dirs, "exit 1"));
            profile.model = "claude-sonnet-4-6".into();
            profile.limits.record_bytes = 65536;
            record_peer(&dirs, &mut profile, &script);
            let client = Client::new();
            if dropped {
                let inspection = client.capabilities(&profile, None);
                let stalled = async {
                    while !dirs.second.join("stalled").exists() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                };
                tokio::select! {
                    report = inspection => panic!("{report:?}"),
                    () = stalled => {}
                }
                // Dropping the inspection leaves cleanup to the transport.
                tokio::time::sleep(Duration::from_secs(1)).await;
            } else {
                let report = client.capabilities(&profile, None).await.unwrap();
                assert_ne!(report.check.model, StageStatus::Passed);
                assert_eq!(report.image_input, None);
                assert_eq!(report.reasoning, crate::ModelReasoning::Unreported);
                if profile.config.connector() == ConnectorId::ClaudePrint {
                    let expected = if login {
                        StageStatus::Passed
                    } else {
                        StageStatus::Failed
                    };
                    assert_eq!(report.check.authentication, expected);
                    let support = report.support(&schema_shape()).unwrap();
                    assert_eq!(support == Support::Verified, login, "{support:?}");
                } else {
                    assert_eq!(report.check.transport, StageStatus::Failed);
                }
            }
            crate::testing::assert_live_process_groups_cleaned(&dirs);
        }
    }
}
