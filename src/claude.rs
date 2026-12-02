//! Claude Code's print route.

use crate::{
    CheckReport, Diagnostic, Error, FinalStatus, OutputMode, Part, Provider, StageStatus,
    ToolStatus, Transport,
    cli::joined_prompt,
    profile::{ProvenTools, ResolvedProfile, Version, check_tools, tool_stage},
    runtime::{Adapter, AdapterCheck, Exchange, Record, RecordKind, SessionWork, Task, Work},
    transport::{CliPipe, probe},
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

fn environment() -> Vec<(OsString, OsString)> {
    ENV.iter()
        .map(|&(key, value)| (key.into(), value.into()))
        .collect()
}

fn arguments(model: &str, tools: &BTreeSet<String>, settings: &Value) -> Vec<OsString> {
    let tools = tools
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(",");
    let settings = settings.to_string();
    // One token keeps a model ID that starts with `-` from parsing as a flag.
    let model_arg = format!("--model={model}");
    [
        "--print",
        "--verbose",
        "--input-format",
        "text",
        "--output-format",
        "stream-json",
        "--include-partial-messages",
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
        "--tools",
        &tools,
        &model_arg,
        "--settings",
        &settings,
    ]
    .into_iter()
    .map(Into::into)
    .collect()
}

async fn version(profile: &ResolvedProfile) -> Option<(String, Version)> {
    let (status, output) = tokio::time::timeout(
        profile.profile.limits.startup / 2,
        probe(profile, &["--version".into()], &environment()),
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
    let Ok((exit, bytes)) = probe(profile, &["auth".into(), "status".into()], &environment()).await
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

impl Adapter for Claude {
    fn transport(&self) -> Transport {
        Transport::ClaudePrint
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, AdapterCheck> {
        Box::pin(check_profile(profile, PROVEN_TOOLS))
    }

    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            admit_tools(&work.profile, PROVEN_TOOLS).await?;
            if !work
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
                work,
                &json!({"permissions":{"blockReadsOutsideWorkingDirectories":true}}),
            )
        })
    }

    fn session(&self, _: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

async fn check_profile(profile: &ResolvedProfile, proven: &ProvenTools) -> AdapterCheck {
    let started = std::time::Instant::now();
    let version = version(profile).await;
    let mut report = CheckReport {
        transport: if version.is_some() {
            StageStatus::Passed
        } else {
            StageStatus::Failed
        },
        tools: tool_stage(
            profile.policy().expect("CLI policy"),
            version.as_ref().map(|(_, version)| *version),
            proven,
        ),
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
    AdapterCheck {
        report,
        evidence: Vec::new(),
    }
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

fn open_print(work: Work, settings: &Value) -> Result<Box<dyn Exchange>, Diagnostic> {
    let limits = &work.profile.profile.limits;
    if work.compact
        || work.native_session.is_some()
        || work.request.output != OutputMode::Text
        || work
            .request
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .any(|part| !matches!(part, Part::Text(_)))
    {
        return Err(Diagnostic::TransportFailed);
    }
    let prompt = joined_prompt(&work.request, Provider::Claude, limits.request_bytes)
        .map_err(|_| Diagnostic::TransportFailed)?;
    let cleanup = limits
        .cleanup
        .choose(work.request.limits.cleanup)
        .map_err(|_| Diagnostic::TransportFailed)?
        * 3
        / 4;
    let tools = &work.profile.policy().expect("CLI policy").allowed_tools;
    let pipe = CliPipe::spawn(
        &work.profile,
        &arguments(&work.model, tools, settings),
        &environment(),
    )
    .map_err(|_| Diagnostic::TransportFailed)?;
    Ok(Box::new(ClaudeExchange::new(pipe, work, prompt, cleanup)))
}

struct ClaudeExchange {
    pipe: CliPipe,
    prompt: Option<Vec<u8>>,
    cleanup: Duration,
    operation_id: u64,
    session: Option<String>,
    model: Option<String>,
    streamed_text: bool,
    stopping: bool,
    ended: bool,
    terminal: Option<(FinalStatus, Option<Diagnostic>)>,
    records: VecDeque<Record>,
    allowed_tools: BTreeSet<String>,
    registered_tools: BTreeSet<String>,
    calls: HashMap<String, ToolCall>,
    violation: bool,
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
    fn new(pipe: CliPipe, work: Work, prompt: String, cleanup: Duration) -> Self {
        Self {
            pipe,
            prompt: Some(prompt.into_bytes()),
            cleanup,
            operation_id: work.operation_id,
            session: None,
            model: None,
            streamed_text: false,
            stopping: false,
            ended: false,
            terminal: None,
            records: Default::default(),
            allowed_tools: work
                .profile
                .policy()
                .expect("CLI policy")
                .allowed_tools
                .clone(),
            registered_tools: BTreeSet::new(),
            calls: HashMap::new(),
            violation: false,
        }
    }

    fn push(&mut self, kind: RecordKind) {
        self.records.push_back(Record { bytes: 0, kind });
    }

    fn proposal(&mut self, block: &Value) -> RecordKind {
        let (Some(id), Some(name)) = (tool_field(&block["id"]), tool_field(&block["name"])) else {
            return RecordKind::Violation;
        };
        if let Some(call) = self.calls.get(id) {
            return if call.name.as_deref() == Some(name) {
                RecordKind::Other
            } else {
                RecordKind::Violation
            };
        }
        if self.calls.len() >= MAX_TOOL_CALLS {
            return RecordKind::Violation;
        }
        self.calls.insert(
            id.to_owned(),
            ToolCall {
                name: Some(name.to_owned()),
                state: CallState::Proposed,
            },
        );
        if self.registered_tools.contains(name) {
            RecordKind::Tool {
                name: name.to_owned(),
                status: ToolStatus::Started,
            }
        } else {
            RecordKind::Other
        }
    }

    fn denial(&mut self, id: &Value, reported_name: Option<&str>) -> RecordKind {
        let Some(id) = tool_field(id) else {
            return RecordKind::Violation;
        };
        if let Some(call) = self.calls.get_mut(id) {
            if call
                .name
                .as_deref()
                .zip(reported_name)
                .is_some_and(|(expected, actual)| expected != actual)
            {
                return RecordKind::Violation;
            }
            return match call.state {
                CallState::Proposed | CallState::ErrorResult => {
                    call.state = CallState::Denied;
                    RecordKind::Denied {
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
                    RecordKind::Other
                }
                CallState::Running | CallState::Finished => RecordKind::Violation,
            };
        }
        if self.calls.len() >= MAX_TOOL_CALLS {
            return RecordKind::Violation;
        }
        self.calls.insert(
            id.to_owned(),
            ToolCall {
                name: reported_name.map(str::to_owned),
                state: CallState::Denied,
            },
        );
        RecordKind::Denied { tool: None }
    }

    fn reported_denial(&mut self, frame: &Value) -> RecordKind {
        let name = tool_field(&frame["tool_name"]);
        if frame.get("tool_name").is_some() && name.is_none() {
            return RecordKind::Violation;
        }
        self.denial(&frame["tool_use_id"], name)
    }

    fn tool_progress(&mut self, frame: &Value) -> RecordKind {
        let Some(call) = tool_field(&frame["tool_use_id"]).and_then(|id| self.calls.get_mut(id))
        else {
            return RecordKind::Violation;
        };
        let Some(name) = tool_field(&frame["tool_name"]) else {
            return RecordKind::Violation;
        };
        if call.name.as_deref() != Some(name)
            || !self.registered_tools.contains(name)
            || !matches!(call.state, CallState::Proposed | CallState::Running)
        {
            return RecordKind::Violation;
        }
        call.state = CallState::Running;
        RecordKind::Progress
    }

    fn execution(&mut self, block: &Value) -> RecordKind {
        let Some(call) = tool_field(&block["tool_use_id"]).and_then(|id| self.calls.get_mut(id))
        else {
            return RecordKind::Violation;
        };
        let Some(name) = call
            .name
            .as_ref()
            .filter(|name| self.registered_tools.contains(*name))
        else {
            return RecordKind::Violation;
        };
        if !matches!(call.state, CallState::Proposed | CallState::Running)
            || block
                .get("is_error")
                .is_some_and(|field| !field.is_boolean())
        {
            return RecordKind::Violation;
        }
        let is_error = block["is_error"].as_bool();
        if is_error == Some(true) && call.state == CallState::Proposed {
            // An error may precede a definitive denial in the terminal summary.
            // A correlated progress record establishes that execution began.
            call.state = CallState::ErrorResult;
            return RecordKind::Other;
        }
        call.state = CallState::Finished;
        RecordKind::Tool {
            name: name.clone(),
            status: ToolStatus::Finished {
                succeeded: is_error.map(|error| !error),
            },
        }
    }

    fn tool_results(&mut self, blocks: &[Value], summary: &Value) -> RecordKind {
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
            if matches!(kind, RecordKind::Violation) {
                violation = true;
            } else if !matches!(kind, RecordKind::Other) {
                self.push(kind);
            }
        }
        if violation {
            RecordKind::Violation
        } else {
            RecordKind::Other
        }
    }

    fn decode(&mut self, frame: &Value) -> Result<RecordKind, Diagnostic> {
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
            self.model = Some(required("model")?);
            let Some(tools) = frame["tools"].as_array() else {
                return Ok(RecordKind::Violation);
            };
            if frame["mcp_servers"]
                .as_array()
                .is_none_or(|items| !items.is_empty())
                || !frame["parent_tool_use_id"].is_null()
            {
                return Ok(RecordKind::Violation);
            }
            for name in tools {
                let Some(name) = name
                    .as_str()
                    .filter(|name| self.allowed_tools.contains(*name))
                else {
                    return Ok(RecordKind::Violation);
                };
                self.registered_tools.insert(name.to_owned());
            }
            return Ok(RecordKind::Accepted);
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
            return Ok(RecordKind::Violation);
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
            return Ok(RecordKind::Violation);
        }
        if !matches_session {
            return Ok(RecordKind::Other);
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
                        RecordKind::Violation => return Ok(RecordKind::Violation),
                        RecordKind::Other => (),
                        record => self.push(record),
                    }
                }
            }
        }
        if kind != "stream_event" {
            return Ok(RecordKind::Other);
        }
        if event["type"] != "content_block_delta" {
            return Ok(RecordKind::Other);
        }
        let delta = &event["delta"];
        match delta["type"].as_str() {
            Some("text_delta" | "thinking_delta") if self.terminal.is_some() => {
                Err(Diagnostic::InvalidTerminal)
            }
            Some("text_delta") => {
                let text = delta["text"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
                self.streamed_text |= !text.is_empty();
                Ok(RecordKind::Text(text.to_owned()))
            }
            Some("thinking_delta") => Ok(RecordKind::Progress),
            _ => Ok(RecordKind::Other),
        }
    }

    fn result(&mut self, frame: &Value) -> Result<RecordKind, Diagnostic> {
        let is_error = frame["is_error"]
            .as_bool()
            .ok_or(Diagnostic::InvalidTerminal)?;
        let reason = frame["terminal_reason"]
            .as_str()
            .filter(|reason| !reason.is_empty())
            .ok_or(Diagnostic::InvalidTerminal)?;
        let status = match (is_error, reason) {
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
                return Ok(RecordKind::Violation);
            };
            for denial in denials {
                match self.reported_denial(denial) {
                    RecordKind::Violation => return Ok(RecordKind::Violation),
                    RecordKind::Other => (),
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
            return Ok(RecordKind::Violation);
        }
        if !self.streamed_text
            && status.0 == FinalStatus::Completed
            && let Some(text) = frame["result"].as_str()
        {
            self.push(RecordKind::Text(text.to_owned()));
        }
        Ok(RecordKind::Progress)
    }

    async fn read(&mut self) -> Result<Option<Record>, Diagnostic> {
        if let Some(bytes) = self.pipe.next().await? {
            let frame = serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
            let kind = self.decode(&frame)?;
            self.violation |= matches!(kind, RecordKind::Violation);
            Ok(Some(Record {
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
            self.ended = true;
            Ok(Some(Record {
                bytes: 0,
                kind: RecordKind::Terminal {
                    operation_id: self.operation_id,
                    status,
                    effective_model: self.model.take(),
                    diagnostic,
                },
            }))
        }
    }
}

impl Exchange for ClaudeExchange {
    fn next(&mut self) -> Task<'_, Result<Option<Record>, Diagnostic>> {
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
