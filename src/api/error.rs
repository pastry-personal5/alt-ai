use super::{Capability, CredentialRef, Diagnostic};
use std::{fmt, future::Future, pin::Pin};

/// Resolves a caller-owned credential reference to its current secret.
///
/// The client calls once per credentialed check, inspection, or admitted operation.
/// It never reuses a secret for a later call.
/// The returned future must be safe to drop on cancellation or timeout.
pub trait CredentialResolver: Send + Sync {
    /// Looks up the secret associated with the configured reference.
    fn resolve<'a>(
        &'a self,
        credential: &'a CredentialRef,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, CredentialError>> + Send + 'a>>;
}

/// Opaque secret whose debug representation is redacted.
///
/// Dropping the secret does not wipe its memory.
pub struct Secret(pub(crate) String);

impl Secret {
    /// Wraps the resolved credential value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// Credential resolution failed. The error carries no private details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CredentialError;

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("credential resolution failed")
    }
}

impl std::error::Error for CredentialError {}

/// The set of capabilities for a request that could not be qualified.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct CapabilityCombination(u8);

impl CapabilityCombination {
    const CAPABILITIES: [Capability; 5] = [
        Capability::ImageInput,
        Capability::StructuredOutput,
        Capability::NativeSession,
        Capability::Compaction,
        Capability::Cancellation,
    ];

    pub(crate) fn new(capabilities: &[Capability]) -> Self {
        let mut bits = 0;
        for (index, capability) in Self::CAPABILITIES.into_iter().enumerate() {
            if capabilities.contains(&capability) {
                bits |= 1 << index;
            }
        }
        Self(bits)
    }

    /// Returns each capability in the combination once.
    pub fn iter(self) -> impl Iterator<Item = Capability> {
        Self::CAPABILITIES
            .into_iter()
            .enumerate()
            .filter_map(move |(index, capability)| {
                (self.0 & (1 << index) != 0).then_some(capability)
            })
    }
}

impl fmt::Debug for CapabilityCombination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// Rejection before an operation is returned, or failure opening a session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// Profile configuration is invalid or inaccessible.
    InvalidProfile,
    /// The request is invalid or cannot be represented.
    InvalidRequest,
    /// This build has no implementation for the profile's connector.
    ConnectorUnavailable,
    /// A required capability lacks verification in scope.
    CapabilityUnavailable(Capability),
    /// No qualification covers the requested capabilities together.
    CapabilityCombinationUnavailable(CapabilityCombination),
    /// Admission cannot accept more queued requests.
    QueueFull,
    /// Native handle belongs to a different client, profile scope, or model.
    SessionScopeMismatch,
    /// Session creation or resumption failed.
    SessionUnavailable,
    /// The connector can't list models, or the provider didn't return a list.
    ModelListUnavailable,
    /// The provider's model list could not be read, for this reason. Only oMLX
    /// reports a reason.
    ModelListFailed(Diagnostic),
    /// The operation ended, so it accepts no more audio.
    AudioInputClosed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProfile => f.write_str("invalid connector profile"),
            Self::InvalidRequest => f.write_str("invalid connector request"),
            Self::ConnectorUnavailable => f.write_str("connector unavailable"),
            Self::CapabilityUnavailable(capability) => {
                write!(f, "unverified capability: {capability:?}")
            }
            Self::CapabilityCombinationUnavailable(features) => {
                write!(f, "unverified capability combination: {features:?}")
            }
            Self::QueueFull => f.write_str("connector queue is full"),
            Self::SessionScopeMismatch => f.write_str("native session scope mismatch"),
            Self::SessionUnavailable => f.write_str("native session unavailable"),
            Self::ModelListUnavailable => f.write_str("model list unavailable"),
            Self::ModelListFailed(diagnostic) => write!(f, "model list failed: {diagnostic:?}"),
            Self::AudioInputClosed => f.write_str("audio input is closed"),
        }
    }
}

impl std::error::Error for Error {}

/// The provisional stream was already claimed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventStreamTaken;

impl fmt::Display for EventStreamTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("provisional event stream was already taken")
    }
}

impl std::error::Error for EventStreamTaken {}
