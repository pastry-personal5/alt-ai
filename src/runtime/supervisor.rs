use super::{
    Prepared,
    admission::{AdmissionGates, Reservation},
    needs_evidence, qualification_diagnostic, require,
};
use crate::{
    api::*,
    connector::{Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Turn},
    operation::Delivery,
    profile::ResolvedProfile,
};
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::watch,
    time::{Instant, timeout, timeout_at},
};
pub(super) struct Publication {
    pub(super) delivery: Arc<Delivery>,
    pub(super) result: watch::Sender<Option<Arc<Outcome>>>,
    pub(super) fallback: Option<Outcome>,
    pub(super) received: Instant,
}

impl Publication {
    pub(super) fn finish(mut self, outcome: Outcome) {
        self.fallback = None;
        self.publish(outcome);
    }

    fn publish(&self, outcome: Outcome) {
        self.delivery.close();
        self.result.send_replace(Some(Arc::new(outcome)));
    }
}

impl Drop for Publication {
    fn drop(&mut self) {
        if let Some(mut fallback) = self.fallback.take() {
            fallback.timings.total = self.received.elapsed();
            self.publish(fallback);
        }
    }
}

pub(super) struct Supervisor {
    runtime_id: u64,
    transport: &'static str,
    delivery: Arc<Delivery>,
    profile: ResolvedProfile,
    prepared: Prepared,
    qualified: bool,
    submitted: Instant,
    received: Instant,
    dispatched: Option<Instant>,
    terminal_at: Option<Instant>,
    last_progress: Option<(Instant, TurnStage)>,
    pub(super) outcome: Outcome,
    wire: usize,
    accepted: bool,
    terminal_seen: bool,
    invalid_terminal: bool,
    exchange_ended: bool,
    structured: Option<Value>,
    invalid_structured: bool,
}

impl Supervisor {
    pub(super) fn new(
        runtime_id: u64,
        work: &Turn,
        prepared: Prepared,
        delivery: Arc<Delivery>,
        received: Instant,
        submitted: Instant,
    ) -> Self {
        let profile = &work.profile.profile;
        Self {
            runtime_id,
            transport: transport_name(
                profile.config.connector(),
                matches!(work.audio, Some(crate::live::Audio::Live(_))),
            ),
            delivery,
            profile: work.profile.clone(),
            prepared,
            qualified: needs_evidence(&work.shape, &profile.config),
            submitted,
            received,
            dispatched: None,
            terminal_at: None,
            last_progress: None,
            outcome: Outcome {
                operation_id: work.operation_id,
                provider: profile.config.provider(),
                connector: profile.config.connector(),
                profile_revision: profile.revision,
                requested_model: work.model.clone(),
                effective_model: None,
                usage: Usage::default(),
                status: FinalStatus::Rejected,
                provider_status: None,
                text: String::new(),
                structured: None,
                diagnostics: Vec::new(),
                timings: Timings {
                    preparation: submitted.duration_since(received),
                    ..Timings::default()
                },
                provider_timings: None,
            },
            wire: 0,
            accepted: false,
            terminal_seen: false,
            invalid_terminal: false,
            exchange_ended: false,
            structured: None,
            invalid_structured: false,
        }
    }

