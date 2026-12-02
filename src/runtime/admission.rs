use crate::{
    Client, Error,
    connector::Connector,
    profile::{ResolvedProfile, Scope},
    session::SessionIdentity,
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};

pub(crate) struct Runtime {
    pub(crate) handle_owner: u64,
    pub(crate) connectors: Vec<Arc<dyn Connector>>,
    pub(crate) next_id: AtomicU64,
    profiles: Mutex<HashMap<Scope, Weak<Admission>>>,
    sessions: Mutex<HashMap<(Scope, String), Weak<Semaphore>>>,
    workers: Arc<Semaphore>,
    endpoints: Mutex<HashMap<String, Weak<Semaphore>>>,
    admission_lock: Mutex<()>,
    capacity_changed: Notify,
}

pub(super) const MAX_ACTIVE_WORKERS: usize = 32;
pub(super) const MAX_ACTIVE_PER_ENDPOINT: usize = 8;

impl Runtime {
    pub(crate) fn new(connectors: Vec<Arc<dyn Connector>>) -> Self {
        static NEXT_OWNER: AtomicU64 = AtomicU64::new(0);
        Self {
            handle_owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            connectors,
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

pub(crate) struct AdmissionGates {
    runtime: Arc<Runtime>,
    profile: Arc<Admission>,
    endpoint: Option<Arc<Semaphore>>,
    session: Option<Arc<Semaphore>>,
}

pub(crate) enum Reservation {
    Active(ActiveAdmission),
    Queued(OwnedSemaphorePermit),
}

pub(crate) struct ActiveAdmission {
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
    pub(crate) fn reserve(&self) -> Result<Reservation, Error> {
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

    pub(crate) async fn enter(&self) -> ActiveAdmission {
        loop {
            let changed = self.runtime.capacity_changed.notified();
            if let Some(active) = self.try_enter() {
                return active;
            }
            changed.await;
        }
    }
}

impl Client {
    pub(crate) fn session_gate(&self, scope: &Scope, identity: &SessionIdentity) -> Arc<Semaphore> {
        shared(
            &self.inner.sessions,
            (scope.clone(), identity.gate_key()),
            || Semaphore::new(1),
        )
    }

    pub(crate) fn admission_gates(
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
}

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
