//! Claude Code print mode over stdio.

use super::cli::{ProfileRules, join_prompt, overlaps_login, resolve_cli, restrict_cli};
use crate::{
    Capability, CheckReport, ClaudeConfig, ClaudeOptions, ClaudeReasoningEffort, ConnectorId,
    Diagnostic, Error, FinalStatus, ModelInfo, ModelReasoning, OutputMode, ProviderOptions,
    Request, StageStatus, SubmissionCondition, ToolStatus, UnsupportedReason,
    connector::cli::{ProvenTools, Version, check_tools, qualifies, tool_stage},
    connector::cli::{account_prompt, joined_prompt, prompt_start},
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, Inspection,
        SessionSetup, Task, Turn,
    },
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode, TurnShape},
    transport::{CliPipe, ProcessLaunch, probe},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    ffi::OsString,
    time::Duration,
};

pub(crate) struct Claude;

// No tool has an independently verified pre-dispatch policy.
const PROVEN_TOOLS: &ProvenTools = &[];
const ENV: &[(&str, &str)] = &[("DISABLE_AUTOUPDATER", "1")];
const STRUCTURED_TOOL: &str = "StructuredOutput";
const SCHEMA_FLOOR: &str = "2.1.334";
const SCHEMA_MODEL: &str = "claude-sonnet-4-6";
const LITERAL_MENTION_FLOOR: &str = "2.1.334";
const DISABLE_FILE_MENTIONS: &str = "CLAUDE_CODE_DISABLE_FILE_MENTIONS";

fn environment() -> Vec<(OsString, OsString)> {
    ENV.iter()
        .map(|&(key, value)| (key.into(), value.into()))
        .collect()
}

fn arguments(
    model: &str,
    config: &ClaudeConfig,
    settings: &Value,
    request: &Request,
    input_format: &str,
) -> Vec<OsString> {
    let tools = config
        .cli
        .policy
        .allowed_tools
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(",");
    let settings = settings.to_string();
    let schema = match &request.output {
        OutputMode::Text => None,
        OutputMode::JsonSchema(schema) => Some(schema.to_string()),
    };
    // One token keeps a model ID that starts with `-` from parsing as a flag.
    let model_arg = format!("--model={model}");
    let mut arguments = vec![
        "--print",
        "--verbose",
        "--input-format",
        input_format,
        "--output-format",
        "stream-json",
    ];
    if let Some(schema) = &schema {
        arguments.extend(["--json-schema", schema.as_str()]);
    } else {
        arguments.push("--include-partial-messages");
    }
    arguments.extend([
        "--no-session-persistence",
        "--safe-mode",
        "--restricted",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--permission-mode",
        "dontAsk",
        "--permission-prompts",
        "none",
    ]);
    if config.prompt_commands {
        arguments.retain(|argument| *argument != "--disable-slash-commands");
    }
    // Without `--tools`, managed policy chooses the inventory.
    if !config.managed_tools {
        arguments.extend(["--tools", &tools]);
    }
    arguments.extend([model_arg.as_str(), "--settings", &settings]);
    if let ProviderOptions::Claude(ClaudeOptions {
        reasoning_effort: Some(effort),
        ..
    }) = &request.options
    {
        let effort = match effort {
            ClaudeReasoningEffort::Off => None,
            ClaudeReasoningEffort::Low => Some("low"),
            ClaudeReasoningEffort::Medium => Some("medium"),
            ClaudeReasoningEffort::High => Some("high"),
            ClaudeReasoningEffort::ExtraHigh => Some("xhigh"),
            ClaudeReasoningEffort::Max => Some("max"),
        };
        if let Some(effort) = effort {
            arguments.extend(["--effort", effort]);
        }
    }
    arguments.into_iter().map(Into::into).collect()
}

fn no_path(shape: &TurnShape) -> bool {
    shape.in_session() || shape.has_images()
}

/// Limits that hold for any observed version.
pub(super) fn restriction(config: &ClaudeConfig, shape: &TurnShape) -> Option<UnsupportedReason> {
    if no_path(shape) {
        Some(UnsupportedReason::NoConnectorPath)
    } else if !config.cli.policy.allowed_tools.is_empty()
        || (shape.schema && !schema_profile(config))
    {
        Some(UnsupportedReason::ProfilePolicy)
    } else {
        None
    }
}

pub(super) fn conditions(config: &ClaudeConfig) -> Vec<SubmissionCondition> {
    use SubmissionCondition::*;
    let mut rules = vec![SchemaCompiles, SchemaArgumentBytes, NonblankPrompt];
    if !config.prompt_commands {
        rules.push(NoLeadingSlash);
        rules.push(if config.managed_tools {
            NoMentions
        } else {
            MentionNeedsVersionFrom(LITERAL_MENTION_FLOOR)
        });
    }
    rules
}

