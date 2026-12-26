//! Stock Qwen Code ACP text over stdio.

use super::cli::{ProfileRules, resolve_cli, restrict_cli};
use crate::{
    Capability, CheckReport, CliConfig, CliPolicy, ConnectorConfig, ConnectorId, DeclarationSource,
    Diagnostic, Error, FinalStatus, ImageDeclaration, ModelInfo, ModelReasoning, ProviderOptions,
    QwenReasoningEffort, Request, StageStatus, UnsupportedReason,
    connector::cli::{Version, qualifies},
    connector::cli::{account_prompt, joined_prompt},
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, Inspection,
        SessionSetup, Task, Turn, matches_model,
    },
    profile::ResolvedProfile,
    runtime::{
        CapabilityEvidence, Mode, OperationKind, TurnShape, qualification_diagnostic, require,
    },
    session::SessionIdentity,
    transport::{CliPipe, ProcessLaunch, probe},
};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path, time::Duration};
use tokio::time::{Instant, timeout_at};

pub(crate) struct Qwen;

mod headless;
pub(super) use headless::{
    Headless, headless_restriction, resolve_headless_config, validate_headless_request,
};

const PROMPT_ID: u64 = 3;

fn reasoning_effort(request: &Request) -> Option<&'static str> {
    let ProviderOptions::Qwen(options) = &request.options else {
        return None;
    };
    Some(match options.reasoning_effort? {
        QwenReasoningEffort::Off => "none",
        QwenReasoningEffort::Low => "low",
        QwenReasoningEffort::Medium => "medium",
        QwenReasoningEffort::High => "high",
        QwenReasoningEffort::ExtraHigh => "xhigh",
        QwenReasoningEffort::Max => "max",
    })
}

fn environment(profile: &ResolvedProfile) -> Vec<(OsString, OsString)> {
    let (ConnectorConfig::Qwen(cli) | ConnectorConfig::QwenHeadless(cli)) = &profile.profile.config
    else {
        unreachable!("Qwen profile required");
    };
    let home = cli
        .environment
        .get(std::ffi::OsStr::new("QWEN_HOME"))
        .cloned()
        .unwrap_or_else(|| cli.login_home.join(".qwen").into_os_string());
    vec![
        ("QWEN_TELEMETRY_ENABLED".into(), "0".into()),
        ("QWEN_HOME".into(), home),
    ]
}

fn arguments(model: &str, record: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--acp",
        "--safe-mode",
        "--approval-mode",
        "default",
        if record {
            "--chat-recording=true"
        } else {
            "--chat-recording=false"
        },
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    // A model ID beginning with a dash must remain a single option value.
    args.push(format!("--model={model}").into());
    args
}

