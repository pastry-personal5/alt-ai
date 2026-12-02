use crate::{
    api::*,
    cli::joined_prompt,
    operation::{Delivery, Operation},
    profile::{Profile, ResolvedProfile, Scope, SessionHandle, SessionIdentity},
};
use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Notify, OwnedSemaphorePermit, Semaphore, watch},
    time::{Instant, timeout, timeout_at},
};
use tracing::instrument::WithSubscriber;

pub(crate) type Task<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub(crate) trait Adapter: Send + Sync {
    fn transport(&self) -> Transport;
    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, AdapterCheck>;
    // Cancellation-safe startup. No work may be sent before the first poll
    // of the returned exchange's next() future.
    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>>;
    fn binds_session_on_first_send(&self) -> bool {
        false
    }
    fn session(&self, work: SessionWork) -> Task<'_, Result<String, Error>>;
}

pub(crate) trait Exchange: Send {
    // Dispatch may start on the first poll. Dropping the future must preserve
    // exchange state. Clean EOF follows the route's terminal/exit
    // checks. Report framing, I/O, and exit failures as diagnostics.
    fn next(&mut self) -> Task<'_, Result<Option<Record>, Diagnostic>>;
    fn stop(&mut self) -> Task<'_, ()>;
    /// Queues a reply to the current approval request without blocking.
    fn approval(&mut self, allow: bool);
    fn cleanup(&mut self) -> Task<'_, bool>;
}

#[derive(Default)]
pub(crate) struct AdapterCheck {
    pub(crate) report: CheckReport,
    pub(crate) evidence: Vec<Evidence>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Mode {
    OneShot,
    Retained,
    Nonpersistent,
}

pub(crate) struct Evidence {
    pub(crate) capabilities: Vec<Capability>,
    pub(crate) mode: Mode,
    pub(crate) status: CapabilityStatus,
    pub(crate) model: String,
    pub(crate) provider_version: String,
    pub(crate) scope: Scope,
    pub(crate) expires: Instant,
}

impl Evidence {
    pub(crate) fn verified(
        profile: &ResolvedProfile,
        version: &str,
        mode: Mode,
        capabilities: &[Capability],
    ) -> Self {
        Self {
            capabilities: capabilities.to_vec(),
            mode,
            status: CapabilityStatus::Verified,
            model: profile.profile.model.clone(),
            provider_version: version.to_owned(),
            scope: profile.scope.clone(),
            // The row qualifies the exact observed release and profile policy.
            // This deadline bounds only the lifetime of this observation.
            expires: Instant::now() + Duration::from_secs(60),
        }
    }
}

pub(crate) struct Work {
    pub(crate) profile: ResolvedProfile,
    pub(crate) request: Request,
    pub(crate) model: String,
    pub(crate) operation_id: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) native_session: Option<SessionIdentity>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) compact: bool,
}

/// Reuse identity for adapter-owned workers.
#[derive(Clone, Eq, Hash, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct WorkerKey {
    scope: Scope,
    model: String,
    stderr_bytes: usize,
}

#[cfg_attr(not(test), allow(dead_code))]
impl Work {
    pub(crate) fn worker_key(&self) -> WorkerKey {
        WorkerKey {
            scope: self.profile.scope.clone(),
            model: self.model.clone(),
            stderr_bytes: self.profile.profile.limits.stderr_bytes,
        }
    }
}

#[cfg_attr(not(test), allow(dead_code))] // Consumed by adapter implementations.
pub(crate) struct SessionWork {
    pub(crate) profile: ResolvedProfile,
    pub(crate) reference: Option<String>,
    pub(crate) persistent: bool,
}

pub(crate) struct Record {
    pub(crate) bytes: usize,
    pub(crate) kind: RecordKind,
}