fn schema_profile(config: &ClaudeConfig) -> bool {
    !config.managed_tools && !config.prompt_commands && config.cli.policy.allowed_tools.is_empty()
}

fn config(profile: &ResolvedProfile) -> &ClaudeConfig {
    let crate::ConnectorConfig::Claude(config) = &profile.profile.config else {
        unreachable!("runtime selected the Claude connector");
    };
    config
}

async fn version(profile: &ResolvedProfile) -> Option<(String, Version)> {
    let (status, output) = tokio::time::timeout(
        profile.profile.limits.startup / 2,
        probe(launch(profile, &environment()), &["--version".into()]),
    )
    .await
    .ok()?
    .ok()?;
    let text = std::str::from_utf8(&output).ok()?.trim();
    let number = text.strip_suffix(" (Claude Code)").unwrap_or(text);
    let version = Version::parse(number)?;
    status.success().then(|| (number.to_owned(), version))
}

async fn authentication(profile: &ResolvedProfile) -> StageStatus {
    let Ok((exit, bytes)) = probe(
        launch(profile, &environment()),
        &["auth".into(), "status".into()],
    )
    .await
    else {
        return StageStatus::Unknown;
    };
    match serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|data| data["loggedIn"].as_bool())
    {
        Some(true) if exit.success() => StageStatus::Passed,
        Some(false) if exit.code() == Some(1) => StageStatus::Failed,
        _ => StageStatus::Unknown,
    }
}

impl Connector for Claude {
    fn id(&self) -> ConnectorId {
        ConnectorId::ClaudePrint
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(check_profile(profile, PROVEN_TOOLS))
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            admit_tools(&turn.profile, PROVEN_TOOLS).await?;
            if !turn
                .profile
                .policy()
                .expect("CLI policy")
                .allowed_tools
                .is_empty()
            {
                // Version eligibility does not establish the effective managed settings.
                return Err(Diagnostic::ToolUnavailable);
            }
            open_print(
                turn,
                &json!({"permissions":{"blockReadsOutsideWorkingDirectories":true}}),
            )
            .await
        })
    }

    fn session(&self, _: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }

    fn inspect<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, Inspection> {
        Box::pin(async move {
            let started = std::time::Instant::now();
            let limits = &profile.profile.limits;
            let checked = check_profile(profile, PROVEN_TOOLS).await;
            let mut reasoning = ModelReasoning::Unreported;
            // A managed launch could run hooks, so leave its levels unreported.
            if checked.report.transport == StageStatus::Passed && !config(profile).managed_tools {
                let left = limits.startup.saturating_sub(started.elapsed());
                let cleanup = (left / 8).min(limits.cleanup.default / 2);
                if let Some(entries) = model_entries(profile, left * 3 / 4, cleanup).await {
                    reasoning = reasoning_for(&entries, &profile.profile.model);
                }
            }
            Inspection {
                checked,
                reasoning,
                ..Inspection::default()
            }
        })
    }

    fn models<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(list_models(profile))
    }
}

async fn list_models(profile: &ResolvedProfile) -> Result<Vec<ModelInfo>, Error> {
    let limits = &profile.profile.limits;
    model_entries(profile, limits.startup * 3 / 4, limits.cleanup.default / 2)
        .await
        .map(|entries| claude_models(&entries))
        .ok_or(Error::ModelListUnavailable)
}

/// Reads the model entries from the stream-json `initialize` control response.
/// Sends no prompt.
async fn model_entries(
    profile: &ResolvedProfile,
    budget: Duration,
    cleanup: Duration,
) -> Option<Vec<Value>> {
    let settings = json!({"permissions":{"blockReadsOutsideWorkingDirectories":true}});
    let args = arguments(
        &profile.profile.model,
        config(profile),
        &settings,
        &Request::text(""),
        "stream-json",
    );
    let mut pipe = CliPipe::spawn(launch(profile, &environment()), &args).ok()?;
    pipe.queue_prompt(
        b"{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\"}}\n"
            .to_vec(),
    );
    let listed = tokio::time::timeout(budget, async {
        while let Ok(Some(line)) = pipe.next().await {
            let Ok(record) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            let response = &record["response"];
            if record["type"] == "control_response" && response["request_id"] == "models" {
                return (response["subtype"] == "success")
                    .then(|| response["response"]["models"].as_array().cloned())
                    .flatten();
            }
        }
        None
    })
    .await
    .ok()
    .flatten();
    let _ = pipe.shutdown(cleanup).await;
    listed
}