fn encode(frame: Value) -> Vec<u8> {
    let mut bytes = frame.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

fn prompt_frame(session_id: &str, prompt: &str) -> Vec<u8> {
    encode(json!({
        "jsonrpc":"2.0","id":PROMPT_ID,"method":"session/prompt",
        "params":{"sessionId":session_id,"prompt":[{"type":"text","text":prompt}]}
    }))
}

async fn set_reasoning_effort(
    pipe: &mut CliPipe,
    session_id: &str,
    effort: &str,
) -> Result<(), Diagnostic> {
    let result = request(
        pipe,
        4,
        "session/set_config_option",
        json!({"sessionId":session_id,"configId":"reasoning_effort","value":effort}),
    )
    .await?;
    if result["configOptions"].as_array().is_some_and(|options| {
        options
            .iter()
            .any(|option| option["id"] == "reasoning_effort" && option["currentValue"] == effort)
    }) {
        Ok(())
    } else {
        Err(Diagnostic::CapabilityUnverified)
    }
}

fn decode(bytes: &[u8]) -> Option<Value> {
    let frame: Value = serde_json::from_slice(bytes).ok()?;
    let method = frame.get("method");
    (frame.is_object()
        && frame["jsonrpc"] == "2.0"
        && method.is_none_or(Value::is_string)
        && (method.is_none() || (frame.get("result").is_none() && frame.get("error").is_none())))
    .then_some(frame)
}

fn peer_request_id(frame: &Value) -> Option<&Value> {
    frame.get("method")?;
    frame
        .get("id")
        .filter(|id| id.is_string() || id.is_i64() || id.is_u64())
}

fn reject_method(pipe: &mut CliPipe, id: &Value) -> Result<(), Diagnostic> {
    pipe.queue_control(
        encode(
            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
        ),
        false,
    )
}

async fn request(
    pipe: &mut CliPipe,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, Diagnostic> {
    if !pipe.input_open() {
        return Err(Diagnostic::TransportFailed);
    }
    pipe.queue_control(
        encode(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})),
        false,
    )?;
    let sent = pipe.write_checkpoint();
    while let Some(bytes) = pipe.next().await? {
        let frame = decode(&bytes).ok_or(Diagnostic::TransportFailed)?;
        if frame["id"] == id && frame.get("method").is_none() {
            if pipe.last_record_checkpoint() < sent || frame.get("error").is_some() {
                return Err(Diagnostic::TransportFailed);
            }
            return frame
                .get("result")
                .filter(|result| result.is_object())
                .cloned()
                .ok_or(Diagnostic::TransportFailed);
        }
        if let Some(id) = peer_request_id(&frame) {
            reject_method(pipe, id)?;
        }
    }
    Err(Diagnostic::TransportFailed)
}

struct Initialized {
    version: Option<String>,
    image_input: Option<ImageDeclaration>,
    resume_supported: bool,
}

async fn initialize(pipe: &mut CliPipe) -> Result<Initialized, Diagnostic> {
    let result = request(
        pipe,
        1,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{}}),
    )
    .await?;
    if result["protocolVersion"] != 1 {
        return Err(Diagnostic::TransportFailed);
    }
    Ok(Initialized {
        version: result["agentInfo"]["version"]
            .as_str()
            .filter(|version| Version::parse(version).is_some())
            .map(str::to_owned),
        image_input: result["agentCapabilities"]["promptCapabilities"]["image"]
            .as_bool()
            .map(|supported| ImageDeclaration {
                supported,
                source: DeclarationSource::Agent,
            }),
        resume_supported: result["agentCapabilities"]["sessionCapabilities"]["resume"].is_object(),
    })
}

async fn fallback_version(profile: &ResolvedProfile) -> Option<String> {
    let (exit, bytes) = probe(
        launch(profile, &environment(profile)),
        &["--version".into()],
    )
    .await
    .ok()?;
    let version = std::str::from_utf8(&bytes).ok()?.trim();
    Version::parse(version)?;
    exit.success().then(|| version.to_owned())
}