    pub(super) async fn run(
        &mut self,
        connector: Arc<dyn Connector>,
        work: Turn,
        gates: &AdmissionGates,
        reservation: Reservation,
        admitted_evidence: Option<ConnectorCheck>,
        mut stop: watch::Receiver<bool>,
    ) {
        let limits = self.profile.profile.limits.clone();
        let _active = match reservation {
            Reservation::Active(active) => active,
            Reservation::Queued(queued) => {
                let deadline = self.submitted + limits.queue_wait;
                let active = tokio::select! {
                    biased;
                    () = stopped(&mut stop) => {
                        self.outcome.timings.queue = self.submitted.elapsed();
                        self.outcome.status = FinalStatus::Cancelled;
                        return;
                    }
                    () = tokio::time::sleep_until(deadline) => {
                        self.outcome.timings.queue = self.submitted.elapsed();
                        self.diagnostic(Diagnostic::QueueDeadline);
                        return;
                    }
                    active = gates.enter() => active,
                };
                drop(queued);
                self.outcome.timings.queue = self.submitted.elapsed();
                if self.outcome.timings.queue >= limits.queue_wait {
                    self.diagnostic(Diagnostic::QueueDeadline);
                    return;
                }
                active
            }
        };
        let startup_started = Instant::now();
        let wall = startup_started + self.prepared.wall;
        let startup = startup_started + limits.startup;
        // Opening an exchange prepares dispatch. The exchange owns any
        // resources surviving startup and reports acceptance through records.
        let mut exchange = tokio::select! {
            biased;
            () = stopped(&mut stop) => {
                self.outcome.timings.startup = Some(startup_started.elapsed());
                self.outcome.status = FinalStatus::Cancelled;
                return;
            }
            opened = timeout_at(wall.min(startup), async {
                if self.qualified {
                    let checked = match admitted_evidence {
                        Some(checked) => checked,
                        None => connector.check(&work.profile).await,
                    };
                    require(&checked, &work.profile, &work.shape)
                        .map_err(qualification_diagnostic)?;
                }
                connector.open(work).await
            }) => match opened {
                Ok(Ok(exchange)) => exchange,
                Ok(Err(error)) => {
                    self.outcome.timings.startup = Some(startup_started.elapsed());
                    self.diagnostic(error);
                    return;
                }
                Err(_) => {
                    self.outcome.timings.startup = Some(startup_started.elapsed());
                    self.diagnostic(if wall <= startup { Diagnostic::WallDeadline } else { Diagnostic::StartupDeadline });
                    return;
                }
            }
        };
        self.outcome.timings.startup = Some(startup_started.elapsed());
        let mut progress = Instant::now() + limits.no_progress;
        let must_stop = loop {
            let next = tokio::select! {
                biased;
                () = stopped(&mut stop) => {
                    if self.dispatched.is_none() {
                        self.outcome.status = FinalStatus::Cancelled;
                    }
                    break true;
                }
                () = wait_until(wall.min(progress)) => {
                    let diagnostic = if wall <= progress { Diagnostic::WallDeadline } else { Diagnostic::NoProgressDeadline };
                    self.trace_deadline(diagnostic);
                    self.diagnostic(diagnostic);
                    break true;
                }
                next = async {
                    if self.dispatched.is_none() {
                        let now = Instant::now();
                        self.dispatched = Some(now);
                        self.last_progress = Some((now, TurnStage::Dispatch));
                        self.outcome.status = FinalStatus::Uncertain;
                    }
                    exchange.next().await
                } => next,
            };
            let record = match next {
                Ok(Some(record)) => record,
                Ok(None) => {
                    self.exchange_ended = true;
                    if !self.terminal_seen {
                        self.diagnostic(Diagnostic::InvalidTerminal);
                    }
                    break false;
                }
                Err(error) => {
                    self.diagnostic(error);
                    break true;
                }
            };
            match self.consume(record, false) {
                Flow::Continue => {}
                Flow::Progress(stage) => {
                    let now = self.progress(stage);
                    progress = now + limits.no_progress;
                }
                Flow::Approval(allow) => {
                    exchange.approval(allow);
                    let now = self.progress(TurnStage::Tool);
                    progress = now + limits.no_progress;
                }
                Flow::Stop | Flow::Violation => break true,
            }
            tokio::task::consume_budget().await;
        };
        self.observe_wait(Instant::now());

        if must_stop && self.dispatched.is_some() && !self.invalid_terminal {
            let start = Instant::now();
            let reconciled = timeout(self.prepared.stop, async {
                exchange.stop().await;
                loop {
                    let record = match exchange.next().await {
                        Ok(Some(record)) => record,
                        Ok(None) => {
                            self.exchange_ended = true;
                            break;
                        }
                        Err(error) => {
                            self.diagnostic(error);
                            break;
                        }
                    };
                    match self.consume(record, true) {
                        Flow::Stop => break,
                        Flow::Violation => {}
                        Flow::Approval(_) => exchange.approval(false),
                        Flow::Continue | Flow::Progress(_) => {}
                    }
                    tokio::task::consume_budget().await;
                }
            })
            .await;
            if reconciled.is_err()
                && crate::connector::requires_terminal_on_stop_timeout(&self.profile.profile.config)
                && !self.terminal_seen
            {
                self.diagnostic(Diagnostic::InvalidTerminal);
            }
            self.outcome.timings.reconciliation = Some(start.elapsed());
        }

        let start = Instant::now();
        if !matches!(
            timeout(self.prepared.cleanup, exchange.cleanup()).await,
            Ok(true)
        ) {
            self.diagnostic(Diagnostic::CleanupFailed);
        }
        self.outcome.timings.cleanup = Some(start.elapsed());
    }