/// Levels for a picker value or the full ID it resolves to.
fn reasoning_for(entries: &[Value], model: &str) -> ModelReasoning {
    entries
        .iter()
        .find(|entry| entry["value"] == model)
        .or_else(|| entries.iter().find(|entry| entry["resolvedModel"] == model))
        .filter(|entry| entry["supportedEffortLevels"].is_array())
        .map_or(ModelReasoning::Unreported, |entry| ModelReasoning::Claude {
            supported: effort_levels(entry),
        })
}

fn effort_levels(entry: &Value) -> Vec<ClaudeReasoningEffort> {
    entry["supportedEffortLevels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|level| {
            Some(match level.as_str()? {
                "low" => ClaudeReasoningEffort::Low,
                "medium" => ClaudeReasoningEffort::Medium,
                "high" => ClaudeReasoningEffort::High,
                "xhigh" => ClaudeReasoningEffort::ExtraHigh,
                "max" => ClaudeReasoningEffort::Max,
                _ => return None,
            })
        })
        .collect()
}

fn claude_models(entries: &[Value]) -> Vec<ModelInfo> {
    entries
        .iter()
        .filter_map(|entry| {
            // `default` is a picker entry, not a `--model` value; its target is listed too.
            let model = entry["value"]
                .as_str()
                .filter(|value| !value.is_empty() && *value != "default")?;
            Some(ModelInfo {
                model: model.to_owned(),
                display_name: entry["displayName"].as_str().map(str::to_owned),
                reasoning: ModelReasoning::Claude {
                    supported: effort_levels(entry),
                },
            })
        })
        .collect()
}

async fn check_profile(profile: &ResolvedProfile, proven: &ProvenTools) -> ConnectorCheck {
    let started = std::time::Instant::now();
    let version = version(profile).await;
    let mut report = CheckReport {
        transport: if version.is_some() {
            StageStatus::Passed
        } else {
            StageStatus::Failed
        },
        // Managed tools are live, but their policy can't be proven before dispatch.
        // A nonempty `allowed_tools` is always withheld, so it falls through to `Failed`.
        tools: if config(profile).managed_tools
            && profile
                .policy()
                .expect("CLI policy")
                .allowed_tools
                .is_empty()
        {
            StageStatus::Unknown
        } else {
            tool_stage(
                profile.policy().expect("CLI policy"),
                version.as_ref().map(|(_, version)| *version),
                proven,
            )
        },
        provider_version: version.map(|(number, _)| number),
        ..CheckReport::default()
    };
    if report.transport == StageStatus::Passed {
        // Finish before the caller's startup timeout so a stalled probe keeps the report.
        let budget = profile
            .profile
            .limits
            .startup
            .saturating_sub(started.elapsed())
            / 2;
        report.authentication = tokio::time::timeout(budget, authentication(profile))
            .await
            .unwrap_or(StageStatus::Unknown);
    }
    let evidence = if let Some(version) = report
        .provider_version
        .as_deref()
        .filter(|version| qualifies(version, SCHEMA_FLOOR))
        && report.authentication == StageStatus::Passed
        && profile.profile.model == SCHEMA_MODEL
        && schema_profile(config(profile))
    {
        vec![CapabilityEvidence::verified(
            profile,
            version,
            Mode::OneShot,
            &[Capability::StructuredOutput],
        )]
    } else {
        Vec::new()
    };
    ConnectorCheck { report, evidence }
}

async fn admit_tools(profile: &ResolvedProfile, proven: &ProvenTools) -> Result<(), Diagnostic> {
    let policy = profile.policy().expect("CLI policy");
    match tool_stage(policy, None, proven) {
        StageStatus::Inapplicable => Ok(()),
        StageStatus::Failed => Err(Diagnostic::ToolUnavailable),
        _ => {
            let version = version(profile).await.map(|(_, version)| version);
            check_tools(policy, version, proven)
        }
    }
}

