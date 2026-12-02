use crate::{
    CheckReport, Diagnostic, Error, FinalStatus, Part, ProviderOptions, StageStatus, Transport,
    Usage,
    profile::{ResolvedProfile, Version},
    runtime::{
        Adapter, AdapterCheck, Exchange, Record, RecordKind, SessionWork, Task, Work, WorkerKey,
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

use policy::{PrepareError, Thread};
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
            AdapterCheck {
                report,
                ..Default::default()
            }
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
            let mut idle = self.pool.checkout(&key).await;
            let (worker, thread, reused) = loop {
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
                match policy::prepare(&mut worker, &work.profile, &work.model).await {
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
            Ok(Box::new(CodexExchange {
                worker: Some(worker),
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
                reusable: true,
                terminal: None,
                ended: false,
                early: VecDeque::new(),
                ready: VecDeque::new(),
                items: Items::default(),
            }) as Box<dyn Exchange>)
        })
    }

    fn session(&self, _: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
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

struct CodexExchange {
    worker: Option<Worker>,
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
    terminal: Option<FinalStatus>,
    ended: bool,
    early: VecDeque<Message>,
    ready: VecDeque<RecordKind>,
    items: Items,
}

impl CodexExchange {
    fn dispatch(&mut self) -> Result<(), Diagnostic> {
        let mut input = Vec::new();
        for message in &self.work.request.messages {
            for part in &message.parts {
                let Part::Text(text) = part else {
                    return Err(Diagnostic::TransportFailed);
                };
                input.push(json!({"type":"text","text":text}));
            }
        }
        let mut params = json!({"threadId":self.thread.id,"input":input});
        if let ProviderOptions::Codex {
            reasoning_effort: Some(effort),
            ..
        } = self.work.request.options
        {
            params["effort"] = json!(match effort {
                crate::ReasoningEffort::Low => "low",
                crate::ReasoningEffort::Medium => "medium",
                crate::ReasoningEffort::High => "high",
                crate::ReasoningEffort::ExtraHigh => "xhigh",
            });
        }
        self.start = Some(
            self.worker
                .as_mut()
                .expect("active worker")
                .request("turn/start", params)?,
        );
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

    async fn read_next(&mut self) -> Result<Option<Record>, Diagnostic> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        if let Some(kind) = self.ready.pop_front() {
            return Ok(Some(Record { bytes: 0, kind }));
        }
        if self.terminal.is_some() || (self.stopping && self.start.is_none()) {
            self.ended = true;
            return Ok(None);
        }
        if self.start.is_none() {
            self.dispatch()?;
        }
        loop {
            let message = if self.turn.is_some() {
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
                        Ok(value) => {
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
                        Err(_) => self.complete(FinalStatus::Failed, None),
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
                    } else if self.turn.is_none() {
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
        if turn.as_str() != self.turn.as_deref() {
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
                    self.items.message(item, completed, &mut self.ready)?;
                    self.ready.pop_front().unwrap_or(RecordKind::Progress)
                } else {
                    let allowed = &policy::config(&self.work.profile).cli.policy.allowed_tools;
                    let record = turn::tool_record(item, completed, allowed, self.filesystem)?;
                    self.reusable &=
                        !matches!(&record, RecordKind::Violation | RecordKind::Denied { .. });
                    record
                }
            }
            "thread/tokenUsage/updated" => {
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
                if let Some(model) = params["toModel"]
                    .as_str()
                    .filter(|model| !model.trim().is_empty())
                {
                    self.thread.model = model.to_owned();
                }
                RecordKind::Progress
            }
            "turn/completed" => {
                // The turn ended even if its terminal is invalid, so never interrupt it.
                self.terminal = Some(FinalStatus::Failed);
                let (status, diagnostic) = turn::terminal(&params["turn"])?;
                if status == FinalStatus::Completed && !self.items.finished() {
                    return Err(Diagnostic::InvalidTerminal);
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
