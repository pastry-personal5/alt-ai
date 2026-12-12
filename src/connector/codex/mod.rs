use crate::{
    Capability, CheckReport, ConnectorId, Diagnostic, Error, FinalStatus, ModelInfo, OutputMode,
    Part, ProviderOptions, StageStatus, Usage,
    connector::cli::Version,
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, SessionSetup,
        Task, Turn, WorkerKey,
    },
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode},
    session::SessionIdentity,
    transport::{CliPipe, ProcessLaunch},
};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::time::{Instant, timeout, timeout_at};

mod catalog;
mod configuration;
mod policy;
mod pool;
mod readiness;
mod turn;
mod worker;

pub(super) use configuration::{launch, resolve_config, validate_message};
use policy::{Conversation, PrepareError, Thread};
use pool::{MAX_TURNS, Pool};
use readiness::{
    OPTION_MODES, authentication, list_models, model_status, option_features, qualified,
};
use turn::Items;
use worker::{Message, Worker};

// A `None` model launches without the restricted catalog, for listing only.
type Launch = dyn for<'a> Fn(&'a ResolvedProfile, Option<&'a str>) -> Task<'a, Result<Worker, Diagnostic>>
    + Send
    + Sync;

pub(crate) struct Codex {
    launch: Arc<Launch>,
    pool: Arc<Pool>,
}

impl Default for Codex {
    fn default() -> Self {
        Self {
            launch: Arc::new(launch_worker),
            pool: Arc::default(),
        }
    }
}

fn launch_worker<'a>(
    profile: &'a ResolvedProfile,
    model: Option<&'a str>,
) -> Task<'a, Result<Worker, Diagnostic>> {
    Box::pin(async move {
        let catalog = match model {
            Some(model) => Some(catalog::Catalog::new(profile, model).await?),
            None => None,
        };
        let path = match &catalog {
            Some(catalog) => Some(catalog.path().ok_or(Diagnostic::ToolUnavailable)?),
            None => None,
        };
        let args = policy::launch_args(profile, path);
        let pipe =
            CliPipe::spawn(launch(profile, &[]), &args).map_err(|_| Diagnostic::TransportFailed)?;
        Ok(Worker::new(pipe, catalog))
    })
}