async fn open_print(turn: Turn, settings: &Value) -> Result<Box<dyn Exchange>, Diagnostic> {
    let limits = &turn.profile.profile.limits;
    let config = config(&turn.profile);
    if no_path(&turn.shape)
        || (turn.shape.schema
            && (!schema_profile(config)
                || (!turn.profile.allow_unqualified_one_shot && turn.model != SCHEMA_MODEL)))
    {
        return Err(Diagnostic::TransportFailed);
    }
    let prompt = prompt(config, &turn.request, limits.request_bytes)
        .map_err(|_| Diagnostic::TransportFailed)?;
    let mut environment = turn_environment(&turn.request);
    let literal_mentions = !config.managed_tools && prompt.contains('@');
    let schema = matches!(turn.request.output, OutputMode::JsonSchema(_));
    if schema || literal_mentions {
        let observed = version(&turn.profile).await.map(|(raw, _)| raw);
        let observed = observed.as_deref();
        if literal_mentions {
            if !observed.is_some_and(|raw| qualifies(raw, LITERAL_MENTION_FLOOR)) {
                return Err(Diagnostic::ToolUnavailable);
            }
            environment.push((DISABLE_FILE_MENTIONS.into(), "1".into()));
        }
        if schema
            && !turn.profile.allow_unqualified_one_shot
            && !observed.is_some_and(|raw| qualifies(raw, SCHEMA_FLOOR))
        {
            return Err(Diagnostic::CapabilityUnverified);
        }
    }
    let cleanup = limits
        .cleanup
        .choose(turn.request.limits.cleanup)
        .map_err(|_| Diagnostic::TransportFailed)?
        * 3
        / 4;
    let pipe = CliPipe::spawn(
        launch(&turn.profile, &environment),
        &arguments(&turn.model, config, settings, &turn.request, "text"),
    )
    .map_err(|_| Diagnostic::TransportFailed)?;
    Ok(Box::new(ClaudeExchange::new(pipe, turn, prompt, cleanup)))
}

fn turn_environment(request: &Request) -> Vec<(OsString, OsString)> {
    let mut env = environment();
    if matches!(
        request.options,
        ProviderOptions::Claude(ClaudeOptions {
            reasoning_effort: Some(ClaudeReasoningEffort::Off),
        })
    ) {
        env.push(("MAX_THINKING_TOKENS".into(), "0".into()));
    }
    env
}

struct ClaudeExchange {
    pipe: CliPipe,
    prompt: Option<Vec<u8>>,
    cleanup: Duration,
    operation_id: u64,
    session: Option<String>,
    streamed_text: bool,
    stopping: bool,
    ended: bool,
    terminal: Option<(FinalStatus, Option<Diagnostic>)>,
    schema: bool,
    schema_tool_succeeded: bool,
    records: VecDeque<ConnectorEvent>,
    allowed_tools: BTreeSet<String>,
    registered_tools: BTreeSet<String>,
    calls: HashMap<String, ToolCall>,
    violation: bool,
    /// Claude's managed policy chooses the registered inventory.
    managed: bool,
    slash_prompt: bool,
    unavailable_command: Option<String>,
}

const MAX_TOOL_CALLS: usize = 4096;
const MAX_TOOL_FIELD_BYTES: usize = 256;

struct ToolCall {
    name: Option<String>,
    state: CallState,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CallState {
    Proposed,
    Running,
    ErrorResult,
    Finished,
    Denied,
}

fn tool_field(field: &Value) -> Option<&str> {
    field
        .as_str()
        .filter(|value| !value.is_empty() && value.len() <= MAX_TOOL_FIELD_BYTES)
}

fn unavailable_tool(block: &Value) -> Option<(&str, &str)> {
    if block["is_error"].as_bool() != Some(true) {
        return None;
    }
    let message = block["content"]
        .as_str()?
        .strip_prefix("<tool_use_error>")?
        .strip_suffix("</tool_use_error>")?;
    let name = message.strip_prefix("Error: No such tool available: ")?;
    (!name.is_empty()).then_some((message, name))
}

impl ClaudeExchange {
    fn new(pipe: CliPipe, turn: Turn, prompt: String, cleanup: Duration) -> Self {
        let config = config(&turn.profile);
        let slash_prompt = config.prompt_commands && prompt_start(&prompt).starts_with('/');
        let schema = matches!(turn.request.output, OutputMode::JsonSchema(_));
        let mut allowed_tools = config.cli.policy.allowed_tools.clone();
        if schema {
            allowed_tools.insert(STRUCTURED_TOOL.to_owned());
        }
        Self {
            pipe,
            prompt: Some(prompt.into_bytes()),
            cleanup,
            operation_id: turn.operation_id,
            session: None,
            streamed_text: false,
            stopping: false,
            ended: false,
            terminal: None,
            schema,
            schema_tool_succeeded: false,
            records: Default::default(),
            allowed_tools,
            registered_tools: BTreeSet::new(),
            calls: HashMap::new(),
            violation: false,
            managed: config.managed_tools,
            slash_prompt,
            unavailable_command: None,
        }
    }

    fn push(&mut self, kind: ConnectorEventKind) {
        self.records.push_back(ConnectorEvent { bytes: 0, kind });
    }

