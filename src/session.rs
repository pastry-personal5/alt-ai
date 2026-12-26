use crate::{
    Client,
    api::*,
    operation::Operation,
    profile::{ResolvedProfile, Scope},
};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::sync::Semaphore;
use tokio::time::Instant;

/// Opaque, in-memory reference bound to its client, profile, and model.
#[derive(Clone, Eq, PartialEq)]
pub struct SessionHandle {
    pub(crate) owner: u64,
    pub(crate) scope: Scope,
    pub(crate) profile_default: String,
    pub(crate) model: Option<String>,
    pub(crate) identity: SessionIdentity,
}

#[derive(Clone)]
pub(crate) enum SessionIdentity {
    Loaded(String),
    Deferred {
        key: u64,
        provider_id: Arc<OnceLock<String>>,
    },
}

impl SessionIdentity {
    pub(crate) fn provider_id(&self) -> Option<&str> {
        match self {
            Self::Loaded(id) => Some(id),
            Self::Deferred { provider_id, .. } => provider_id.get().map(String::as_str),
        }
    }

    pub(crate) fn gate_key(&self) -> String {
        match self {
            Self::Loaded(id) => format!("loaded:{id}"),
            Self::Deferred { key, .. } => format!("local:{key}"),
        }
    }
}

impl PartialEq for SessionIdentity {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loaded(first), Self::Loaded(second)) => first == second,
            (Self::Deferred { key: first, .. }, Self::Deferred { key: second, .. }) => {
                first == second
            }
            _ => false,
        }
    }
}

impl Eq for SessionIdentity {}

/// Options for opening a native session.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SessionOptions {
    /// Model ID to pin for this session. Omission pins the profile default.
    pub model: Option<String>,
    /// Permit the provider to retain history and expose an in-memory continuation handle.
    pub persistent: bool,
}

/// Options for compacting native session history.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CompactOptions {
    /// Optional bound on time spent compacting.
    pub wall_time: Option<Duration>,
}

/// Result of a native compaction attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct CompactOutcome {
    /// Final outcome of the compaction operation.
    pub outcome: Outcome,
}

/// Native provider conversation bound to an immutable profile snapshot.
pub struct Session {
    pub(crate) client: Client,
    pub(crate) profile: ResolvedProfile,
    pub(crate) identity: SessionIdentity,
    pub(crate) options: SessionOptions,
    pub(crate) profile_default: String,
    pub(crate) gate: Arc<Semaphore>,
}

impl Session {
    /// Returns its opaque continuation handle when persistence was authorized.
    pub fn handle(&self) -> Option<SessionHandle> {
        self.options.persistent.then(|| SessionHandle {
            owner: self.client.inner.handle_owner,
            scope: self.profile.scope.clone(),
            profile_default: self.profile_default.clone(),
            model: self.options.model.clone(),
            identity: self.identity.clone(),
        })
    }

    /// Submits new input to this conversation.
    ///
    /// Some connectors create the provider conversation on the first send.
    pub async fn run(&self, request: Request) -> Result<Operation, Error> {
        let received = Instant::now();
        self.client
            .submit(
                self.profile.clone(),
                request,
                Some(self),
                false,
                None,
                received,
            )
            .await
    }

    /// Attempts native compaction and reports its final correlated outcome.
    pub async fn compact(&self, options: CompactOptions) -> Result<CompactOutcome, Error> {
        let received = Instant::now();
        let mut request = Request::default();
        request.limits.wall_time = options.wall_time;
        let operation = self
            .client
            .submit(
                self.profile.clone(),
                request,
                Some(self),
                true,
                None,
                received,
            )
            .await?;
        Ok(CompactOutcome {
            outcome: operation.result().await,
        })
    }

    /// Starts a replacement conversation using this session's profile.
    pub async fn clear(&self) -> Result<Self, Error> {
        let mut profile = self.profile.clone();
        profile.profile.model.clone_from(&self.profile_default);
        let replacement = self
            .client
            .open_session(profile, None, self.options.clone())
            .await?;
        if replacement.identity == self.identity {
            return Err(Error::SessionUnavailable);
        }
        Ok(replacement)
    }
}