impl Connector for Codex {
    fn id(&self) -> ConnectorId {
        ConnectorId::CodexAppServer
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async move {
            let limits = &profile.profile.limits;
            let start = Instant::now();
            let deadline = start + limits.startup * 3 / 4;
            let mut report = CheckReport {
                transport: StageStatus::Failed,
                ..Default::default()
            };
            if let Ok(Ok(mut worker)) = timeout_at(
                deadline,
                (self.launch)(profile, Some(&profile.profile.model)),
            )
            .await
            {
                let _ = timeout_at(deadline, async {
                    worker.initialize().await.ok()?;
                    report.transport = StageStatus::Passed;
                    report.provider_version =
                        worker.version.as_ref().map(|(value, _)| value.clone());
                    if let Ok(account) = worker
                        .call("account/read", json!({"refreshToken":false}))
                        .await
                        .ok()?
                    {
                        report.authentication = authentication(&account);
                    }
                    report.model = model_status(&mut worker, &profile.profile.model).await;
                    Some(())
                })
                .await;
                let budget = (start + limits.startup - limits.startup / 16)
                    .saturating_duration_since(Instant::now())
                    .min(limits.cleanup.default / 2);
                let _ = timeout(budget, worker.shutdown(budget)).await;
            }
            report.tools = policy::tools(
                profile,
                report.provider_version.as_deref().and_then(Version::parse),
            );
            let evidence = report
                .provider_version
                .as_deref()
                .into_iter()
                .filter(|_| {
                    report.authentication == StageStatus::Passed
                        && report.model == StageStatus::Passed
                })
                .flat_map(|version| {
                    OPTION_MODES
                        .iter()
                        .filter(move |&&(mode, features)| {
                            qualified(
                                profile,
                                Some(version),
                                &profile.profile.model,
                                mode,
                                features,
                            )
                        })
                        .map(move |&(mode, features)| {
                            CapabilityEvidence::verified(profile, version, mode, features)
                        })
                })
                .collect();
            ConnectorCheck { report, evidence }
        })
    }

    fn models<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(async move {
            let limits = &profile.profile.limits;
            let start = Instant::now();
            let deadline = start + limits.startup * 3 / 4;
            let mut worker = timeout_at(deadline, (self.launch)(profile, None))
                .await
                .ok()
                .and_then(Result::ok)
                .ok_or(Error::ModelListUnavailable)?;
            let listed = timeout_at(deadline, async {
                worker.initialize().await.ok()?;
                list_models(&mut worker).await
            })
            .await
            .ok()
            .flatten();
            let budget = (start + limits.startup - limits.startup / 16)
                .saturating_duration_since(Instant::now())
                .min(limits.cleanup.default / 2);
            let _ = timeout(budget, worker.shutdown(budget)).await;
            listed.ok_or(Error::ModelListUnavailable)
        })
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let started = Instant::now();
            let key = turn.worker_key();
            let limits = &turn.profile.profile.limits;
            let filesystem = policy::config(&turn.profile).filesystem.is_some();
            let cleanup = limits
                .cleanup
                .choose(turn.request.limits.cleanup)
                .map_err(|_| Diagnostic::TransportFailed)?;
            let features = option_features(&turn);
            let retained = turn.native_session.is_some();
            let mut idle = if retained {
                None
            } else {
                self.pool.checkout(&key).await
            };
            let (mut worker, thread, reused) = loop {
                let mut checked = idle.take();
                // A partial record from idle draining can exceed this turn's limits.
                if let Some(worker) = &mut checked
                    && worker.begin(limits).is_err()
                {
                    let _ = worker.shutdown(cleanup / 2).await;
                    checked = None;
                }
                let reused = checked.is_some();
                let mut worker = match checked {
                    Some(worker) => worker,
                    None => {
                        let mut worker = (self.launch)(&turn.profile, Some(&turn.model)).await?;
                        if let Err(error) = worker.initialize().await {
                            let _ = worker.shutdown(cleanup / 2).await;
                            return Err(error);
                        }
                        worker
                    }
                };
                if !matches!(
                    policy::tools(&turn.profile, worker.version.as_ref().map(|(_, v)| *v)),
                    StageStatus::Passed | StageStatus::Inapplicable
                ) {
                    let _ = worker.shutdown(cleanup / 2).await;
                    return Err(Diagnostic::ToolUnavailable);
                }
                let observed = worker.version.as_ref().map(|(value, _)| value.as_str());
                let mode = if retained {
                    Mode::Retained
                } else {
                    Mode::OneShot
                };
                if !features.is_empty()
                    && !qualified(&turn.profile, observed, &turn.model, mode, &features)
                {
                    let _ = worker.shutdown(cleanup / 2).await;
                    return Err(Diagnostic::CapabilityUnverified);
                }
                let conversation = match &turn.native_session {
                    None => Conversation::Ephemeral,
                    Some(session) => match session.provider_id() {
                        Some(id) => Conversation::Resume(id),
                        None if !turn.compact => Conversation::Retained,
                        None => {
                            let _ = worker.shutdown(cleanup / 2).await;
                            return Err(Diagnostic::CapabilityUnverified);
                        }
                    },
                };
                match policy::prepare(&mut worker, &turn.profile, &turn.model, conversation).await {
                    Ok(thread) => break (worker, thread, reused),
                    Err(error) => {
                        let diagnostic = match error {
                            PrepareError::BeforeThread
                                if policy::unsafe_preparation(&worker, &turn.profile, None) =>
                            {
                                Diagnostic::ToolUnavailable
                            }
                            PrepareError::BeforeThread if reused => {
                                let _ = worker.shutdown(cleanup / 2).await;
                                continue;
                            }
                            PrepareError::BeforeThread => Diagnostic::TransportFailed,
                            PrepareError::Rejected(diagnostic) => diagnostic,
                        };
                        let _ = worker.shutdown(cleanup / 2).await;
                        return Err(diagnostic);
                    }
                }
            };
            tracing::debug!(
                operation_id = turn.operation_id,
                reused,
                turns = worker.turns,
                preparation_ms = started.elapsed().as_millis() as u64,
                "Codex worker prepared"
            );
            let params = match turn_params(&turn, &thread).and_then(|params| {
                if !features.is_empty() {
                    worker.check_prompt_size(
                        turn_method(turn.compact),
                        &params,
                        limits.request_bytes,
                    )?;
                }
                Ok(params)
            }) {
                Ok(params) => params,
                Err(error) => {
                    let _ = worker.shutdown(cleanup / 2).await;
                    return Err(error);
                }
            };
            Ok(Box::new(CodexExchange {
                worker: Some(worker),
                params: Some(params),
                pool: Arc::clone(&self.pool),
                key,
                thread,
                turn,
                cleanup,
                filesystem,
                start: None,
                interrupt: None,
                turn_id: None,
                approvals: None,
                error: None,
                stopping: false,
                reusable: !retained,
                compacted: false,
                compact_accepted: false,
                qualified_mode: !features.is_empty(),
                model_unverified: false,
                terminal: None,
                ended: false,
                early: VecDeque::new(),
                ready: VecDeque::new(),
                items: Items::default(),
            }) as Box<dyn Exchange>)
        })
    }

    fn binds_session_on_first_send(&self) -> bool {
        true
    }

    fn session(&self, setup: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async move {
            if !setup.persistent {
                return Err(Error::SessionUnavailable);
            }
            let profile = &setup.profile;
            let model = &profile.profile.model;
            let mut worker = (self.launch)(profile, Some(model))
                .await
                .map_err(|_| Error::SessionUnavailable)?;
            let opened = async {
                worker
                    .initialize()
                    .await
                    .map_err(|_| Error::SessionUnavailable)?;
                let observed = worker.version.as_ref().map(|(value, _)| value.as_str());
                if !qualified(
                    profile,
                    observed,
                    model,
                    Mode::Retained,
                    &[Capability::NativeSession],
                ) {
                    return Err(Error::SessionUnavailable);
                }
                let conversation = setup
                    .reference
                    .as_deref()
                    .map_or(Conversation::Retained, Conversation::Resume);
                policy::prepare(&mut worker, profile, model, conversation)
                    .await
                    .map(|thread| thread.id)
                    .map_err(|_| Error::SessionUnavailable)
            }
            .await;
            if !worker
                .shutdown(profile.profile.limits.cleanup.default / 2)
                .await
            {
                return Err(Error::SessionUnavailable);
            }
            opened
        })
    }
}

