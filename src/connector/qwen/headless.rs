//! Qwen Code one-shot headless exchange for the GU profile.

use super::{PROFILE_RULES, environment, launch, reasoning_effort, resolve_config};
use crate::{
    Capability, CheckReport, CliConfig, ConnectorId, Diagnostic, Error, FinalStatus, OutputMode,
    Request, StageStatus, Support, UnknownReason, UnsupportedReason,
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, SessionSetup,
        Task, Turn,
        cli::{account_prompt, joined_prompt, overlaps_login},
    },
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode, TurnShape},
    transport::{CliPipe, probe},
};
use serde_json::Value;
use std::{collections::VecDeque, ffi::OsString, time::Duration};

const VERSION: &str = "0.28.4";
const BUILD_VERSION: &str = "0.28.4-alt-ai-literal.1";
const REASONING_BUILD_VERSION: &str = "0.28.4-alt-ai-literal.2";
const MODEL: &str = "qwen3.6:35b-a3b";
const SCHEMA_TOOL: &str = "structured_output";

pub(crate) struct Headless;

pub(crate) fn resolve_headless_config(cli: &mut CliConfig) -> Result<(), Error> {
    resolve_config(cli)?;
    if cli.policy.allow_persistence || overlaps_login(cli, &PROFILE_RULES) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

pub(crate) fn validate_headless_request(
    request: &Request,
    size: usize,
    limit: usize,
) -> Result<usize, Error> {
    prompt(request, limit)?;
    crate::connector::cli::validate_schema_argument(request)?;
    account_prompt(request, size, limit)
}

pub(crate) fn headless_restriction(shape: &TurnShape, report: &CheckReport) -> Option<Support> {
    if no_path(shape) {
        return Some(Support::Unsupported(UnsupportedReason::NoConnectorPath));
    }
    match report.provider_version.as_deref() {
        Some(REASONING_BUILD_VERSION) => None,
        Some(BUILD_VERSION) if shape.qwen_effort.is_none() => None,
        Some(_) => Some(Support::Unsupported(UnsupportedReason::ProviderVersion)),
        None => Some(Support::Unknown(UnknownReason::ObservationFailed)),
    }
}

fn no_path(shape: &TurnShape) -> bool {
    shape.in_session() || shape.has_images()
}

fn prompt(request: &Request, limit: usize) -> Result<String, Error> {
    let prompt = joined_prompt(request, limit.min(8 * 1024 * 1024))?;
    if prompt.trim().is_empty() {
        return Err(Error::InvalidRequest);
    }
    Ok(prompt)
}

fn literal_environment(profile: &ResolvedProfile) -> Vec<(OsString, OsString)> {
    let mut environment = environment(profile);
    environment.push(("QWEN_ALT_AI_LITERAL_INPUT".into(), "1".into()));
    environment
}

fn turn_environment(profile: &ResolvedProfile, effort: Option<&str>) -> Vec<(OsString, OsString)> {
    let mut environment = literal_environment(profile);
    environment.push((
        "QWEN_ALT_AI_REASONING_EFFORT".into(),
        effort.unwrap_or_default().into(),
    ));
    environment
}

async fn build_version(profile: &ResolvedProfile) -> Option<String> {
    let (exit, bytes) = probe(
        launch(profile, &literal_environment(profile)),
        &["--version".into()],
    )
    .await
    .ok()?;
    let version = std::str::from_utf8(&bytes).ok()?.trim();
    (exit.success() && !version.is_empty()).then(|| version.to_owned())
}

fn arguments(request: &Request, model: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--safe-mode",
        "--output-format",
        "stream-json",
        "--max-tool-calls",
        "0",
        "--max-session-turns",
        "4",
        "--max-wall-time",
        "540s",
        "--chat-recording=false",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    match &request.output {
        OutputMode::Text => args.push("--include-partial-messages".into()),
        OutputMode::JsonSchema(schema) => {
            args.push("--json-schema".into());
            args.push(schema.to_string().into());
        }
    }
    args.push(format!("--model={model}").into());
    args
}

impl Connector for Headless {
    fn id(&self) -> ConnectorId {
        ConnectorId::QwenHeadless
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async move {
            let provider_version = build_version(profile).await;
            let qualified = provider_version
                .as_deref()
                .filter(|version| matches!(*version, BUILD_VERSION | REASONING_BUILD_VERSION));
            let supported = qualified.is_some();
            let evidence = qualified
                .filter(|_| profile.profile.model == MODEL)
                .map(|version| {
                    CapabilityEvidence::verified(
                        profile,
                        version,
                        Mode::OneShot,
                        &[Capability::StructuredOutput],
                    )
                })
                .into_iter()
                .collect();
            ConnectorCheck {
                report: CheckReport {
                    provider_version,
                    transport: if supported {
                        StageStatus::Passed
                    } else {
                        StageStatus::Failed
                    },
                    tools: if supported {
                        StageStatus::Inapplicable
                    } else {
                        StageStatus::Unknown
                    },
                    ..CheckReport::default()
                },
                evidence,
            }
        })
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let profile = &turn.profile;
            let limits = &profile.profile.limits;
            if no_path(&turn.shape) {
                return Err(Diagnostic::TransportFailed);
            }
            let prompt = prompt(&turn.request, limits.request_bytes)
                .map_err(|_| Diagnostic::TransportFailed)?;
            let version = build_version(profile).await;
            let version = version.as_deref();
            if !matches!(version, Some(BUILD_VERSION | REASONING_BUILD_VERSION)) {
                return Err(Diagnostic::ToolUnavailable);
            }
            let effort = reasoning_effort(&turn.request);
            if effort.is_some() && version != Some(REASONING_BUILD_VERSION) {
                return Err(Diagnostic::CapabilityUnverified);
            }
            if matches!(turn.request.output, OutputMode::JsonSchema(_)) && turn.model != MODEL {
                return Err(Diagnostic::CapabilityUnverified);
            }
            let cleanup = limits
                .cleanup
                .choose(turn.request.limits.cleanup)
                .map_err(|_| Diagnostic::TransportFailed)?
                * 3
                / 4;
            let pipe = CliPipe::spawn(
                launch(profile, &turn_environment(profile, effort)),
                &arguments(&turn.request, &turn.model),
            )
            .map_err(|_| Diagnostic::TransportFailed)?;
            Ok(Box::new(HeadlessExchange {
                pipe,
                prompt: Some(prompt.into_bytes()),
                cleanup,
                id: turn.operation_id,
                model: turn.model,
                schema: matches!(turn.request.output, OutputMode::JsonSchema(_)),
                stream: String::new(),
                session: None,
                schema_call: None,
                schema_result: None,
                terminal: None,
                pending: VecDeque::new(),
                ended: false,
            }) as Box<dyn Exchange>)
        })
    }

    fn session(&self, _: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

struct HeadlessExchange {
    pipe: CliPipe,
    prompt: Option<Vec<u8>>,
    cleanup: Duration,
    id: u64,
    model: String,
    schema: bool,
    stream: String,
    session: Option<String>,
    schema_call: Option<String>,
    /// Success of the single correlated schema result, once received.
    schema_result: Option<bool>,
    terminal: Option<FinalStatus>,
    pending: VecDeque<ConnectorEventKind>,
    ended: bool,
}

impl HeadlessExchange {
    fn decode(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let kind = frame["type"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
        if self.terminal.is_some() {
            return Err(Diagnostic::InvalidTerminal);
        }
        if kind == "system" && frame["subtype"] == "init" {
            if self.session.is_some() || frame["qwen_code_version"] != VERSION {
                return Err(Diagnostic::InvalidTerminal);
            }
            let model = frame["model"]
                .as_str()
                .filter(|model| !model.trim().is_empty())
                .ok_or(Diagnostic::ModelUnavailable)?;
            if !self.schema && model != self.model {
                return Err(Diagnostic::ModelUnavailable);
            }
            self.session = Some(
                frame["session_id"]
                    .as_str()
                    .filter(|session| !session.is_empty())
                    .ok_or(Diagnostic::InvalidTerminal)?
                    .to_owned(),
            );
            self.pending
                .push_back(ConnectorEventKind::Model(model.to_owned()));
            return Ok(ConnectorEventKind::Accepted);
        }
        if let Some(session) = frame.get("session_id")
            && session.as_str() != self.session.as_deref()
            && self.session.is_some()
        {
            return Err(Diagnostic::InvalidTerminal);
        }
        if self.schema
            && self.session.is_some()
            && let Some(model) = crate::connector::cli::assistant_model(frame)
        {
            self.pending.push_back(ConnectorEventKind::Model(model));
        }
        match kind {
            "result" => self.record_result(frame),
            "assistant" | "user" => self.record_message(frame),
            "stream_event" => {
                let event = &frame["event"];
                if event["type"] == "content_block_start"
                    && event["content_block"]["type"] == "tool_use"
                {
                    if !self.schema || event["content_block"]["name"] != SCHEMA_TOOL {
                        return Ok(ConnectorEventKind::Violation);
                    }
                    return Ok(ConnectorEventKind::Progress);
                }
                if self.session.is_some() && !self.schema && event["type"] == "content_block_delta"
                {
                    let delta = &event["delta"];
                    if delta["type"] == "text_delta" {
                        let text = delta["text"].as_str().ok_or(Diagnostic::InvalidTerminal)?;
                        self.stream.push_str(text);
                        return Ok(ConnectorEventKind::Text(text.to_owned()));
                    }
                }
                Ok(ConnectorEventKind::Progress)
            }
            _ => Ok(ConnectorEventKind::Other),
        }
    }

    fn record_message(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        if let Some(blocks) = frame["message"]["content"].as_array() {
            for block in blocks {
                match block["type"].as_str() {
                    Some("tool_use") => {
                        if !self.schema
                            || frame["type"] != "assistant"
                            || block["name"] != SCHEMA_TOOL
                            || self.schema_call.is_some()
                            || self.session.is_none()
                        {
                            return Ok(ConnectorEventKind::Violation);
                        }
                        let id = block["id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or(Diagnostic::InvalidTerminal)?;
                        self.schema_call = Some(id.to_owned());
                    }
                    Some("tool_result") => {
                        if !self.schema
                            || frame["type"] != "user"
                            || block["tool_use_id"].as_str() != self.schema_call.as_deref()
                            || self.schema_call.is_none()
                            || self.schema_result.is_some()
                        {
                            self.schema_result = Some(false);
                            return Ok(ConnectorEventKind::Violation);
                        }
                        self.schema_result = Some(block["is_error"] == false);
                    }
                    _ => {}
                }
            }
        }
        Ok(ConnectorEventKind::Progress)
    }

    fn record_result(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let status = match (frame["subtype"].as_str(), frame["is_error"].as_bool()) {
            (Some("success"), Some(false)) if self.session.is_some() => FinalStatus::Completed,
            (Some("error_during_execution"), Some(true)) => FinalStatus::Failed,
            _ => return Err(Diagnostic::InvalidTerminal),
        };
        if status == FinalStatus::Completed {
            // Headless mode receives the entire prompt in one frame.
            if self.pipe.last_record_checkpoint() == 0 {
                return Err(Diagnostic::TransportFailed);
            }
            if self.schema {
                if self.schema_result == Some(true)
                    && let Some(value) = frame.get("structured_result")
                {
                    self.pending
                        .push_back(ConnectorEventKind::Structured(value.clone()));
                }
            } else {
                let text = frame["result"]
                    .as_str()
                    .ok_or(Diagnostic::InvalidTerminal)?;
                if self.stream.is_empty() {
                    self.pending
                        .push_back(ConnectorEventKind::Text(text.to_owned()));
                } else if self.stream != text {
                    return Err(Diagnostic::InvalidTerminal);
                }
            }
        }
        self.terminal = Some(status);
        Ok(ConnectorEventKind::Progress)
    }
}

impl Exchange for HeadlessExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async move {
            if let Some(prompt) = self.prompt.take() {
                self.pipe.queue_prompt(prompt);
                self.pipe.close_input();
            }
            if self.ended {
                return Ok(None);
            }
            if let Some(kind) = self.pending.pop_front() {
                return Ok(Some(ConnectorEvent { bytes: 0, kind }));
            }
            if let Some(bytes) = self.pipe.next().await? {
                let frame =
                    serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
                let kind = self.decode(&frame)?;
                return Ok(Some(ConnectorEvent {
                    bytes: bytes.len(),
                    kind,
                }));
            }
            let status = self.terminal.ok_or(Diagnostic::InvalidTerminal)?;
            let exit = self
                .pipe
                .wait()
                .await
                .map_err(|_| Diagnostic::TransportFailed)?;
            self.ended = true;
            Ok(Some(ConnectorEvent {
                bytes: 0,
                kind: ConnectorEventKind::Terminal {
                    operation_id: self.id,
                    status,
                    effective_model: None,
                    diagnostic: (status == FinalStatus::Completed && !exit.success())
                        .then_some(Diagnostic::TransportFailed),
                },
            }))
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        let _ = self.pipe.interrupt();
        Box::pin(async {})
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(self.pipe.shutdown(self.cleanup))
    }
}

#[cfg(test)]
mod tests;
