//! Claude Code's tools-off print route.

use crate::{
    CheckReport, Diagnostic, Error, FinalStatus, OutputMode, Part, Provider, StageStatus,
    Transport,
    cli::joined_prompt,
    profile::{ProvenTools, ResolvedProfile, Version, check_tools, tool_stage},
    runtime::{Adapter, AdapterCheck, Exchange, Record, RecordKind, SessionWork, Task, Work},
    transport::{CliPipe, probe},
};
use serde_json::{Value, json};
use std::{collections::HashSet, ffi::OsString, time::Duration};

pub(crate) struct Claude;

const PROVEN_TOOLS: &ProvenTools = &[];
const ENV: &[(&str, &str)] = &[("DISABLE_AUTOUPDATER", "1")];

fn environment() -> Vec<(OsString, OsString)> {
    ENV.iter()
        .map(|&(key, value)| (key.into(), value.into()))
        .collect()
}

fn arguments(model: &str) -> Vec<OsString> {
    let settings = json!({"permissions":{"blockReadsOutsideWorkingDirectories":true}}).to_string();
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
        "",
        &model_arg,
        "--settings",
        &settings,
    ]
    .into_iter()
    .map(Into::into)
    .collect()
}

async fn version(profile: &ResolvedProfile) -> Option<(String, Version)> {
    let (status, output) = probe(profile, &["--version".into()], &environment())
        .await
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
        Box::pin(async move {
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
                    PROVEN_TOOLS,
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
        })
    }

    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let policy = work.profile.policy().expect("CLI policy");
            if !policy.allowed_tools.is_empty() {
                if tool_stage(policy, None, PROVEN_TOOLS) == StageStatus::Failed {
                    return Err(Diagnostic::ToolUnavailable);
                }
                let version = version(&work.profile).await.map(|(_, version)| version);
                check_tools(policy, version, PROVEN_TOOLS)?;
            }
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
            let pipe = CliPipe::spawn(&work.profile, &arguments(&work.model), &environment())
                .map_err(|_| Diagnostic::TransportFailed)?;
            Ok(Box::new(ClaudeExchange::new(pipe, work, prompt, cleanup)) as Box<dyn Exchange>)
        })
    }

    fn session(&self, _: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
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
    records: std::collections::VecDeque<Record>,
    denied: HashSet<String>,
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
            denied: HashSet::new(),
        }
    }

    fn push(&mut self, kind: RecordKind) {
        self.records.push_back(Record { bytes: 0, kind });
    }

    fn new_denial(&mut self, id: &Value) -> bool {
        id.as_str()
            .is_none_or(|id| self.denied.insert(id.to_owned()))
    }

    fn tool_results(&mut self, frame: &Value) -> RecordKind {
        let Some(blocks) = frame["message"]["content"].as_array() else {
            return RecordKind::Other;
        };
        let results: Vec<_> = blocks
            .iter()
            .filter(|block| block["type"] == "tool_result")
            .collect();
        // The frame-level copy names one message even when results are batched.
        let summary_matches = results.iter().any(|block| {
            block["content"].as_str().and_then(|content| {
                content
                    .strip_prefix("<tool_use_error>")?
                    .strip_suffix("</tool_use_error>")
            }) == frame["tool_use_result"].as_str()
        });
        for block in results {
            let id = &block["tool_use_id"];
            // An executed tool can also fail. Trust only the CLI's verified
            // unavailable-tool record as proof that the tool did not run.
            let message = block["content"].as_str().and_then(|content| {
                content
                    .strip_prefix("<tool_use_error>")?
                    .strip_suffix("</tool_use_error>")
            });
            let unavailable = block["is_error"].as_bool() == Some(true)
                && id.as_str().is_some_and(|id| !id.is_empty())
                && message.is_some_and(|message| {
                    message
                        .strip_prefix("Error: No such tool available: ")
                        .is_some_and(|name| !name.is_empty())
                        && summary_matches
                });
            if !unavailable {
                return RecordKind::Violation;
            }
            if self.new_denial(id) {
                self.push(RecordKind::Denied { tool: None });
            }
        }
        RecordKind::Other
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
            for field in ["tools", "mcp_servers"] {
                if frame[field]
                    .as_array()
                    .is_none_or(|items| !items.is_empty())
                {
                    return Ok(RecordKind::Violation);
                }
            }
            return Ok(RecordKind::Accepted);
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
        if !matches_session {
            return Ok(RecordKind::Other);
        }
        if !frame["parent_tool_use_id"].is_null() {
            return Ok(RecordKind::Violation);
        }
        if kind == "system"
            && frame["subtype"] == "permission_denied"
            && self.new_denial(&frame["tool_use_id"])
        {
            return Ok(RecordKind::Denied { tool: None });
        }
        if kind == "user" {
            return Ok(self.tool_results(frame));
        }
        if kind != "stream_event" {
            return Ok(RecordKind::Other);
        }
        let event = &frame["event"];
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
        if let Some(denials) = frame["permission_denials"].as_array() {
            for denial in denials {
                if self.new_denial(&denial["tool_use_id"]) {
                    self.push(RecordKind::Denied { tool: None });
                }
            }
        }
        if !self.streamed_text
            && status.0 == FinalStatus::Completed
            && let Some(text) = frame["result"].as_str()
        {
            self.push(RecordKind::Text(text.to_owned()));
        }
        self.terminal = Some(status);
        Ok(RecordKind::Progress)
    }

    async fn read(&mut self) -> Result<Option<Record>, Diagnostic> {
        if let Some(bytes) = self.pipe.next().await? {
            let frame = serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
            let kind = self.decode(&frame)?;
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
            if !self.stopping && self.terminal.is_none() {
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