fn turn_params(turn: &Turn, thread: &Thread) -> Result<Value, Diagnostic> {
    if turn.compact {
        return Ok(json!({"threadId":thread.id}));
    }
    let mut input = Vec::new();
    for message in &turn.request.messages {
        for part in &message.parts {
            input.push(match part {
                Part::Text(text) => json!({"type":"text","text":text}),
                Part::Image { media_type, bytes }
                    if crate::media::is_png(media_type, bytes) =>
                {
                    json!({"type":"image","url":format!("data:image/png;base64,{}", crate::media::base64(bytes))})
                }
                Part::Image { .. } => return Err(Diagnostic::CapabilityUnverified),
            });
        }
    }
    let mut params = json!({"threadId":thread.id,"input":input});
    if let OutputMode::JsonSchema(schema) = &turn.request.output {
        params["outputSchema"] = schema.clone();
    }
    if let ProviderOptions::Codex {
        reasoning_effort: Some(effort),
        ..
    } = turn.request.options
    {
        params["effort"] = json!(match effort {
            crate::ReasoningEffort::Low => "low",
            crate::ReasoningEffort::Medium => "medium",
            crate::ReasoningEffort::High => "high",
            crate::ReasoningEffort::ExtraHigh => "xhigh",
        });
    }
    Ok(params)
}

fn turn_method(compact: bool) -> &'static str {
    if compact {
        "thread/compact/start"
    } else {
        "turn/start"
    }
}