/// Opens a new session, or resumes a recorded one, and checks its mode and
/// model. The last value says whether several providers offer the same bare
/// model ID.
async fn open_session(
    pipe: &mut CliPipe,
    workspace: &Path,
    model: &str,
    resume: Option<&str>,
) -> Result<(String, String, bool), Diagnostic> {
    let cwd = workspace.to_str().ok_or(Diagnostic::TransportFailed)?;
    let mut params = json!({"cwd":cwd,"mcpServers":[]});
    let method = match resume {
        // Resume replays no history. It fails for another workspace or an unknown ID.
        Some(id) => {
            params["sessionId"] = json!(id);
            "session/resume"
        }
        None => "session/new",
    };
    let session = request(pipe, 2, method, params).await?;
    // A resume reply carries no ID, so it can only contradict the requested one.
    let id = match (&session["sessionId"], resume) {
        (Value::String(id), None) if !id.is_empty() => id.as_str(),
        (Value::String(id), Some(expected)) if id == expected => expected,
        (Value::Null, Some(expected)) => expected,
        _ => return Err(Diagnostic::TransportFailed),
    };
    if session["modes"]["currentModeId"] != "default" {
        return Err(Diagnostic::TransportFailed);
    }
    let effective = session["models"]["currentModelId"]
        .as_str()
        .ok_or(Diagnostic::TransportFailed)?;
    // Qwen 0.26.4 appends the provider type to the bare Responses model ID.
    if !matches_model(ConnectorId::QwenAcp, model, effective) {
        return Err(Diagnostic::ModelUnavailable);
    }
    let mut routes: Vec<_> = session["models"]["availableModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["modelId"].as_str())
        .filter(|id| {
            *id == model
                || id
                    .strip_prefix(model)
                    .is_some_and(|rest| rest.starts_with('(') && rest.ends_with(')'))
        })
        .collect();
    routes.sort_unstable();
    routes.dedup();
    Ok((id.to_owned(), effective.to_owned(), routes.len() > 1))
}

impl Connector for Qwen {
    fn id(&self) -> ConnectorId {
        ConnectorId::QwenAcp
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async move {
            let init = async {
                let mut pipe = CliPipe::spawn(
                    launch(profile, &environment(profile)),
                    &arguments(&profile.profile.model, false),
                )
                .map_err(|_| Diagnostic::TransportFailed)?;
                let initialized = initialize(&mut pipe).await;
                if !pipe
                    .shutdown(profile.profile.limits.cleanup.default * 3 / 4)
                    .await
                {
                    return Err(Diagnostic::CleanupFailed);
                }
                initialized
            }
            .await;
            let transport = if init.is_ok() {
                StageStatus::Passed
            } else {
                StageStatus::Failed
            };
            let resume_supported = init.as_ref().is_ok_and(|init| init.resume_supported);
            let provider_version = match init {
                Ok(Initialized { version: None, .. }) => fallback_version(profile).await,
                Ok(Initialized { version, .. }) => version,
                Err(_) => None,
            };
            ConnectorCheck {
                evidence: evidence(profile, provider_version.as_deref(), resume_supported),
                report: CheckReport {
                    transport,
                    provider_version,
                    tools: StageStatus::Unknown,
                    ..CheckReport::default()
                },
            }
        })
    }

    fn inspect<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, Inspection> {
        Box::pin(async move {
            let ConnectorConfig::Qwen(cli) = &profile.profile.config else {
                unreachable!("runtime selected the Qwen connector");
            };
            let limits = &profile.profile.limits;
            let deadline = Instant::now() + limits.startup * 3 / 4;
            let mut inspection = Inspection::default();
            let report = &mut inspection.checked.report;
            let mut resume_supported = false;
            let Ok(mut pipe) = CliPipe::spawn(
                launch(profile, &environment(profile)),
                &arguments(&profile.profile.model, false),
            ) else {
                report.transport = StageStatus::Failed;
                return inspection;
            };
            // Stages set before the deadline survive it.
            let _ = timeout_at(deadline, async {
                let initialized = initialize(&mut pipe).await.inspect_err(|_| {
                    report.transport = StageStatus::Failed;
                })?;
                report.transport = StageStatus::Passed;
                resume_supported = initialized.resume_supported;
                inspection.image_input = initialized.image_input;
                report.provider_version = match initialized.version {
                    Some(version) => Some(version),
                    None => fallback_version(profile).await,
                };
                report.model =
                    match open_session(&mut pipe, &cli.workspace, &profile.profile.model, None)
                        .await
                    {
                        Ok((_, model, false)) => {
                            resume_supported &= retained_route(&model, false);
                            StageStatus::Passed
                        }
                        Err(Diagnostic::ModelUnavailable) => StageStatus::Failed,
                        Ok((_, _, true)) | Err(_) => StageStatus::Unknown,
                    };
                Ok::<_, Diagnostic>(())
            })
            .await;
            let cleanup = (limits.startup / 8).min(limits.cleanup.default / 2);
            let _ = pipe.shutdown(cleanup).await;
            if inspection.checked.report.model == StageStatus::Passed {
                inspection.checked.evidence = evidence(
                    profile,
                    inspection.checked.report.provider_version.as_deref(),
                    resume_supported,
                );
            }
            inspection
        })
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let profile = &turn.profile;
            let ConnectorConfig::Qwen(cli) = &profile.profile.config else {
                return Err(Diagnostic::TransportFailed);
            };
            if restriction(&cli.policy, &turn.shape).is_some() {
                return Err(Diagnostic::TransportFailed);
            }
            let prompt = joined_prompt(&turn.request, profile.profile.limits.request_bytes)
                .map_err(|_| Diagnostic::TransportFailed)?;
            let budget = profile
                .profile
                .limits
                .cleanup
                .choose(turn.request.limits.cleanup)
                .map_err(|_| Diagnostic::TransportFailed)?
                * 3
                / 4;
            let mut pipe = CliPipe::spawn(
                launch(profile, &environment(profile)),
                &arguments(&turn.model, turn.native_session.is_some()),
            )
            .map_err(|_| Diagnostic::TransportFailed)?;
            let preflight = async {
                let init = initialize(&mut pipe).await?;
                let version = match init.version {
                    Some(version) => version,
                    None => fallback_version(profile)
                        .await
                        .ok_or(Diagnostic::TransportFailed)?,
                };
                let resume = turn
                    .native_session
                    .as_ref()
                    .and_then(SessionIdentity::provider_id);
                if turn.native_session.is_some() {
                    require(
                        &observation(profile, version, init.resume_supported),
                        profile,
                        &turn.shape,
                    )
                    .map_err(qualification_diagnostic)?;
                }
                let (id, model, ambiguous) =
                    open_session(&mut pipe, &cli.workspace, &turn.model, resume).await?;
                // Recorded history must not reach a provider the bare ID can't identify.
                if turn.native_session.is_some() && !retained_route(&model, ambiguous) {
                    return Err(Diagnostic::ModelUnavailable);
                }
                if let Some(effort) = reasoning_effort(&turn.request) {
                    set_reasoning_effort(&mut pipe, &id, effort).await?;
                }
                Ok((id, model))
            }
            .await;
            match preflight {
                Ok((session_id, model)) => {
                    let frame = prompt_frame(&session_id, &prompt);
                    if frame.len() > profile.profile.limits.request_bytes {
                        return Err(if pipe.shutdown(budget).await {
                            Diagnostic::RequestLimit
                        } else {
                            Diagnostic::CleanupFailed
                        });
                    }
                    Ok(Box::new(QwenExchange {
                        pipe,
                        session_id,
                        native_session: turn.native_session.clone(),
                        model,
                        prompt: Some(frame),
                        prompt_write: 0,
                        cancel_write: None,
                        operation_id: turn.operation_id,
                        cleanup_budget: budget,
                        ended: false,
                    }) as Box<dyn Exchange>)
                }
                Err(diagnostic) => {
                    if pipe.shutdown(budget).await {
                        Err(diagnostic)
                    } else {
                        Err(Diagnostic::CleanupFailed)
                    }
                }
            }
        })
    }

    fn binds_session_on_first_send(&self) -> bool {
        true
    }

    /// Confirms that a recorded session still resumes. Sends no prompt.
    fn session(&self, setup: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async move {
            let profile = &setup.profile;
            let (ConnectorConfig::Qwen(cli), Some(id), true) =
                (&profile.profile.config, &setup.reference, setup.persistent)
            else {
                return Err(Error::SessionUnavailable);
            };
            let model = &profile.profile.model;
            let mut pipe = CliPipe::spawn(
                launch(profile, &environment(profile)),
                &arguments(model, true),
            )
            .map_err(|_| Error::SessionUnavailable)?;
            let opened = async {
                let init = initialize(&mut pipe).await?;
                let version = match init.version {
                    Some(version) => version,
                    None => fallback_version(profile)
                        .await
                        .ok_or(Diagnostic::TransportFailed)?,
                };
                if !retained_scope(profile, Some(&version), init.resume_supported) {
                    return Err(Diagnostic::CapabilityUnverified);
                }
                open_session(&mut pipe, &cli.workspace, model, Some(id)).await
            }
            .await;
            let cleaned = pipe
                .shutdown(profile.profile.limits.cleanup.default / 2)
                .await;
            match opened {
                Ok((id, model, ambiguous)) if cleaned && retained_route(&model, ambiguous) => {
                    Ok(id)
                }
                _ => Err(Error::SessionUnavailable),
            }
        })
    }

    fn models<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(async move {
            let ConnectorConfig::Qwen(cli) = &profile.profile.config else {
                return Err(Error::ModelListUnavailable);
            };
            let cwd = cli.workspace.to_str().ok_or(Error::ModelListUnavailable)?;
            let mut pipe = CliPipe::spawn(
                launch(profile, &environment(profile)),
                &arguments(&profile.profile.model, false),
            )
            .map_err(|_| Error::ModelListUnavailable)?;
            // An ephemeral session reports the configured models. No prompt is sent.
            let listed = tokio::time::timeout(profile.profile.limits.startup * 3 / 4, async {
                initialize(&mut pipe).await.ok()?;
                let session = request(
                    &mut pipe,
                    2,
                    "session/new",
                    json!({"cwd":cwd,"mcpServers":[]}),
                )
                .await
                .ok()?;
                session["models"]["availableModels"]
                    .as_array()
                    .map(|entries| qwen_models(entries))
            })
            .await
            .ok()
            .flatten();
            let _ = pipe
                .shutdown(profile.profile.limits.cleanup.default / 2)
                .await;
            listed.ok_or(Error::ModelListUnavailable)
        })
    }
}