    fn consume(&mut self, record: ConnectorEvent, stopping: bool) -> Flow {
        let limits = &self.profile.profile.limits;
        if record.record_bytes(self.outcome.connector) > limits.record_bytes {
            self.diagnostic(Diagnostic::RecordLimit);
            return Flow::Stop;
        }
        self.wire = self.wire.saturating_add(record.bytes);
        if self.wire > limits.wire_bytes {
            self.diagnostic(Diagnostic::WireLimit);
            return Flow::Stop;
        }
        self.outcome
            .timings
            .first_protocol_event
            .get_or_insert_with(|| self.dispatched.unwrap_or(self.submitted).elapsed());
        match record.kind {
            ConnectorEventKind::Accepted if !self.terminal_seen => {
                self.accepted = true;
                Flow::Progress(TurnStage::Accepted)
            }
            ConnectorEventKind::Model(model) if !self.terminal_seen => {
                self.observe_model(model);
                Flow::Continue
            }
            ConnectorEventKind::Other => Flow::Continue,
            ConnectorEventKind::Usage(usage) => {
                if usage.input_tokens.is_some() {
                    self.outcome.usage.input_tokens = usage.input_tokens;
                }
                if usage.output_tokens.is_some() {
                    self.outcome.usage.output_tokens = usage.output_tokens;
                }
                Flow::Continue
            }
            ConnectorEventKind::UsageSnapshot(usage) => {
                self.outcome.usage = usage;
                Flow::Continue
            }
            ConnectorEventKind::ProviderTimings(timings) if !self.terminal_seen => {
                self.outcome.provider_timings = Some(timings);
                Flow::Continue
            }
            ConnectorEventKind::Progress if !self.terminal_seen => {
                self.event(Event::Progress);
                Flow::Progress(TurnStage::Protocol)
            }
            ConnectorEventKind::AudioSent if !self.terminal_seen => {
                Flow::Progress(TurnStage::Protocol)
            }
            ConnectorEventKind::Text(text) if !self.terminal_seen => {
                if self.outcome.diagnostics.contains(&Diagnostic::ResultLimit) {
                    return Flow::Continue;
                }
                if self.outcome.text.len().saturating_add(text.len()) > limits.result_bytes {
                    self.diagnostic(Diagnostic::ResultLimit);
                    return Flow::Stop;
                }
                if !text.is_empty() {
                    self.outcome
                        .timings
                        .first_text
                        .get_or_insert_with(|| self.dispatched.unwrap_or(self.submitted).elapsed());
                    self.outcome.text.push_str(&text);
                    self.event(Event::Text(text));
                    return Flow::Progress(TurnStage::Text);
                }
                Flow::Continue
            }
            ConnectorEventKind::Structured(value) if !self.terminal_seen => {
                if value.to_string().len() > limits.result_bytes {
                    self.diagnostic(Diagnostic::ResultLimit);
                    return Flow::Stop;
                }
                if self.structured.is_some() {
                    self.invalid_structured = true;
                } else {
                    self.structured = Some(value);
                }
                Flow::Continue
            }
            // Tool records after a terminal are invalid, but reconciliation still denies approvals.
            ConnectorEventKind::Approval { eligible, tool } if stopping || !self.terminal_seen => {
                let allowed = self.tool_allowed(&tool);
                let allow = !stopping && !self.terminal_seen && eligible && allowed;
                if !allow {
                    self.tool_denied(allowed.then_some(tool));
                }
                Flow::Approval(allow)
            }
            ConnectorEventKind::Tool { name, status } if !self.terminal_seen => {
                if self.tool_visible(&name) {
                    self.event(Event::Tool { name, status });
                }
                Flow::Progress(TurnStage::Tool)
            }
            ConnectorEventKind::Denied { tool } if !self.terminal_seen => {
                self.tool_denied(tool.filter(|name| self.tool_visible(name)));
                Flow::Progress(TurnStage::Tool)
            }
            ConnectorEventKind::Violation => {
                self.diagnostic(Diagnostic::ToolViolation);
                Flow::Violation
            }
            ConnectorEventKind::Terminal { operation_id, .. }
                if operation_id != self.outcome.operation_id =>
            {
                Flow::Continue
            }
            ConnectorEventKind::Terminal {
                status,
                effective_model,
                diagnostic,
                ..
            } if !self.terminal_seen => {
                self.terminal_seen = true;
                let now = Instant::now();
                self.terminal_at = Some(now);
                self.outcome.timings.turn = self.dispatched.map(|start| now - start);
                self.outcome.provider_status = Some(status);
                if let Some(model) = effective_model {
                    self.observe_model(model);
                }
                self.outcome.status = status;
                if let Some(diagnostic) = diagnostic {
                    self.diagnostic(diagnostic);
                    if diagnostic == Diagnostic::RateLimited {
                        self.outcome.status = FinalStatus::Failed;
                    }
                }
                Flow::Progress(TurnStage::Terminal)
            }
            _ => {
                self.invalid_terminal = true;
                self.outcome.status = FinalStatus::Uncertain;
                self.diagnostic(Diagnostic::InvalidTerminal);
                Flow::Stop
            }
        }
    }