    fn proposal(&mut self, block: &Value) -> ConnectorEventKind {
        let (Some(id), Some(name)) = (tool_field(&block["id"]), tool_field(&block["name"])) else {
            return ConnectorEventKind::Violation;
        };
        if let Some(call) = self.calls.get(id) {
            return if call.name.as_deref() == Some(name) {
                ConnectorEventKind::Other
            } else {
                ConnectorEventKind::Violation
            };
        }
        if self.calls.len() >= MAX_TOOL_CALLS {
            return ConnectorEventKind::Violation;
        }
        self.calls.insert(
            id.to_owned(),
            ToolCall {
                name: Some(name.to_owned()),
                state: CallState::Proposed,
            },
        );
        if self.registered_tools.contains(name) {
            ConnectorEventKind::Tool {
                name: name.to_owned(),
                status: ToolStatus::Started,
            }
        } else {
            ConnectorEventKind::Other
        }
    }

    fn denial(&mut self, id: &Value, reported_name: Option<&str>) -> ConnectorEventKind {
        let Some(id) = tool_field(id) else {
            return ConnectorEventKind::Violation;
        };
        if let Some(call) = self.calls.get_mut(id) {
            if call
                .name
                .as_deref()
                .zip(reported_name)
                .is_some_and(|(expected, actual)| expected != actual)
            {
                return ConnectorEventKind::Violation;
            }
            return match call.state {
                CallState::Proposed | CallState::ErrorResult => {
                    call.state = CallState::Denied;
                    ConnectorEventKind::Denied {
                        tool: call
                            .name
                            .as_ref()
                            .filter(|name| self.registered_tools.contains(*name))
                            .cloned(),
                    }
                }
                CallState::Denied => {
                    if call.name.is_none() {
                        call.name = reported_name.map(str::to_owned);
                    }
                    ConnectorEventKind::Other
                }
                CallState::Running | CallState::Finished => ConnectorEventKind::Violation,
            };
        }
        if self.calls.len() >= MAX_TOOL_CALLS {
            return ConnectorEventKind::Violation;
        }
        self.calls.insert(
            id.to_owned(),
            ToolCall {
                name: reported_name.map(str::to_owned),
                state: CallState::Denied,
            },
        );
        ConnectorEventKind::Denied { tool: None }
    }

    fn reported_denial(&mut self, frame: &Value) -> ConnectorEventKind {
        let name = tool_field(&frame["tool_name"]);
        if frame.get("tool_name").is_some() && name.is_none() {
            return ConnectorEventKind::Violation;
        }
        self.denial(&frame["tool_use_id"], name)
    }

    fn tool_progress(&mut self, frame: &Value) -> ConnectorEventKind {
        let Some(call) = tool_field(&frame["tool_use_id"]).and_then(|id| self.calls.get_mut(id))
        else {
            return ConnectorEventKind::Violation;
        };
        let Some(name) = tool_field(&frame["tool_name"]) else {
            return ConnectorEventKind::Violation;
        };
        if call.name.as_deref() != Some(name)
            || !self.registered_tools.contains(name)
            || !matches!(call.state, CallState::Proposed | CallState::Running)
        {
            return ConnectorEventKind::Violation;
        }
        call.state = CallState::Running;
        ConnectorEventKind::Progress
    }

    fn execution(&mut self, block: &Value) -> ConnectorEventKind {
        let Some(call) = tool_field(&block["tool_use_id"]).and_then(|id| self.calls.get_mut(id))
        else {
            return ConnectorEventKind::Violation;
        };
        let Some(name) = call
            .name
            .as_ref()
            .filter(|name| self.registered_tools.contains(*name))
        else {
            return ConnectorEventKind::Violation;
        };
        if !matches!(call.state, CallState::Proposed | CallState::Running)
            || block
                .get("is_error")
                .is_some_and(|field| !field.is_boolean())
        {
            return ConnectorEventKind::Violation;
        }
        let is_error = block["is_error"].as_bool();
        if is_error == Some(true) && call.state == CallState::Proposed {
            // An error may precede a definitive denial in the terminal summary.
            // A correlated progress record establishes that execution began.
            call.state = CallState::ErrorResult;
            return ConnectorEventKind::Other;
        }
        call.state = CallState::Finished;
        if self.schema && name == STRUCTURED_TOOL && is_error != Some(true) {
            self.schema_tool_succeeded = true;
        }
        ConnectorEventKind::Tool {
            name: name.clone(),
            status: ToolStatus::Finished {
                succeeded: is_error.map(|error| !error),
            },
        }
    }