fn qwen_models(entries: &[Value]) -> Vec<ModelInfo> {
    let mut models: Vec<ModelInfo> = Vec::new();
    for entry in entries {
        // Keep only IDs `open_session` accepts back: bare or `(openai-responses)`.
        let Some(id) = entry["modelId"].as_str() else {
            continue;
        };
        let model = id.strip_suffix("(openai-responses)").unwrap_or(id);
        if model.is_empty() || model.ends_with(')') {
            continue;
        }
        if models.iter().all(|known| known.model != model) {
            models.push(ModelInfo {
                model: model.to_owned(),
                display_name: entry["name"].as_str().map(str::to_owned),
                reasoning: ModelReasoning::Unreported,
            });
        }
    }
    models
}

struct QwenExchange {
    pipe: CliPipe,
    session_id: String,
    native_session: Option<SessionIdentity>,
    model: String,
    prompt: Option<Vec<u8>>,
    prompt_write: usize,
    cancel_write: Option<usize>,
    operation_id: u64,
    cleanup_budget: Duration,
    ended: bool,
}

fn is_prompt_result(frame: &Value) -> bool {
    frame["id"] == PROMPT_ID && frame.get("method").is_none()
}

impl QwenExchange {
    fn permission(&mut self, id: &Value, params: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let option = (params["sessionId"] == self.session_id)
            .then(|| params["options"].as_array())
            .flatten()
            .and_then(|options| {
                options.iter().find_map(|option| {
                    (option["kind"] == "reject_once")
                        .then(|| option["optionId"].as_str().filter(|id| !id.is_empty()))
                        .flatten()
                })
            });
        let outcome = match option {
            Some(option_id) => json!({"outcome":"selected","optionId":option_id}),
            None => json!({"outcome":"cancelled"}),
        };
        self.pipe.queue_control(
            encode(json!({"jsonrpc":"2.0","id":id,"result":{"outcome":outcome}})),
            false,
        )?;
        Ok(ConnectorEventKind::Denied { tool: None })
    }