    fn observe_model(&mut self, model: String) {
        // A later matching frame cannot requalify a turn that changed models.
        if self.qualified
            && !crate::connector::matches_model(
                self.outcome.connector,
                &self.outcome.requested_model,
                &model,
            )
        {
            self.diagnostic(Diagnostic::ModelUnavailable);
        }
        self.outcome.effective_model = Some(model);
    }

    fn progress(&mut self, stage: TurnStage) -> Instant {
        let now = Instant::now();
        self.observe_wait(now);
        self.last_progress = Some((now, stage));
        now
    }

    fn observe_wait(&mut self, now: Instant) {
        let Some((start, since)) = self.last_progress else {
            return;
        };
        let elapsed = now - start;
        let longest = &mut self.outcome.timings.longest_wait;
        if elapsed > longest.map_or(Duration::ZERO, |wait| wait.elapsed) {
            *longest = Some(ProgressWait { elapsed, since });
        }
    }

    fn trace_deadline(&self, diagnostic: Diagnostic) {
        if let Some((start, stage)) = self.last_progress {
            tracing::debug!(
                runtime_id = self.runtime_id,
                operation_id = self.outcome.operation_id,
                attempt_id = 1_u64,
                connector = ?self.outcome.connector,
                stage = ?stage,
                wait_ms = millis(start.elapsed()),
                diagnostic = ?diagnostic,
                "connector progress wait ended at deadline"
            );
        }
    }

    fn tool_allowed(&self, name: &str) -> bool {
        self.profile
            .policy()
            .is_some_and(|policy| policy.allowed_tools.contains(name))
    }

    /// Managed connectors only name tools from the CLI's registered inventory.
    fn tool_visible(&self, name: &str) -> bool {
        crate::connector::managed_tools(&self.profile.profile.config) || self.tool_allowed(name)
    }

    fn tool_denied(&mut self, name: Option<String>) {
        self.diagnostic(Diagnostic::ToolDenied);
        if let Some(name) = name {
            self.event(Event::Tool {
                name,
                status: ToolStatus::Denied,
            });
        }
    }

    fn diagnostic(&mut self, diagnostic: Diagnostic) {
        if !self.outcome.diagnostics.contains(&diagnostic) {
            self.outcome.diagnostics.push(diagnostic);
        }
    }

    fn event(&mut self, event: Event) {
        if self.delivery.push(event) {
            self.diagnostic(Diagnostic::EventOverflow);
        }
    }