struct CodexExchange {
    worker: Option<Worker>,
    params: Option<Value>,
    pool: Arc<Pool>,
    key: WorkerKey,
    thread: Thread,
    turn: Turn,
    cleanup: Duration,
    filesystem: bool,
    start: Option<u64>,
    interrupt: Option<u64>,
    turn_id: Option<String>,
    approvals: Option<Value>,
    error: Option<Diagnostic>,
    stopping: bool,
    reusable: bool,
    compacted: bool,
    compact_accepted: bool,
    qualified_mode: bool,
    model_unverified: bool,
    terminal: Option<FinalStatus>,
    ended: bool,
    early: VecDeque<Message>,
    ready: VecDeque<ConnectorEventKind>,
    items: Items,
}

impl CodexExchange {
    fn dispatch(&mut self) -> Result<(), Diagnostic> {
        self.start = Some(self.worker.as_mut().expect("active worker").request(
            turn_method(self.turn.compact),
            self.params.take().expect("one dispatch"),
        )?);
        Ok(())
    }

    fn complete(
        &mut self,
        status: FinalStatus,
        diagnostic: Option<Diagnostic>,
    ) -> ConnectorEventKind {
        self.terminal = Some(status);
        ConnectorEventKind::Terminal {
            operation_id: self.turn.operation_id,
            status,
            effective_model: Some(self.thread.model.clone()),
            diagnostic,
        }
    }

    fn approval_record(&mut self, id: Value) -> ConnectorEventKind {
        self.reusable = false;
        self.approvals = Some(id);
        ConnectorEventKind::Approval {
            eligible: false,
            tool: String::new(),
        }
    }

    fn queue_interrupt(&mut self) {
        if let (true, None, None, Some(turn)) =
            (self.stopping, self.interrupt, self.terminal, &self.turn_id)
            && let Ok(id) = self.worker.as_mut().expect("active worker").request(
                "turn/interrupt",
                json!({"threadId":self.thread.id,"turnId":turn}),
            )
        {
            self.interrupt = Some(id);
        }
    }

    fn buffered_tail(&mut self) -> Result<Option<ConnectorEvent>, Diagnostic> {
        let worker = self.worker.as_mut().expect("active worker");
        let Some(message) = worker.buffered()? else {
            return Ok(None);
        };
        if let Message::Response { id, bytes, .. } = &message
            && Some(*id) == self.interrupt
        {
            return Ok(Some(ConnectorEvent {
                bytes: *bytes,
                kind: ConnectorEventKind::Other,
            }));
        }
        let Message::Notification {
            method,
            params,
            bytes,
        } = &message
        else {
            return Err(Diagnostic::InvalidTerminal);
        };
        if policy::unsafe_message(
            &message,
            Some(&self.thread.id),
            &policy::config(&self.turn.profile).cli.policy.allowed_tools,
            self.filesystem,
        ) {
            return Ok(Some(ConnectorEvent {
                bytes: *bytes,
                kind: ConnectorEventKind::Violation,
            }));
        }
        let terminal =
            method == "turn/completed" && params["turn"]["id"].as_str() == self.turn_id.as_deref();
        let late_item = matches!(
            method.as_str(),
            "item/started" | "item/completed" | "item/agentMessage/delta" | "model/rerouted"
        ) && params["turnId"].as_str() == self.turn_id.as_deref();
        if params["threadId"] == self.thread.id && (terminal || late_item) {
            return Err(Diagnostic::InvalidTerminal);
        }
        Ok(Some(ConnectorEvent {
            bytes: *bytes,
            kind: ConnectorEventKind::Other,
        }))
    }

