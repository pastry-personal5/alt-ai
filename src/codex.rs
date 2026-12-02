use crate::{
    Capability, CheckReport, Diagnostic, Error, FinalStatus, OutputMode, Part, ProviderOptions,
    StageStatus, Transport, Usage,
    profile::{ResolvedProfile, SessionIdentity, Version},
    runtime::{
        Adapter, AdapterCheck, Evidence, Exchange, Mode, Record, RecordKind, SessionWork, Task,
        Work, WorkerKey,
    },
    transport::CliPipe,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::time::{Instant, timeout, timeout_at};

mod catalog;
mod policy;
mod pool;
mod turn;
mod worker;

use policy::{Conversation, PrepareError, Thread};
use pool::{MAX_TURNS, Pool};
use turn::Items;
use worker::{Message, Worker};

type Launch = dyn for<'a> Fn(&'a ResolvedProfile, &'a str) -> Task<'a, Result<Worker, Diagnostic>>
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
    model: &'a str,
) -> Task<'a, Result<Worker, Diagnostic>> {
    Box::pin(async move {
        let catalog = catalog::Catalog::new(profile, model).await?;
        let path = catalog.path().ok_or(Diagnostic::ToolUnavailable)?;
        let args = policy::launch_args(profile, Some(path));
        let pipe = CliPipe::spawn(profile, &args, &[]).map_err(|_| Diagnostic::TransportFailed)?;
        Ok(Worker::new(pipe, Some(catalog)))
    })
}

// Qualified on App Server 0.172.0 with the restricted model catalog.
const OPTION_MODES: &[(Mode, &[Capability])] = &[
    (Mode::OneShot, &[Capability::StructuredOutput]),
    (Mode::OneShot, &[Capability::ImageInput]),
    (Mode::Retained, &[Capability::NativeSession]),
    (
        Mode::Retained,
        &[Capability::NativeSession, Capability::Compaction],
    ),
];

fn qualified(
    profile: &ResolvedProfile,
    version: Option<&str>,
    model: &str,
    mode: Mode,
    features: &[Capability],
) -> bool {
    let config = policy::config(profile);
    version == Some("0.172.0")
        && model == "gpt-5.6-luna"
        && config.filesystem.is_none()
        && config.cli.policy.allowed_tools.is_empty()
        && (mode != Mode::Retained || config.cli.policy.allow_persistence)
        && OPTION_MODES.contains(&(mode, features))
}

fn option_features(work: &Work) -> Vec<Capability> {
    let mut features = Vec::new();
    if matches!(work.request.output, OutputMode::JsonSchema(_)) {
        features.push(Capability::StructuredOutput);
    }
    if work
        .request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, Part::Image { .. }))
    {
        features.push(Capability::ImageInput);
    }
    if work.native_session.is_some() {
        features.push(Capability::NativeSession);
    }
    if work.compact {
        features.push(Capability::Compaction);
    }
    features
}