    pub(super) fn finish(mut self) -> Outcome {
        if self.outcome.status == FinalStatus::Completed {
            let contract_failed = self.outcome.diagnostics.iter().any(|diagnostic| {
                matches!(
                    diagnostic,
                    Diagnostic::RecordLimit
                        | Diagnostic::WireLimit
                        | Diagnostic::ResultLimit
                        | Diagnostic::ModelUnavailable
                        | Diagnostic::ModelMismatch
                        | Diagnostic::TransportFailed
                )
            });
            if self
                .outcome
                .diagnostics
                .contains(&Diagnostic::InvalidTerminal)
            {
                self.outcome.status = FinalStatus::Uncertain;
            } else if contract_failed {
                self.outcome.status = FinalStatus::Failed;
            } else if !self.exchange_ended {
                self.diagnostic(Diagnostic::InvalidTerminal);
                self.outcome.status = FinalStatus::Uncertain;
            }
        }
        if self.outcome.status == FinalStatus::Completed
            && let Some(validator) = &self.prepared.validator
        {
            self.outcome.structured = self
                .structured
                .take()
                .filter(|value| !self.invalid_structured && validator.is_valid(value));
            if self.outcome.structured.is_none() {
                self.diagnostic(Diagnostic::SchemaInvalid);
                self.outcome.status = FinalStatus::Failed;
            }
        }
        if self.outcome.status == FinalStatus::Completed
            && self.outcome.diagnostics.iter().any(|diagnostic| {
                matches!(
                    diagnostic,
                    Diagnostic::CleanupFailed | Diagnostic::ToolViolation
                )
            })
        {
            self.outcome.status = FinalStatus::Failed;
        }
        let now = Instant::now();
        self.outcome.timings.total = now - self.received;
        self.outcome.timings.finalization = self.terminal_at.map(|terminal| now - terminal);
        let timings = &self.outcome.timings;
        let provider = self.outcome.provider_timings.unwrap_or_default();
        tracing::debug!(
            runtime_id = self.runtime_id,
            operation_id = self.outcome.operation_id,
            attempt_id = self.dispatched.map(|_| 1_u64),
            connector = ?self.outcome.connector,
            provider = ?self.outcome.provider,
            transport = self.transport,
            status = ?self.outcome.status,
            accepted = self.accepted,
            library_total_ms = millis(timings.total),
            preparation_ms = millis(timings.preparation),
            queue_ms = millis(timings.queue),
            startup_ms = timings.startup.map(millis),
            first_protocol_event_ms = timings.first_protocol_event.map(millis),
            first_text_ms = timings.first_text.map(millis),
            turn_ms = timings.turn.map(millis),
            finalization_ms = timings.finalization.map(millis),
            reconciliation_ms = timings.reconciliation.map(millis),
            cleanup_ms = timings.cleanup.map(millis),
            longest_wait_ms = timings.longest_wait.map(|wait| millis(wait.elapsed)),
            longest_wait_since = timings.longest_wait.map(|wait| tracing::field::debug(wait.since)),
            provider_total_ms = provider.total.map(millis),
            provider_model_load_ms = provider.model_load.map(millis),
            provider_prompt_evaluation_ms = provider.prompt_evaluation.map(millis),
            provider_generation_ms = provider.generation.map(millis),
            diagnostics = ?self.outcome.diagnostics,
            "connector operation finalized"
        );
        self.outcome
    }
}

fn transport_name(connector: ConnectorId, live: bool) -> &'static str {
    match connector {
        ConnectorId::OmlxChat if live => "websocket",
        ConnectorId::OllamaChat | ConnectorId::OmlxChat => "http",
        ConnectorId::QwenAcp
        | ConnectorId::QwenHeadless
        | ConnectorId::ClaudePrint
        | ConnectorId::CodexAppServer => "stdio",
        #[cfg(test)]
        ConnectorId::Echo => "in-process",
    }
}

#[test]
fn omlx_transport_matches_the_operation() {
    assert_eq!(transport_name(ConnectorId::OmlxChat, true), "websocket");
    assert_eq!(transport_name(ConnectorId::OmlxChat, false), "http");
}

enum Flow {
    Continue,
    Progress(TurnStage),
    Approval(bool),
    Stop,
    Violation,
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

async fn wait_until(deadline: Instant) {
    if Instant::now() < deadline {
        tokio::time::sleep_until(deadline).await;
    }
}

async fn stopped(stop: &mut watch::Receiver<bool>) {
    if stop.wait_for(|requested| *requested).await.is_err() {
        std::future::pending::<()>().await;
    }
}