    async fn read_next(&mut self) -> Result<Option<ConnectorEvent>, Diagnostic> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        if let Some(kind) = self.ready.pop_front() {
            return Ok(Some(ConnectorEvent { bytes: 0, kind }));
        }
        if self.terminal.is_some() || (self.stopping && self.start.is_none()) {
            if self.qualified_mode
                && let Some(record) = self.buffered_tail()?
            {
                return Ok(Some(record));
            }
            self.ended = true;
            return Ok(None);
        }
        if self.start.is_none() {
            self.dispatch()?;
        }
        loop {
            let message = if self.turn_id.is_some() || self.compact_accepted {
                self.early.pop_front()
            } else {
                None
            };
            let message = match message {
                Some(message) => message,
                None => self
                    .worker
                    .as_mut()
                    .expect("active worker")
                    .recv()
                    .await?
                    .ok_or(Diagnostic::TransportFailed)?,
            };
            let (bytes, kind) = match message {
                Message::Request { id, bytes } => (bytes, self.approval_record(id)),
                Message::Response { id, result, bytes } if Some(id) == self.start => {
                    let kind = match result {
                        Ok(value) if !self.turn.compact => {
                            let id = value["turn"]["id"]
                                .as_str()
                                .filter(|id| !id.is_empty())
                                .ok_or(Diagnostic::InvalidTerminal)?;
                            self.turn_id = Some(id.to_owned());
                            // Drain early messages before deciding whether to interrupt.
                            if self.early.is_empty() {
                                self.queue_interrupt();
                            }
                            ConnectorEventKind::Accepted
                        }
                        Ok(value) if self.turn.compact && value.is_object() => {
                            self.compact_accepted = true;
                            ConnectorEventKind::Accepted
                        }
                        Ok(_) => return Err(Diagnostic::InvalidTerminal),
                        Err(_) => {
                            // An explicitly rejected first turn leaves no reloadable history.
                            if !self.early.iter().any(|message| matches!(message,
                                Message::Notification { method, params, .. }
                                    if params["threadId"] == self.thread.id
                                        && (method.starts_with("turn/") || params["turnId"].is_string())
                            )) {
                                self.start = None;
                            }
                            self.complete(FinalStatus::Failed, None)
                        }
                    };
                    (bytes, kind)
                }
                Message::Response { id, bytes, .. } if Some(id) == self.interrupt => {
                    (bytes, ConnectorEventKind::Other)
                }
                Message::Response { .. } => return Err(Diagnostic::InvalidTerminal),
                Message::Notification {
                    method,
                    params,
                    bytes,
                } => {
                    if policy::unsafe_notification(
                        &method,
                        &params,
                        Some(&self.thread.id),
                        self.filesystem,
                    ) {
                        self.reusable = false;
                        (bytes, ConnectorEventKind::Violation)
                    } else if self.compact_accepted
                        && method == "turn/started"
                        && params["threadId"] == self.thread.id
                        && self.turn_id.is_none()
                    {
                        let id = params["turn"]["id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or(Diagnostic::InvalidTerminal)?;
                        self.turn_id = Some(id.to_owned());
                        if self.early.is_empty() {
                            self.queue_interrupt();
                        }
                        (bytes, ConnectorEventKind::Progress)
                    } else if self.turn_id.is_none() && !self.compact_accepted {
                        self.early.push_back(Message::Notification {
                            method,
                            params,
                            bytes,
                        });
                        tokio::task::consume_budget().await;
                        continue;
                    } else {
                        let kind = self.notification(&method, &params)?;
                        if self.early.is_empty() {
                            self.queue_interrupt();
                        }
                        (bytes, kind)
                    }
                }
            };
            return Ok(Some(ConnectorEvent { bytes, kind }));
        }
    }