pub(crate) enum RecordKind {
    Accepted,
    Progress,
    Text(String),
    Structured(Value),
    Usage(Usage),
    /// Replaces the cumulative snapshot from a single provider turn.
    UsageSnapshot(Usage),
    Terminal {
        operation_id: u64,
        status: FinalStatus,
        effective_model: Option<String>,
        diagnostic: Option<Diagnostic>,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    Approval {
        /// The adapter recognizes the method and confirmed the call's limits.
        eligible: bool,
        tool: String,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    Tool {
        name: String,
        status: ToolStatus,
    },
    /// A call the CLI denied itself. `None` hides an unlisted name.
    #[cfg_attr(not(test), allow(dead_code))]
    Denied {
        tool: Option<String>,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    Violation,
    Other,
}

/// Application entry point for readiness checks, one-shot requests, and sessions.
///
/// Async methods require a Tokio runtime with I/O and time drivers enabled.
#[derive(Clone)]
pub struct Connector {
    inner: Arc<Runtime>,
}

struct Runtime {
    handle_owner: u64,
    adapters: Vec<Arc<dyn Adapter>>,
    next_id: AtomicU64,
    profiles: Mutex<HashMap<Scope, Weak<Admission>>>,
    sessions: Mutex<HashMap<(Scope, String), Weak<Semaphore>>>,
    workers: Arc<Semaphore>,
    endpoints: Mutex<HashMap<String, Weak<Semaphore>>>,
    admission_lock: Mutex<()>,
    capacity_changed: Notify,
}

const MAX_ACTIVE_WORKERS: usize = 32;
const MAX_ACTIVE_PER_ENDPOINT: usize = 8;

impl Runtime {
    fn new(adapters: Vec<Arc<dyn Adapter>>) -> Self {
        static NEXT_OWNER: AtomicU64 = AtomicU64::new(0);
        Self {
            handle_owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            adapters,
            next_id: AtomicU64::new(0),
            profiles: Mutex::default(),
            sessions: Mutex::default(),
            workers: Arc::new(Semaphore::new(MAX_ACTIVE_WORKERS)),
            endpoints: Mutex::default(),
            admission_lock: Mutex::default(),
            capacity_changed: Notify::new(),
        }
    }
}

struct Admission {
    active: Arc<Semaphore>,
    queued: Arc<Semaphore>,
}

struct AdmissionGates {
    runtime: Arc<Runtime>,
    profile: Arc<Admission>,
    endpoint: Option<Arc<Semaphore>>,
    session: Option<Arc<Semaphore>>,
}

enum Reservation {
    Active(ActiveAdmission),
    Queued(OwnedSemaphorePermit),
}

struct ActiveAdmission {
    _profile: OwnedSemaphorePermit,
    _session: Option<OwnedSemaphorePermit>,
    _endpoint: Option<OwnedSemaphorePermit>,
    _worker: OwnedSemaphorePermit,
    // Field drop order releases all permits before waking waiters.
    _wake: WakeAdmission,
}

struct WakeAdmission(Arc<Runtime>);

impl Drop for WakeAdmission {
    fn drop(&mut self) {
        self.0.capacity_changed.notify_waiters();
    }
}

impl AdmissionGates {
    fn reserve(&self) -> Result<Reservation, Error> {
        match self.try_enter() {
            Some(active) => Ok(Reservation::Active(active)),
            None => Arc::clone(&self.profile.queued)
                .try_acquire_owned()
                .map(Reservation::Queued)
                .map_err(|_| Error::QueueFull),
        }
    }

    fn try_enter(&self) -> Option<ActiveAdmission> {
        // Reserve all active capacity in one attempt. Failed attempts release
        // their temporary permits before another admission can check them.
        let _lock = self.runtime.admission_lock.lock().expect("admission lock");
        let profile = Arc::clone(&self.profile.active).try_acquire_owned().ok()?;
        let session = match &self.session {
            Some(gate) => Some(Arc::clone(gate).try_acquire_owned().ok()?),
            None => None,
        };
        let endpoint = match &self.endpoint {
            Some(gate) => Some(Arc::clone(gate).try_acquire_owned().ok()?),
            None => None,
        };
        let worker = Arc::clone(&self.runtime.workers).try_acquire_owned().ok()?;
        Some(ActiveAdmission {
            _profile: profile,
            _session: session,
            _endpoint: endpoint,
            _worker: worker,
            _wake: WakeAdmission(Arc::clone(&self.runtime)),
        })
    }

    async fn enter(&self) -> ActiveAdmission {
        loop {
            let changed = self.runtime.capacity_changed.notified();
            if let Some(active) = self.try_enter() {
                return active;
            }
            changed.await;
        }
    }
}

impl Default for Connector {
    fn default() -> Self {
        Self::new()
    }
}

impl Connector {
    /// Creates a connector using this build's provider routes.
    pub fn new() -> Self {
        Self::with_resolver(None)
    }

    /// Creates a connector with a caller-supplied credential resolver.
    ///
    /// Each credentialed readiness check resolves once. Each credentialed
    /// operation resolves again after admission, under the startup deadline.
    /// Lookups are dropped on cancellation or timeout.
    pub fn with_credentials(resolver: Arc<dyn CredentialResolver>) -> Self {
        Self::with_resolver(Some(resolver))
    }

    fn with_resolver(resolver: Option<Arc<dyn CredentialResolver>>) -> Self {
        Self {
            inner: Arc::new(Runtime::new(vec![
                Arc::new(crate::ollama::Ollama::new(resolver)),
                Arc::new(crate::codex::Codex::default()),
                Arc::new(crate::claude::Claude),
                Arc::new(crate::qwen::Qwen),
            ])),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_adapter(adapter: impl Adapter + 'static) -> Self {
        Self {
            inner: Arc::new(Runtime::new(vec![Arc::new(adapter)])),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_handle_owner(&self) -> u64 {
        self.inner.handle_owner
    }

    fn adapter(&self, profile: &ResolvedProfile) -> Result<Arc<dyn Adapter>, Error> {
        self.inner
            .adapters
            .iter()
            .find(|adapter| adapter.transport() == profile.profile.config.transport())
            .cloned()
            .ok_or(Error::AdapterUnavailable)
    }

    /// Checks only the readiness stages the selected route can observe.
    pub async fn check(&self, profile: &Profile) -> CheckReport {
        let Ok(profile) = ResolvedProfile::resolve(profile) else {
            return CheckReport {
                configuration: StageStatus::Failed,
                ..CheckReport::default()
            };
        };
        let mut checked = check_adapter(self.adapter(&profile).ok(), &profile).await;
        checked.report.capabilities = [
            Capability::StructuredOutput,
            Capability::ImageInput,
            Capability::NativeSession,
            Capability::Compaction,
            Capability::Cancellation,
        ]
        .into_iter()
        .map(|capability| {
            (
                capability,
                status(&checked, &profile.scope, &profile.profile.model, capability),
            )
        })
        .collect();
        checked.report
    }

    /// Submits a one-shot request and returns its single operation handle.
    pub async fn run_once(&self, profile: Profile, request: Request) -> Result<Operation, Error> {
        self.submit(ResolvedProfile::resolve(&profile)?, request, None, false)
            .await
    }

    /// Opens a fresh native session where the profile has qualifying evidence.
    pub async fn start_session(
        &self,
        profile: Profile,
        options: SessionOptions,
    ) -> Result<Session, Error> {
        self.open_session(ResolvedProfile::resolve(&profile)?, None, options)
            .await
    }

    /// Reopens an opaque handle on the originating connector or one of its clones.
    pub async fn resume_session(
        &self,
        profile: Profile,
        handle: SessionHandle,
    ) -> Result<Session, Error> {
        let profile = ResolvedProfile::resolve(&profile)?;
        if self.inner.handle_owner != handle.owner
            || profile.scope != handle.scope
            || profile.profile.model != handle.model
        {
            return Err(Error::SessionScopeMismatch);
        }
        self.open_session(
            profile,
            Some(handle.identity),
            SessionOptions { persistent: true },
        )
        .await
    }

    async fn open_session(
        &self,
        profile: ResolvedProfile,
        reference: Option<SessionIdentity>,
        options: SessionOptions,
    ) -> Result<Session, Error> {
        if options.persistent
            && !profile
                .policy()
                .is_some_and(|policy| policy.allow_persistence)
        {
            return Err(Error::SessionUnavailable);
        }
        let adapter = self.adapter(&profile)?;
        let gates = self.admission_gates(
            &profile,
            reference
                .as_ref()
                .map(|identity| self.session_gate(&profile.scope, identity)),
        );
        let _active = match gates.reserve()? {
            Reservation::Active(active) => active,
            Reservation::Queued(queued) => {
                let active = timeout(profile.profile.limits.queue_wait, gates.enter())
                    .await
                    .map_err(|_| Error::SessionUnavailable)?;
                drop(queued);
                active
            }
        };
        let identity = timeout(profile.profile.limits.startup, async {
            let checked = adapter.check(&profile).await;
            require(
                &checked,
                &profile,
                &profile.profile.model,
                Mode::session(options),
                &[Capability::NativeSession],
            )?;
            if let Some(identity) = &reference
                && identity.provider_id().is_none()
            {
                return Ok(identity.clone());
            }
            if options.persistent && reference.is_none() && adapter.binds_session_on_first_send() {
                return Ok(SessionIdentity::Deferred {
                    key: self.inner.next_id.fetch_add(1, Ordering::Relaxed),
                    provider_id: Arc::default(),
                });
            }
            let provider_id = reference.as_ref().and_then(SessionIdentity::provider_id);
            let native_id = adapter
                .session(SessionWork {
                    profile: profile.clone(),
                    reference: provider_id.map(str::to_owned),
                    persistent: options.persistent,
                })
                .await?;
            if native_id.is_empty() || provider_id.is_some_and(|expected| expected != native_id) {
                return Err(Error::SessionUnavailable);
            }
            Ok(reference.unwrap_or(SessionIdentity::Loaded(native_id)))
        })
        .await
        .map_err(|_| Error::SessionUnavailable)??;
        let gate = self.session_gate(&profile.scope, &identity);
        Ok(Session {
            connector: self.clone(),
            profile,
            identity,
            options,
            gate,
        })
    }

    fn session_gate(&self, scope: &Scope, identity: &SessionIdentity) -> Arc<Semaphore> {
        shared(
            &self.inner.sessions,
            (scope.clone(), identity.gate_key()),
            || Semaphore::new(1),
        )
    }

    fn admission_gates(
        &self,
        profile: &ResolvedProfile,
        session: Option<Arc<Semaphore>>,
    ) -> AdmissionGates {
        let limits = &profile.profile.limits;
        let admission = shared(&self.inner.profiles, profile.scope.clone(), || Admission {
            active: Arc::new(Semaphore::new(limits.active)),
            queued: Arc::new(Semaphore::new(limits.queued)),
        });
        AdmissionGates {
            runtime: Arc::clone(&self.inner),
            profile: admission,
            endpoint: profile.endpoint_scope().map(|endpoint| {
                shared(&self.inner.endpoints, endpoint, || {
                    Semaphore::new(MAX_ACTIVE_PER_ENDPOINT)
                })
            }),
            session,
        }
    }

    async fn submit(
        &self,
        profile: ResolvedProfile,
        request: Request,
        session: Option<&Session>,
        compact: bool,
    ) -> Result<Operation, Error> {
        let received = Instant::now();
        let mut prepared = Prepared::new(&profile, &request, compact)?;
        if session.is_some()
            && (prepared.model != profile.profile.model
                || request
                    .messages
                    .iter()
                    .any(|message| message.role != Role::User))
        {
            return Err(Error::InvalidRequest);
        }
        if let Some(session) = session {
            prepared.mode = Mode::session(session.options);
            prepared.required.push(Capability::NativeSession);
        }
        let adapter = self.adapter(&profile)?;
        let gates =
            self.admission_gates(&profile, session.map(|session| Arc::clone(&session.gate)));
        let reservation = gates.reserve()?;
        let mut admitted_evidence = None;
        if !prepared.required.is_empty() {
            let checked = check_adapter(Some(Arc::clone(&adapter)), &profile).await;
            require(
                &checked,
                &profile,
                &prepared.model,
                prepared.mode,
                &prepared.required,
            )?;
            if matches!(reservation, Reservation::Active(_)) {
                admitted_evidence = Some(checked);
            }
        }
        let limits = &profile.profile.limits;
        let delivery = Arc::new(Delivery::new(limits.event_count, limits.event_bytes));
        let submitted = Instant::now();
        let (result_send, result) = watch::channel(None);
        let (stop, stop_receive) = watch::channel(false);
        let operation_id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let work = Work {
            profile,
            request,
            model: prepared.model.clone(),
            operation_id,
            native_session: session.map(|session| session.identity.clone()),
            compact,
        };
        let mut supervisor =
            Supervisor::new(&work, prepared, Arc::clone(&delivery), received, submitted);
        let mut fallback = supervisor.outcome.clone();
        fallback.status = FinalStatus::Uncertain;
        fallback.diagnostics.push(Diagnostic::TransportFailed);
        let publication = Publication {
            delivery: Arc::clone(&delivery),
            result: result_send,
            fallback: Some(fallback),
            received,
        };
        tokio::spawn(
            async move {
                supervisor
                    .run(
                        adapter,
                        work,
                        &gates,
                        reservation,
                        admitted_evidence,
                        stop_receive,
                    )
                    .await;
                let outcome = supervisor.finish();
                publication.finish(outcome);
            }
            .with_current_subscriber(),
        );
        Ok(Operation {
            delivery,
            result,
            stop,
        })
    }
}

struct Publication {
    delivery: Arc<Delivery>,
    result: watch::Sender<Option<Arc<Outcome>>>,
    fallback: Option<Outcome>,
    received: Instant,
}

impl Publication {
    fn finish(mut self, outcome: Outcome) {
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

struct Supervisor {
    delivery: Arc<Delivery>,
    profile: ResolvedProfile,
    prepared: Prepared,
    submitted: Instant,
    received: Instant,
    dispatched: Option<Instant>,
    outcome: Outcome,
    wire: usize,
    accepted: bool,
    terminal_seen: bool,
    invalid_terminal: bool,
    exchange_ended: bool,
    structured: Option<Value>,
    invalid_structured: bool,
}

impl Supervisor {
    fn new(
        work: &Work,
        prepared: Prepared,
        delivery: Arc<Delivery>,
        received: Instant,
        submitted: Instant,
    ) -> Self {
        let profile = &work.profile.profile;
        Self {
            delivery,
            profile: work.profile.clone(),
            prepared,
            submitted,
            received,
            dispatched: None,
            outcome: Outcome {
                operation_id: work.operation_id,
                provider: profile.config.provider(),
                transport: profile.config.transport(),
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

    async fn run(
        &mut self,
        adapter: Arc<dyn Adapter>,
        work: Work,
        gates: &AdmissionGates,
        reservation: Reservation,
        admitted_evidence: Option<AdapterCheck>,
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
                if !self.prepared.required.is_empty() {
                    let checked = match admitted_evidence {
                        Some(checked) => checked,
                        None => adapter.check(&work.profile).await,
                    };
                    require(
                        &checked, &work.profile, &work.model,
                        self.prepared.mode, &self.prepared.required,
                    ).map_err(|_| Diagnostic::CapabilityUnverified)?;
                }
                adapter.open(work).await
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
                    self.diagnostic(if wall <= progress { Diagnostic::WallDeadline } else { Diagnostic::NoProgressDeadline });
                    break true;
                }
                next = async {
                    if self.dispatched.is_none() {
                        self.dispatched = Some(Instant::now());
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
                Flow::Progress => progress = Instant::now() + limits.no_progress,
                Flow::Approval(allow) => {
                    exchange.approval(allow);
                    progress = Instant::now() + limits.no_progress;
                }
                Flow::Stop | Flow::Violation => break true,
            }
            tokio::task::consume_budget().await;
        };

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
                        Flow::Continue | Flow::Progress => {}
                    }
                    tokio::task::consume_budget().await;
                }
            })
            .await;
            if reconciled.is_err()
                && self.outcome.transport == Transport::ClaudePrint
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

    fn consume(&mut self, record: Record, stopping: bool) -> Flow {
        let limits = &self.profile.profile.limits;
        if record.bytes > limits.record_bytes {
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
            RecordKind::Accepted if !self.terminal_seen => {
                self.accepted = true;
                Flow::Progress
            }
            RecordKind::Other => Flow::Continue,
            RecordKind::Usage(usage) => {
                if usage.input_tokens.is_some() {
                    self.outcome.usage.input_tokens = usage.input_tokens;
                }
                if usage.output_tokens.is_some() {
                    self.outcome.usage.output_tokens = usage.output_tokens;
                }
                Flow::Continue
            }
            RecordKind::UsageSnapshot(usage) => {
                self.outcome.usage = usage;
                Flow::Continue
            }
            RecordKind::Progress if !self.terminal_seen => {
                self.event(Event::Progress);
                Flow::Progress
            }
            RecordKind::Text(text) if !self.terminal_seen => {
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
                    return Flow::Progress;
                }
                Flow::Continue
            }
            RecordKind::Structured(value) if !self.terminal_seen => {
                if self.structured.is_some() || value.to_string().len() > limits.result_bytes {
                    self.invalid_structured = true;
                } else {
                    self.structured = Some(value);
                }
                Flow::Continue
            }
            // Tool records after a terminal are invalid, but reconciliation still denies approvals.
            RecordKind::Approval { eligible, tool } if stopping || !self.terminal_seen => {
                let allowed = self.tool_allowed(&tool);
                let allow = !stopping && !self.terminal_seen && eligible && allowed;
                if !allow {
                    self.tool_denied(allowed.then_some(tool));
                }
                Flow::Approval(allow)
            }
            RecordKind::Tool { name, status } if !self.terminal_seen => {
                if self.tool_allowed(&name) {
                    self.event(Event::Tool { name, status });
                }
                Flow::Progress
            }
            RecordKind::Denied { tool } if !self.terminal_seen => {
                self.tool_denied(tool.filter(|name| self.tool_allowed(name)));
                Flow::Progress
            }
            RecordKind::Violation => {
                self.diagnostic(Diagnostic::ToolViolation);
                Flow::Violation
            }
            RecordKind::Terminal { operation_id, .. }
                if operation_id != self.outcome.operation_id =>
            {
                Flow::Continue
            }
            RecordKind::Terminal {
                status,
                effective_model,
                diagnostic,
                ..
            } if !self.terminal_seen => {
                self.terminal_seen = true;
                self.outcome.provider_status = Some(status);
                self.outcome.effective_model = effective_model;
                self.outcome.status = status;
                if let Some(diagnostic) = diagnostic {
                    self.diagnostic(diagnostic);
                    if diagnostic == Diagnostic::RateLimited {
                        self.outcome.status = FinalStatus::Failed;
                    }
                }
                Flow::Progress
            }
            _ => {
                self.invalid_terminal = true;
                self.outcome.status = FinalStatus::Uncertain;
                self.diagnostic(Diagnostic::InvalidTerminal);
                Flow::Stop
            }
        }
    }

    fn tool_allowed(&self, name: &str) -> bool {
        self.profile
            .policy()
            .is_some_and(|policy| policy.allowed_tools.contains(name))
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

    fn finish(mut self) -> Outcome {
        if self.outcome.status == FinalStatus::Completed {
            let contract_failed = self.outcome.diagnostics.iter().any(|diagnostic| {
                matches!(
                    diagnostic,
                    Diagnostic::RecordLimit
                        | Diagnostic::WireLimit
                        | Diagnostic::ResultLimit
                        | Diagnostic::ModelUnavailable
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
        self.outcome.timings.total = self.received.elapsed();
        tracing::debug!(
            operation_id = self.outcome.operation_id,
            transport = ?self.outcome.transport,
            provider = ?self.outcome.provider,
            status = ?self.outcome.status,
            accepted = self.accepted,
            timings = ?self.outcome.timings,
            diagnostics = ?self.outcome.diagnostics,
            "connector operation finalized"
        );
        self.outcome
    }
}

enum Flow {
    Continue,
    Progress,
    Approval(bool),
    Stop,
    Violation,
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

#[cfg(test)]
pub(crate) mod tests;

fn shared<K: Eq + std::hash::Hash, V>(
    map: &Mutex<HashMap<K, Weak<V>>>,
    key: K,
    make: impl FnOnce() -> V,
) -> Arc<V> {
    let mut map = map.lock().expect("runtime registry");
    if let Some(value) = map.get(&key).and_then(Weak::upgrade) {
        return value;
    }
    map.retain(|_, value| value.strong_count() != 0);
    let value = Arc::new(make());
    map.insert(key, Arc::downgrade(&value));
    value
}

/// Native provider conversation bound to an immutable profile snapshot.
pub struct Session {
    connector: Connector,
    profile: ResolvedProfile,
    identity: SessionIdentity,
    options: SessionOptions,
    gate: Arc<Semaphore>,
}

impl Session {
    /// Returns its opaque continuation handle when persistence was authorized.
    pub fn handle(&self) -> Option<SessionHandle> {
        self.options.persistent.then(|| SessionHandle {
            owner: self.connector.inner.handle_owner,
            scope: self.profile.scope.clone(),
            model: self.profile.profile.model.clone(),
            identity: self.identity.clone(),
        })
    }

    /// Submits new input to this conversation.
    ///
    /// Some routes create the provider conversation on the first send.
    pub async fn send(&self, request: Request) -> Result<Operation, Error> {
        self.connector
            .submit(self.profile.clone(), request, Some(self), false)
            .await
    }

    /// Attempts native compaction and reports its final correlated outcome.
    pub async fn compact(&self, options: CompactOptions) -> Result<CompactOutcome, Error> {
        let mut request = Request::default();
        request.limits.wall_time = options.wall_time;
        let operation = self
            .connector
            .submit(self.profile.clone(), request, Some(self), true)
            .await?;
        Ok(CompactOutcome {
            outcome: operation.result().await,
        })
    }

    /// Starts a replacement conversation using this session's profile.
    pub async fn clear(&self) -> Result<Self, Error> {
        let replacement = self
            .connector
            .open_session(self.profile.clone(), None, self.options)
            .await?;
        if replacement.identity == self.identity {
            return Err(Error::SessionUnavailable);
        }
        Ok(replacement)
    }
}

async fn check_adapter(
    adapter: Option<Arc<dyn Adapter>>,
    profile: &ResolvedProfile,
) -> AdapterCheck {
    let mut checked = match adapter {
        Some(adapter) => timeout(profile.profile.limits.startup, adapter.check(profile))
            .await
            .unwrap_or_default(),
        None => AdapterCheck::default(),
    };
    checked.report.configuration = StageStatus::Passed;
    checked
}

impl Mode {
    fn session(options: SessionOptions) -> Self {
        if options.persistent {
            Self::Retained
        } else {
            Self::Nonpersistent
        }
    }
}

fn matching<'a>(
    check: &'a AdapterCheck,
    scope: &'a Scope,
    model: &'a str,
) -> impl Iterator<Item = &'a Evidence> + Clone {
    let now = Instant::now();
    check.evidence.iter().filter(move |evidence| {
        &evidence.scope == scope
            && evidence.model == model
            && check.report.provider_version.as_ref() == Some(&evidence.provider_version)
            && evidence.expires > now
    })
}

fn status(
    check: &AdapterCheck,
    scope: &Scope,
    model: &str,
    capability: Capability,
) -> CapabilityStatus {
    let evidence = matching(check, scope, model);
    let mut rows = evidence
        .clone()
        .filter(|evidence| evidence.capabilities.contains(&capability));
    let Some(first) = rows.next() else {
        return CapabilityStatus::Unknown;
    };
    for row in std::iter::once(first).chain(rows) {
        if row.status != first.status
            || evidence
                .clone()
                .filter(|candidate| candidate.matches(row.mode, &row.capabilities))
                .nth(1)
                .is_some()
        {
            return CapabilityStatus::Unknown;
        }
    }
    first.status
}

impl Evidence {
    fn matches(&self, mode: Mode, capabilities: &[Capability]) -> bool {
        self.mode == mode
            && self.capabilities.len() == capabilities.len()
            && capabilities
                .iter()
                .all(|capability| self.capabilities.contains(capability))
    }
}

fn require(
    checked: &AdapterCheck,
    profile: &ResolvedProfile,
    model: &str,
    mode: Mode,
    capabilities: &[Capability],
) -> Result<(), Error> {
    let mut rows =
        matching(checked, &profile.scope, model).filter(|row| row.matches(mode, capabilities));
    if rows
        .next()
        .is_some_and(|row| row.status == CapabilityStatus::Verified)
        && rows.next().is_none()
    {
        Ok(())
    } else {
        let capability = capabilities
            .iter()
            .copied()
            .find(|capability| {
                status(checked, &profile.scope, model, *capability) != CapabilityStatus::Verified
            })
            .unwrap_or(capabilities[0]);
        Err(Error::CapabilityUnavailable(capability))
    }
}

struct Prepared {
    model: String,
    mode: Mode,
    required: Vec<Capability>,
    validator: Option<jsonschema::Validator>,
    wall: Duration,
    stop: Duration,
    cleanup: Duration,
}

impl Prepared {
    fn new(profile: &ResolvedProfile, request: &Request, compact: bool) -> Result<Self, Error> {
        let profile = &profile.profile;
        let limits = &profile.limits;
        let model = match request.options.route() {
            Some((provider, model)) if provider == profile.config.provider() => {
                model.unwrap_or(&profile.model)
            }
            Some(_) => return Err(Error::InvalidRequest),
            None => &profile.model,
        };
        if model.trim().is_empty() || (request.messages.is_empty() && !compact) {
            return Err(Error::InvalidRequest);
        }
        let mut required = Vec::new();
        let mut size = 0usize;
        for message in &request.messages {
            if message.parts.is_empty()
                || (profile.config.provider() == Provider::Codex && message.role != Role::User)
            {
                return Err(Error::InvalidRequest);
            }
            for part in &message.parts {
                let length = match part {
                    Part::Text(text) => text.len(),
                    Part::Image { media_type, bytes }
                        if !bytes.is_empty() && media_type.starts_with("image/") =>
                    {
                        if !required.contains(&Capability::ImageInput) {
                            required.push(Capability::ImageInput);
                        }
                        bytes.len().saturating_add(media_type.len())
                    }
                    Part::Image { .. } => return Err(Error::InvalidRequest),
                };
                size = size.saturating_add(length);
            }
        }
        if size > limits.request_bytes {
            return Err(Error::InvalidRequest);
        }
        if matches!(profile.config.provider(), Provider::Claude | Provider::Qwen) {
            joined_prompt(request, profile.config.provider(), limits.request_bytes)?;
            size = size.saturating_add(request.messages.len().saturating_sub(1).saturating_mul(2));
            if size > limits.request_bytes {
                return Err(Error::InvalidRequest);
            }
        }
        let validator = match &request.output {
            OutputMode::Text => None,
            OutputMode::JsonSchema(schema) => {
                if schema.to_string().len() > limits.request_bytes - size {
                    return Err(Error::InvalidRequest);
                }
                required.push(Capability::StructuredOutput);
                Some(
                    jsonschema::options()
                        .with_retriever(InlineSchemas)
                        .build(schema)
                        .map_err(|_| Error::InvalidRequest)?,
                )
            }
        };
        if compact {
            required.push(Capability::Compaction);
        }
        Ok(Self {
            model: model.to_owned(),
            mode: Mode::OneShot,
            required,
            validator,
            wall: limits.wall_time.choose(request.limits.wall_time)?,
            stop: limits.stop_wait.choose(request.limits.stop_wait)?,
            cleanup: limits.cleanup.choose(request.limits.cleanup)?,
        })
    }
}

struct InlineSchemas;

impl jsonschema::Retrieve for InlineSchemas {
    fn retrieve(
        &self,
        _: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        Err("external schema retrieval is disabled".into())
    }
}