    fn terminal(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let status = match (frame.get("error"), frame.get("result")) {
            (Some(error), None)
                if error["code"].as_i64().is_some() && error["message"].is_string() =>
            {
                FinalStatus::Failed
            }
            (None, Some(result)) => match result["stopReason"].as_str() {
                Some("end_turn") => FinalStatus::Completed,
                Some("max_tokens" | "max_turn_requests") => FinalStatus::Incomplete,
                Some("refusal") => FinalStatus::Refused,
                Some("cancelled")
                    if self
                        .cancel_write
                        .is_some_and(|sent| self.pipe.last_record_checkpoint() >= sent) =>
                {
                    FinalStatus::Cancelled
                }
                Some("cancelled") => FinalStatus::Failed,
                _ => return Err(Diagnostic::InvalidTerminal),
            },
            _ => return Err(Diagnostic::InvalidTerminal),
        };
        while let Some(bytes) = self.pipe.buffered()? {
            let buffered = decode(&bytes).ok_or(Diagnostic::InvalidTerminal)?;
            if is_prompt_result(&buffered)
                || self.session_update(&buffered).is_some_and(|update| {
                    update["sessionUpdate"] == "agent_message_chunk"
                        && update["content"]["type"] == "text"
                })
            {
                return Err(Diagnostic::InvalidTerminal);
            }
        }
        self.ended = true;
        Ok(ConnectorEventKind::Terminal {
            operation_id: self.operation_id,
            status,
            effective_model: Some(self.model.clone()),
            diagnostic: None,
        })
    }