impl Adapter for Codex {
    fn transport(&self) -> Transport {
        Transport::CodexAppServer
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, AdapterCheck> {
        Box::pin(async move {
            let limits = &profile.profile.limits;
            let start = Instant::now();
            let deadline = start + limits.startup * 3 / 4;
            let mut report = CheckReport {
                transport: StageStatus::Failed,
                ..Default::default()
            };
            if let Ok(Ok(mut worker)) =
                timeout_at(deadline, (self.launch)(profile, &profile.profile.model)).await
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
                            Evidence::verified(profile, version, mode, features)
                        })
                })
                .collect();
            AdapterCheck { report, evidence }
        })
    }

    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let started = Instant::now();
            let key = work.worker_key();
            let limits = &work.profile.profile.limits;
            let filesystem = policy::config(&work.profile).filesystem.is_some();
            let cleanup = limits
                .cleanup
                .choose(work.request.limits.cleanup)
                .map_err(|_| Diagnostic::TransportFailed)?;
            let features = option_features(&work);
            let retained = work.native_session.is_some();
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
                        let mut worker = (self.launch)(&work.profile, &work.model).await?;
                        if let Err(error) = worker.initialize().await {
                            let _ = worker.shutdown(cleanup / 2).await;
                            return Err(error);
                        }
                        worker
                    }
                };
                if !matches!(
                    policy::tools(&work.profile, worker.version.as_ref().map(|(_, v)| *v)),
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
                    && !qualified(&work.profile, observed, &work.model, mode, &features)
                {
                    let _ = worker.shutdown(cleanup / 2).await;
                    return Err(Diagnostic::CapabilityUnverified);
                }
                let conversation = match &work.native_session {
                    None => Conversation::Ephemeral,
                    Some(session) => match session.provider_id() {
                        Some(id) => Conversation::Resume(id),
                        None if !work.compact => Conversation::Retained,
                        None => {
                            let _ = worker.shutdown(cleanup / 2).await;
                            return Err(Diagnostic::CapabilityUnverified);
                        }
                    },
                };
                match policy::prepare(&mut worker, &work.profile, &work.model, conversation).await {
                    Ok(thread) => break (worker, thread, reused),
                    Err(error) => {
                        let diagnostic = match error {
                            PrepareError::BeforeThread
                                if policy::unsafe_preparation(&worker, &work.profile, None) =>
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
                operation_id = work.operation_id,
                reused,
                turns = worker.turns,
                preparation_ms = started.elapsed().as_millis() as u64,
                "Codex worker prepared"
            );
            let params = match turn_params(&work, &thread).and_then(|params| {
                if !features.is_empty() {
                    worker.check_prompt_size(
                        turn_method(work.compact),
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
                work,
                cleanup,
                filesystem,
                start: None,
                interrupt: None,
                turn: None,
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

    fn session(&self, work: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async move {
            if !work.persistent {
                return Err(Error::SessionUnavailable);
            }
            let profile = &work.profile;
            let model = &profile.profile.model;
            let mut worker = (self.launch)(profile, model)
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
                let conversation = work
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

fn authentication(value: &Value) -> StageStatus {
    match (value["requiresOpenaiAuth"].as_bool(), &value["account"]) {
        (Some(false), _) => StageStatus::Passed,
        (Some(true), Value::Null) => StageStatus::Failed,
        (_, account)
            if matches!(
                account["type"].as_str(),
                Some("apiKey" | "amazonBedrock" | "gcp")
            ) =>
        {
            StageStatus::Passed
        }
        (_, account)
            if account["type"] == "chatgpt"
                && account["email"].as_str().is_some_and(|s| !s.is_empty())
                && account["planType"].is_string() =>
        {
            StageStatus::Passed
        }
        _ => StageStatus::Unknown,
    }
}

async fn model_status(worker: &mut Worker, model: &str) -> StageStatus {
    let mut cursor = Value::Null;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..10 {
        let Ok(Ok(page)) = worker.call("model/list", json!({"cursor":cursor})).await else {
            break;
        };
        let Some(models) = page["data"].as_array() else {
            break;
        };
        if models.iter().any(|entry| entry["model"] == model) {
            return StageStatus::Passed;
        }
        let Some(next) = page["nextCursor"].as_str().filter(|next| !next.is_empty()) else {
            break;
        };
        if !seen.insert(next.to_owned()) {
            break;
        }
        cursor = Value::String(next.to_owned());
    }
    StageStatus::Unknown
}

fn turn_params(work: &Work, thread: &Thread) -> Result<Value, Diagnostic> {
    if work.compact {
        return Ok(json!({"threadId":thread.id}));
    }
    let mut input = Vec::new();
    for message in &work.request.messages {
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
    if let OutputMode::JsonSchema(schema) = &work.request.output {
        params["outputSchema"] = schema.clone();
    }
    if let ProviderOptions::Codex {
        reasoning_effort: Some(effort),
        ..
    } = work.request.options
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
    work: Work,
    cleanup: Duration,
    filesystem: bool,
    start: Option<u64>,
    interrupt: Option<u64>,
    turn: Option<String>,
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
    ready: VecDeque<RecordKind>,
    items: Items,
}

impl CodexExchange {
    fn dispatch(&mut self) -> Result<(), Diagnostic> {
        self.start = Some(self.worker.as_mut().expect("active worker").request(
            turn_method(self.work.compact),
            self.params.take().expect("one dispatch"),
        )?);
        Ok(())
    }

    fn complete(&mut self, status: FinalStatus, diagnostic: Option<Diagnostic>) -> RecordKind {
        self.terminal = Some(status);
        RecordKind::Terminal {
            operation_id: self.work.operation_id,
            status,
            effective_model: Some(self.thread.model.clone()),
            diagnostic,
        }
    }

    fn approval_record(&mut self, id: Value) -> RecordKind {
        self.reusable = false;
        self.approvals = Some(id);
        RecordKind::Approval {
            eligible: false,
            tool: String::new(),
        }
    }

    fn queue_interrupt(&mut self) {
        if let (true, None, None, Some(turn)) =
            (self.stopping, self.interrupt, self.terminal, &self.turn)
            && let Ok(id) = self.worker.as_mut().expect("active worker").request(
                "turn/interrupt",
                json!({"threadId":self.thread.id,"turnId":turn}),
            )
        {
            self.interrupt = Some(id);
        }
    }

    fn buffered_tail(&mut self) -> Result<Option<Record>, Diagnostic> {
        let worker = self.worker.as_mut().expect("active worker");
        let Some(message) = worker.buffered()? else {
            return Ok(None);
        };
        if let Message::Response { id, bytes, .. } = &message
            && Some(*id) == self.interrupt
        {
            return Ok(Some(Record {
                bytes: *bytes,
                kind: RecordKind::Other,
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
            &policy::config(&self.work.profile).cli.policy.allowed_tools,
            self.filesystem,
        ) {
            return Ok(Some(Record {
                bytes: *bytes,
                kind: RecordKind::Violation,
            }));
        }
        let terminal =
            method == "turn/completed" && params["turn"]["id"].as_str() == self.turn.as_deref();
        let late_item = matches!(
            method.as_str(),
            "item/started" | "item/completed" | "item/agentMessage/delta" | "model/rerouted"
        ) && params["turnId"].as_str() == self.turn.as_deref();
        if params["threadId"] == self.thread.id && (terminal || late_item) {
            return Err(Diagnostic::InvalidTerminal);
        }
        Ok(Some(Record {
            bytes: *bytes,
            kind: RecordKind::Other,
        }))
    }

    async fn read_next(&mut self) -> Result<Option<Record>, Diagnostic> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        if let Some(kind) = self.ready.pop_front() {
            return Ok(Some(Record { bytes: 0, kind }));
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
            let message = if self.turn.is_some() || self.compact_accepted {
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
                        Ok(value) if !self.work.compact => {
                            let id = value["turn"]["id"]
                                .as_str()
                                .filter(|id| !id.is_empty())
                                .ok_or(Diagnostic::InvalidTerminal)?;
                            self.turn = Some(id.to_owned());
                            // Drain early messages before deciding whether to interrupt.
                            if self.early.is_empty() {
                                self.queue_interrupt();
                            }
                            RecordKind::Accepted
                        }
                        Ok(value) if self.work.compact && value.is_object() => {
                            self.compact_accepted = true;
                            RecordKind::Accepted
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
                    (bytes, RecordKind::Other)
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
                        (bytes, RecordKind::Violation)
                    } else if self.compact_accepted
                        && method == "turn/started"
                        && params["threadId"] == self.thread.id
                        && self.turn.is_none()
                    {
                        let id = params["turn"]["id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or(Diagnostic::InvalidTerminal)?;
                        self.turn = Some(id.to_owned());
                        if self.early.is_empty() {
                            self.queue_interrupt();
                        }
                        (bytes, RecordKind::Progress)
                    } else if self.turn.is_none() && !self.compact_accepted {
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
            return Ok(Some(Record { bytes, kind }));
        }
    }

    fn notification(&mut self, method: &str, params: &Value) -> Result<RecordKind, Diagnostic> {
        if params["threadId"] != self.thread.id {
            return Ok(RecordKind::Other);
        }
        let turn = if method == "turn/completed" {
            &params["turn"]["id"]
        } else {
            &params["turnId"]
        };
        if self.turn.is_none() || turn.as_str() != self.turn.as_deref() {
            return Ok(RecordKind::Other);
        }
        Ok(match method {
            "item/agentMessage/delta" => {
                self.items.delta(params, &mut self.ready)?;
                self.ready.pop_front().unwrap_or(RecordKind::Progress)
            }
            "item/started" | "item/completed" => {
                let item = &params["item"];
                let completed = method == "item/completed";
                if item["type"] == "agentMessage" {
                    self.items.message(
                        item,
                        completed,
                        matches!(self.work.request.output, OutputMode::JsonSchema(_)),
                        &mut self.ready,
                    )?;
                    self.ready.pop_front().unwrap_or(RecordKind::Progress)
                } else if self.work.compact && item["type"] == "contextCompaction" {
                    if !item["id"].as_str().is_some_and(|id| !id.is_empty()) {
                        return Err(Diagnostic::InvalidTerminal);
                    }
                    self.compacted |= completed;
                    RecordKind::Progress
                } else {
                    let allowed = &policy::config(&self.work.profile).cli.policy.allowed_tools;
                    let record = turn::tool_record(item, completed, allowed, self.filesystem)?;
                    self.reusable &=
                        !matches!(&record, RecordKind::Violation | RecordKind::Denied { .. });
                    record
                }
            }
            "thread/tokenUsage/updated" if self.work.native_session.is_none() => {
                let total = &params["tokenUsage"]["total"];
                let input_tokens = total["inputTokens"].as_u64();
                let output_tokens = total["outputTokens"].as_u64();
                if input_tokens.is_some() || output_tokens.is_some() {
                    RecordKind::UsageSnapshot(Usage {
                        input_tokens,
                        output_tokens,
                    })
                } else {
                    RecordKind::Other
                }
            }
            "model/rerouted" => {
                let model = params["toModel"]
                    .as_str()
                    .filter(|model| !model.trim().is_empty());
                self.model_unverified |= model != Some(self.work.model.as_str());
                if let Some(model) = model {
                    self.thread.model = model.to_owned();
                }
                RecordKind::Progress
            }
            "turn/completed" => {
                // The turn ended even if its terminal is invalid, so never interrupt it.
                self.terminal = Some(FinalStatus::Failed);
                let (status, mut diagnostic) = turn::terminal(&params["turn"])?;
                if status == FinalStatus::Completed {
                    if self.qualified_mode && self.model_unverified {
                        diagnostic = Some(Diagnostic::ModelUnavailable);
                    }
                    if !self.items.finished() || (self.work.compact && !self.compacted) {
                        return Err(Diagnostic::InvalidTerminal);
                    }
                    if diagnostic.is_none()
                        && matches!(self.work.request.output, OutputMode::JsonSchema(_))
                        && let Some(value) = self.items.structured()
                    {
                        let terminal = self.complete(status, diagnostic);
                        self.ready.push_back(terminal);
                        return Ok(RecordKind::Structured(value));
                    }
                }
                self.complete(status, diagnostic)
            }
            "error" | "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                RecordKind::Progress
            }
            _ => RecordKind::Other,
        })
    }
}

impl Drop for CodexExchange {
    fn drop(&mut self) {
        if self.start.is_some()
            && let Some(SessionIdentity::Deferred { provider_id, .. }) = &self.work.native_session
        {
            // The session reservation outlives the exchange. Keep the identity
            // whenever the turn may have changed provider history.
            let _ = provider_id.set(self.thread.id.clone());
        }
    }
}

impl Exchange for CodexExchange {
    fn next(&mut self) -> Task<'_, Result<Option<Record>, Diagnostic>> {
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
                    &policy::config(&self.work.profile).cli.policy.allowed_tools,
                    self.filesystem,
                    self.cleanup,
                )
                .await
                && worker.begin(&self.work.profile.profile.limits).is_ok()
            {
                let worker = self.worker.take().expect("active worker");
                self.pool.park(
                    self.key.clone(),
                    worker,
                    policy::config(&self.work.profile)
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