    fn notification(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Result<ConnectorEventKind, Diagnostic> {
        if params["threadId"] != self.thread.id {
            return Ok(ConnectorEventKind::Other);
        }
        let turn = if method == "turn/completed" {
            &params["turn"]["id"]
        } else {
            &params["turnId"]
        };
        if self.turn_id.is_none() || turn.as_str() != self.turn_id.as_deref() {
            return Ok(ConnectorEventKind::Other);
        }
        Ok(match method {
            "item/agentMessage/delta" => {
                self.items.delta(params, &mut self.ready)?;
                self.ready
                    .pop_front()
                    .unwrap_or(ConnectorEventKind::Progress)
            }
            "item/started" | "item/completed" => {
                let item = &params["item"];
                let completed = method == "item/completed";
                if item["type"] == "agentMessage" {
                    self.items.message(
                        item,
                        completed,
                        matches!(self.turn.request.output, OutputMode::JsonSchema(_)),
                        &mut self.ready,
                    )?;
                    self.ready
                        .pop_front()
                        .unwrap_or(ConnectorEventKind::Progress)
                } else if self.turn.compact && item["type"] == "contextCompaction" {
                    if !item["id"].as_str().is_some_and(|id| !id.is_empty()) {
                        return Err(Diagnostic::InvalidTerminal);
                    }
                    self.compacted |= completed;
                    ConnectorEventKind::Progress
                } else {
                    let allowed = &policy::config(&self.turn.profile).cli.policy.allowed_tools;
                    let record = turn::tool_record(item, completed, allowed, self.filesystem)?;
                    self.reusable &= !matches!(
                        &record,
                        ConnectorEventKind::Violation | ConnectorEventKind::Denied { .. }
                    );
                    record
                }
            }
            "thread/tokenUsage/updated" if self.turn.native_session.is_none() => {
                let total = &params["tokenUsage"]["total"];
                let input_tokens = total["inputTokens"].as_u64();
                let output_tokens = total["outputTokens"].as_u64();
                if input_tokens.is_some() || output_tokens.is_some() {
                    ConnectorEventKind::UsageSnapshot(Usage {
                        input_tokens,
                        output_tokens,
                    })
                } else {
                    ConnectorEventKind::Other
                }
            }
            "model/rerouted" => {
                let model = params["toModel"]
                    .as_str()
                    .filter(|model| !model.trim().is_empty());
                self.model_unverified |= model != Some(self.turn.model.as_str());
                if let Some(model) = model {
                    self.thread.model = model.to_owned();
                }
                ConnectorEventKind::Progress
            }
            "turn/completed" => {
                // The turn ended even if its terminal is invalid, so never interrupt it.
                self.terminal = Some(FinalStatus::Failed);
                let (status, mut diagnostic) = turn::terminal(&params["turn"])?;
                if status == FinalStatus::Completed {
                    if self.qualified_mode && self.model_unverified {
                        diagnostic = Some(Diagnostic::ModelUnavailable);
                    }
                    if !self.items.finished() || (self.turn.compact && !self.compacted) {
                        return Err(Diagnostic::InvalidTerminal);
                    }
                    if diagnostic.is_none()
                        && matches!(self.turn.request.output, OutputMode::JsonSchema(_))
                        && let Some(value) = self.items.structured()
                    {
                        let terminal = self.complete(status, diagnostic);
                        self.ready.push_back(terminal);
                        return Ok(ConnectorEventKind::Structured(value));
                    }
                }
                self.complete(status, diagnostic)
            }
            "error" | "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                ConnectorEventKind::Progress
            }
            _ => ConnectorEventKind::Other,
        })
    }
}

impl Drop for CodexExchange {
    fn drop(&mut self) {
        if self.start.is_some()
            && let Some(SessionIdentity::Deferred { provider_id, .. }) = &self.turn.native_session
        {
            // The session reservation outlives the exchange. Keep the identity
            // whenever the turn may have changed provider history.
            let _ = provider_id.set(self.thread.id.clone());
        }
    }
}

impl Exchange for CodexExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            let result = self.read_next().await;
            self.reusable &= result.is_ok();
            result
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async {
            self.reusable = false;
            self.stopping = true;
            if self.early.is_empty() {
                self.queue_interrupt();
            }
        })
    }

    fn approval(&mut self, _: bool) {
        if let Some(id) = self.approvals.take() {
            self.error = self.worker.as_mut().expect("active worker").deny(id).err();
        }
    }

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async {
            let Some(worker) = &mut self.worker else {
                return true;
            };
            if self.reusable
                && self.ended
                && self.terminal == Some(FinalStatus::Completed)
                && worker.turns < MAX_TURNS
                && worker.input_open()
                && pool::unsubscribe(
                    worker,
                    &self.thread.id,
                    &policy::config(&self.turn.profile).cli.policy.allowed_tools,
                    self.filesystem,
                    self.cleanup,
                )
                .await
                && worker.begin(&self.turn.profile.profile.limits).is_ok()
            {
                let worker = self.worker.take().expect("active worker");
                self.pool.park(
                    self.key.clone(),
                    worker,
                    policy::config(&self.turn.profile)
                        .cli
                        .policy
                        .allowed_tools
                        .clone(),
                    self.filesystem,
                );
                return true;
            }
            worker.shutdown(self.cleanup / 2).await
        })
    }
}

#[cfg(test)]
mod tests;