    fn session_update<'a>(&self, frame: &'a Value) -> Option<&'a Value> {
        let params = &frame["params"];
        (frame["method"] == "session/update"
            && frame.get("id").is_none()
            && params["sessionId"] == self.session_id)
            .then_some(&params["update"])
    }

    fn decode_event(&mut self, frame: &Value) -> Result<ConnectorEventKind, Diagnostic> {
        let method = frame["method"].as_str();
        let params = &frame["params"];
        if let Some(id) = peer_request_id(frame) {
            if method == Some("session/request_permission") {
                return self.permission(id, params);
            }
            reject_method(&mut self.pipe, id)?;
            return Ok(ConnectorEventKind::Other);
        }
        if self.pipe.last_record_checkpoint() < self.prompt_write {
            return Ok(ConnectorEventKind::Other);
        }
        if is_prompt_result(frame) {
            return self.terminal(frame);
        }
        let Some(update) = self.session_update(frame) else {
            return Ok(ConnectorEventKind::Other);
        };
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") if update["content"]["type"] == "text" => {
                let text = update["content"]["text"]
                    .as_str()
                    .ok_or(Diagnostic::InvalidTerminal)?;
                Ok(ConnectorEventKind::Text(text.to_owned()))
            }
            Some("agent_thought_chunk" | "tool_call" | "tool_call_update") => {
                Ok(ConnectorEventKind::Progress)
            }
            _ => Ok(ConnectorEventKind::Other),
        }
    }
}

impl Drop for QwenExchange {
    fn drop(&mut self) {
        // A sent prompt may have changed the recorded history, so keep its ID.
        if self.prompt.is_none()
            && let Some(SessionIdentity::Deferred { provider_id, .. }) = &self.native_session
        {
            let _ = provider_id.set(self.session_id.clone());
        }
    }
}