    fn tool_results(&mut self, blocks: &[Value], summary: &Value) -> ConnectorEventKind {
        // The frame-level copy names one message even when results are batched.
        let summary_matches = blocks.iter().any(|block| {
            block["type"] == "tool_result"
                && unavailable_tool(block).is_some_and(|(message, _)| summary == message)
        });
        let mut violation = false;
        for block in blocks.iter().filter(|block| block["type"] == "tool_result") {
            let kind = match unavailable_tool(block) {
                Some((_, name))
                    if summary_matches
                        && name.len() <= MAX_TOOL_FIELD_BYTES
                        && !self.registered_tools.contains(name) =>
                {
                    self.denial(&block["tool_use_id"], Some(name))
                }
                _ => self.execution(block),
            };
            if matches!(kind, ConnectorEventKind::Violation) {
                violation = true;
            } else if !matches!(kind, ConnectorEventKind::Other) {
                self.push(kind);
            }
        }
        if violation {
            ConnectorEventKind::Violation
        } else {
            ConnectorEventKind::Other
        }
    }

    fn decode(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let kind = frame["type"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
        if kind == "system" && frame["subtype"] == "init" {
            if self.session.is_some() || self.terminal.is_some() {
                return Err(Diagnostic::InvalidTerminal);
            }
            let required = |field: &str| {
                frame[field]
                    .as_str()
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .ok_or(Diagnostic::InvalidTerminal)
            };
            self.session = Some(required("session_id")?);
            let model = required("model")?;
            let Some(tools) = frame["tools"].as_array() else {
                return Ok(ConnectorEventKind::Violation);
            };
            if frame["mcp_servers"]
                .as_array()
                .is_none_or(|items| !items.is_empty())
                || !frame["parent_tool_use_id"].is_null()
            {
                return Ok(ConnectorEventKind::Violation);
            }
            for name in tools {
                let Some(name) = tool_field(name)
                    .filter(|name| self.managed || self.allowed_tools.contains(*name))
                else {
                    return Ok(ConnectorEventKind::Violation);
                };
                self.registered_tools.insert(name.to_owned());
            }
            if self.schema && !self.registered_tools.contains(STRUCTURED_TOOL) {
                return Ok(ConnectorEventKind::Violation);
            }
            if self.managed {
                // Reconcile completion against the inventory Claude registered.
                self.allowed_tools = self.registered_tools.clone();
            }
            self.push(ConnectorEventKind::Model(model));
            return Ok(ConnectorEventKind::Accepted);
        }
        if self.managed
            && kind == "system"
            && matches!(
                frame["subtype"].as_str(),
                Some("hook_started" | "hook_progress" | "hook_response")
            )
            && frame["parent_tool_use_id"].is_null()
        {
            // Hook payloads can hold command output, so only their activity is reported.
            return Ok(ConnectorEventKind::Progress);
        }
        if !frame["parent_tool_use_id"].is_null()
            || (kind == "system"
                && matches!(
                    frame["subtype"].as_str(),
                    Some(
                        "task_started"
                            | "task_progress"
                            | "task_notification"
                            | "hook_started"
                            | "hook_progress"
                            | "hook_response"
                    )
                ))
        {
            return Ok(ConnectorEventKind::Violation);
        }
        let matches_session = self
            .session
            .as_deref()
            .is_some_and(|id| frame["session_id"] == id);
        if kind == "result" {
            if !matches_session || self.terminal.is_some() {
                return Err(Diagnostic::InvalidTerminal);
            }
            return self.result(frame);
        }
        let blocks = frame["message"]["content"].as_array();
        let event = &frame["event"];
        let tool_start = kind == "stream_event"
            && event["type"] == "content_block_start"
            && event["content_block"]["type"] == "tool_use";
        let tool_blocks = match kind {
            "assistant" => Some("tool_use"),
            "user" => Some("tool_result"),
            _ => None,
        }
        .is_some_and(|block_type| {
            blocks.is_some_and(|blocks| blocks.iter().any(|block| block["type"] == block_type))
        });
        let denial = kind == "system" && frame["subtype"] == "permission_denied";
        let tool_input = kind == "stream_event"
            && event["type"] == "content_block_delta"
            && event["delta"]["type"] == "input_json_delta";
        if (tool_start || tool_blocks || denial || tool_input || kind == "tool_progress")
            && (!matches_session || self.terminal.is_some())
        {
            return Ok(ConnectorEventKind::Violation);
        }
        if !matches_session {
            return Ok(ConnectorEventKind::Other);
        }
        if self.schema
            && self.terminal.is_none()
            && let Some(model) = crate::connector::cli::assistant_model(frame)
        {
            self.push(ConnectorEventKind::Model(model));
        }
        if self.slash_prompt
            && kind == "assistant"
            && frame["local_command_outcome"]["kind"] == "unavailable_headless"
        {
            let Some([block]) = blocks.map(Vec::as_slice) else {
                return Err(Diagnostic::InvalidTerminal);
            };
            if self.terminal.is_some()
                || self.unavailable_command.is_some()
                || block["type"] != "text"
            {
                return Err(Diagnostic::InvalidTerminal);
            }
            let message = block["text"]
                .as_str()
                .filter(|text| !text.is_empty())
                .ok_or(Diagnostic::InvalidTerminal)?;
            self.unavailable_command = Some(message.to_owned());
            return Ok(ConnectorEventKind::Progress);
        }
        if denial {
            return Ok(self.reported_denial(frame));
        }
        if kind == "tool_progress" {
            return Ok(self.tool_progress(frame));
        }
        if tool_start {
            return Ok(self.proposal(&event["content_block"]));
        }
        if let Some(blocks) = blocks {
            if kind == "user" {
                return Ok(self.tool_results(blocks, &frame["tool_use_result"]));
            }
            if kind == "assistant" {
                for block in blocks.iter().filter(|block| block["type"] == "tool_use") {
                    match self.proposal(block) {
                        ConnectorEventKind::Violation => return Ok(ConnectorEventKind::Violation),
                        ConnectorEventKind::Other => (),
                        record => self.push(record),
                    }
                }
            }
        }
        if kind != "stream_event" {
            return Ok(ConnectorEventKind::Other);
        }
        if event["type"] != "content_block_delta" {
            return Ok(ConnectorEventKind::Other);
        }
        let delta = &event["delta"];
        match delta["type"].as_str() {
            Some("text_delta" | "thinking_delta") if self.terminal.is_some() => {
                Err(Diagnostic::InvalidTerminal)
            }
            Some("text_delta") => {
                let text = delta["text"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
                self.streamed_text |= !text.is_empty();
                Ok(ConnectorEventKind::Text(text.to_owned()))
            }
            Some("thinking_delta") => Ok(ConnectorEventKind::Progress),
            _ => Ok(ConnectorEventKind::Other),
        }
    }

    fn result(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        if let Some(message) = self.unavailable_command.take() {
            if !self.streamed_text
                && self.calls.is_empty()
                && frame.get("terminal_reason").is_none()
                && frame["subtype"] == "success"
                && frame["is_error"] == false
                && frame["num_turns"].as_u64() == Some(0)
                && frame["duration_api_ms"].as_u64() == Some(0)
                && frame["permission_denials"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
                && frame["result"] == message
            {
                self.terminal = Some((
                    FinalStatus::Rejected,
                    Some(Diagnostic::PromptCommandUnavailable),
                ));
                return Ok(ConnectorEventKind::Progress);
            }
            return Err(Diagnostic::InvalidTerminal);
        }
        let is_error = frame["is_error"]
            .as_bool()
            .ok_or(Diagnostic::InvalidTerminal)?;
        let reason = frame["terminal_reason"]
            .as_str()
            .filter(|reason| !reason.is_empty())
            .ok_or(Diagnostic::InvalidTerminal)?;
        let status = match (is_error, reason) {
            // The entire prompt is the only frame sent to print mode.
            (false, "completed") if self.pipe.last_record_checkpoint() == 0 => {
                return Err(Diagnostic::TransportFailed);
            }
            (false, "completed") => (FinalStatus::Completed, None),
            (true, "aborted_streaming") if self.stopping => (FinalStatus::Cancelled, None),
            (true, "api_error") => match frame["api_error_status"].as_u64() {
                Some(429) => (FinalStatus::Failed, Some(Diagnostic::RateLimited)),
                Some(401 | 403) => (FinalStatus::Failed, Some(Diagnostic::AuthenticationFailed)),
                None if frame["stop_reason"] == "refusal" => (FinalStatus::Refused, None),
                _ => (FinalStatus::Failed, None),
            },
            (true, _) => (FinalStatus::Failed, None),
            _ => return Err(Diagnostic::InvalidTerminal),
        };
        self.terminal = Some(status);
        if let Some(denials) = frame.get("permission_denials") {
            let Some(denials) = denials.as_array() else {
                return Ok(ConnectorEventKind::Violation);
            };
            for denial in denials {
                match self.reported_denial(denial) {
                    ConnectorEventKind::Violation => return Ok(ConnectorEventKind::Violation),
                    ConnectorEventKind::Other => (),
                    record => self.push(record),
                }
            }
        }
        if status.0 == FinalStatus::Completed
            && self.calls.values().any(|call| {
                call.state == CallState::ErrorResult
                    || (matches!(call.state, CallState::Proposed | CallState::Running)
                        && call
                            .name
                            .as_ref()
                            .is_some_and(|name| self.allowed_tools.contains(name)))
            })
        {
            return Ok(ConnectorEventKind::Violation);
        }
        if status.0 == FinalStatus::Completed {
            if self.schema {
                if self.schema_tool_succeeded
                    && let Some(value) = frame.get("structured_output")
                {
                    self.push(ConnectorEventKind::Structured(value.clone()));
                }
            } else if !self.streamed_text {
                let text = frame["result"]
                    .as_str()
                    .ok_or(Diagnostic::InvalidTerminal)?;
                self.push(ConnectorEventKind::Text(text.to_owned()));
            }
        }
        Ok(ConnectorEventKind::Progress)
    }

    async fn read(&mut self) -> Result<Option<ConnectorEvent>, Diagnostic> {
        if let Some(bytes) = self.pipe.next().await? {
            let frame = serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
            let kind = self.decode(&frame)?;
            self.violation |= matches!(kind, ConnectorEventKind::Violation);
            Ok(Some(ConnectorEvent {
                bytes: bytes.len(),
                kind,
            }))
        } else {
            let (status, mut diagnostic) = self.terminal.ok_or(Diagnostic::InvalidTerminal)?;
            let exit = self
                .pipe
                .wait()
                .await
                .map_err(|_| Diagnostic::InvalidTerminal)?;
            if status == FinalStatus::Completed && !exit.success() {
                diagnostic = Some(Diagnostic::TransportFailed);
            }
            if diagnostic == Some(Diagnostic::PromptCommandUnavailable) && !exit.success() {
                return Err(Diagnostic::InvalidTerminal);
            }
            self.ended = true;
            Ok(Some(ConnectorEvent {
                bytes: 0,
                kind: ConnectorEventKind::Terminal {
                    operation_id: self.operation_id,
                    status,
                    effective_model: None,
                    diagnostic,
                },
            }))
        }
    }
}

impl Exchange for ClaudeExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async move {
            if let Some(prompt) = self.prompt.take() {
                self.pipe.queue_prompt(prompt);
                self.pipe.close_input();
            }
            if self.ended {
                return Ok(None);
            }
            if let Some(record) = self.records.pop_front() {
                return Ok(Some(record));
            }
            let record = self.read().await;
            if record.is_err() {
                self.ended = true;
            }
            record
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async move {
            if !self.stopping && (self.terminal.is_none() || self.violation) {
                self.stopping = self.pipe.interrupt().is_ok();
            }
        })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async { self.pipe.shutdown(self.cleanup).await })
    }
}

#[cfg(test)]
mod tests;

const PROFILE_RULES: ProfileRules = ProfileRules {
    config_variable: "CLAUDE_CONFIG_DIR",
    default_dir: ".claude",
    extra_login_file: Some(".claude.json"),
    allow_tools: true,
    unset_default: true,
};

pub(super) fn resolve_config(config: &mut ClaudeConfig) -> Result<(), Error> {
    if config.prompt_commands && !config.managed_tools {
        return Err(Error::InvalidProfile);
    }
    resolve_cli(&mut config.cli)?;
    restrict_cli(&mut config.cli, &PROFILE_RULES)?;
    // Managed tools can read the workspace even though `allowed_tools` is empty.
    if config.managed_tools && overlaps_login(&config.cli, &PROFILE_RULES) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

pub(super) fn launch<'a>(
    profile: &'a ResolvedProfile,
    overlay: &'a [(OsString, OsString)],
) -> ProcessLaunch<'a> {
    ProcessLaunch {
        cli: &config(profile).cli,
        limits: &profile.profile.limits,
        overlay,
        final_variable: None,
    }
}

fn prompt(config: &ClaudeConfig, request: &crate::Request, limit: usize) -> Result<String, Error> {
    let limit = limit.min(10 * 1024 * 1024);
    let prompt = if config.prompt_commands {
        join_prompt(request, limit)?
    } else {
        joined_prompt(request, limit)?
    };
    // Print mode exits before init on empty input, which would surface as Uncertain.
    if prompt_start(&prompt).is_empty()
        || (config.managed_tools && !config.prompt_commands && prompt.contains('@'))
    {
        return Err(Error::InvalidRequest);
    }
    Ok(prompt)
}

pub(super) fn validate_request(
    config: &ClaudeConfig,
    request: &crate::Request,
    size: usize,
    limit: usize,
) -> Result<usize, Error> {
    prompt(config, request, limit)?;
    crate::connector::cli::validate_schema_argument(request)?;
    account_prompt(request, size, limit)
}