impl Exchange for QwenExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async move {
            if self.ended {
                return Ok(None);
            }
            if let Some(prompt) = self.prompt.take() {
                if !self.pipe.input_open() {
                    self.ended = true;
                    return Err(Diagnostic::TransportFailed);
                }
                self.pipe.queue_prompt(prompt);
                self.prompt_write = self.pipe.write_checkpoint();
            }
            let record = async {
                let bytes = self.pipe.next().await?.ok_or(Diagnostic::InvalidTerminal)?;
                let frame = decode(&bytes).ok_or(Diagnostic::InvalidTerminal)?;
                let bytes = self.pipe.last_record_bytes();
                let kind = self.decode_event(&frame)?;
                Ok(Some(ConnectorEvent { bytes, kind }))
            }
            .await;
            if matches!(record, Err(Diagnostic::InvalidTerminal)) {
                self.ended = true;
            }
            record
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async move {
            if self.prompt.is_some()
                || self.ended
                || self.cancel_write.is_some()
                || !self.pipe.input_open()
            {
                return;
            }
            if self.pipe.queue_control(
                encode(json!({
                    "jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":self.session_id}
                })),
                true,
            ).is_ok() {
                self.cancel_write = Some(self.pipe.write_checkpoint());
            }
        })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(self.pipe.shutdown(self.cleanup_budget))
    }
}

#[cfg(test)]
mod tests;

const PROFILE_RULES: ProfileRules = ProfileRules {
    config_variable: "QWEN_HOME",
    default_dir: ".qwen",
    extra_login_file: None,
    allow_tools: false,
    unset_default: false,
};

pub(super) fn resolve_config(config: &mut CliConfig) -> Result<(), Error> {
    resolve_cli(config)?;
    restrict_cli(config, &PROFILE_RULES)
}

pub(super) fn launch<'a>(
    profile: &'a ResolvedProfile,
    overlay: &'a [(OsString, OsString)],
) -> ProcessLaunch<'a> {
    let (ConnectorConfig::Qwen(cli) | ConnectorConfig::QwenHeadless(cli)) = &profile.profile.config
    else {
        unreachable!("runtime selected the Qwen connector");
    };
    ProcessLaunch {
        cli,
        limits: &profile.profile.limits,
        overlay,
        final_variable: None,
    }
}

pub(super) fn restriction(policy: &CliPolicy, shape: &TurnShape) -> Option<UnsupportedReason> {
    if shape.has_images()
        || shape.schema
        || shape.mode == Mode::Nonpersistent
        || shape.operation == OperationKind::Compact
    {
        return Some(UnsupportedReason::NoConnectorPath);
    }
    (shape.mode == Mode::Retained && !policy.allow_persistence)
        .then_some(UnsupportedReason::ProfilePolicy)
}

// Recall, isolation and cleanup qualified on stock Qwen Code from this version with this model.
const RETAINED_FLOOR: &str = "0.29.4";
const RETAINED_MODEL: &str = "qwen3.6:35b-a3b";

fn retained_scope(
    profile: &ResolvedProfile,
    version: Option<&str>,
    resume_supported: bool,
) -> bool {
    resume_supported
        && version.is_some_and(|version| qualifies(version, RETAINED_FLOOR))
        && profile.profile.model == RETAINED_MODEL
        && profile
            .policy()
            .is_some_and(|policy| policy.allow_persistence)
}

fn retained_route(observed: &str, ambiguous: bool) -> bool {
    !ambiguous && observed.strip_suffix("(openai-responses)") == Some(RETAINED_MODEL)
}

fn evidence(
    profile: &ResolvedProfile,
    version: Option<&str>,
    resume_supported: bool,
) -> Vec<CapabilityEvidence> {
    let Some(version) = version.filter(|_| retained_scope(profile, version, resume_supported))
    else {
        return Vec::new();
    };
    vec![CapabilityEvidence::verified(
        profile,
        version,
        Mode::Retained,
        &[Capability::NativeSession],
    )]
}

fn observation(
    profile: &ResolvedProfile,
    version: String,
    resume_supported: bool,
) -> ConnectorCheck {
    ConnectorCheck {
        evidence: evidence(profile, Some(&version), resume_supported),
        report: CheckReport {
            provider_version: Some(version),
            ..CheckReport::default()
        },
    }
}

pub(super) fn validate_request(
    request: &crate::Request,
    size: usize,
    limit: usize,
) -> Result<usize, Error> {
    joined_prompt(request, limit)?;
    account_prompt(request, size, limit)
}
