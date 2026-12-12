use super::{OperationKind, RequestShape};
use crate::{
    SessionOptions,
    api::*,
    connector::{Connector, ConnectorCheck},
    profile::{ResolvedProfile, Scope},
};
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, timeout};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    OneShot,
    Retained,
    Nonpersistent,
}

pub(crate) struct CapabilityEvidence {
    pub(crate) capabilities: Vec<Capability>,
    pub(crate) mode: Mode,
    pub(crate) status: CapabilityStatus,
    pub(crate) shape: Option<RequestShape>,
    pub(crate) model: String,
    pub(crate) provider_version: String,
    pub(crate) scope: Scope,
    pub(crate) expires: Instant,
}

impl CapabilityEvidence {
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
            shape: None,
            model: profile.profile.model.clone(),
            provider_version: version.to_owned(),
            scope: profile.scope.clone(),
            // The row qualifies the exact observed release and profile policy.
            // This deadline bounds only the lifetime of this observation.
            expires: Instant::now() + Duration::from_secs(60),
        }
    }
}
pub(crate) async fn check_connector(
    connector: Option<Arc<dyn Connector>>,
    profile: &ResolvedProfile,
) -> ConnectorCheck {
    let mut checked = match connector {
        Some(connector) => timeout(profile.profile.limits.startup, connector.check(profile))
            .await
            .unwrap_or_default(),
        None => ConnectorCheck::default(),
    };
    checked.report.configuration = StageStatus::Passed;
    checked
}

impl Mode {
    pub(crate) fn session(options: &SessionOptions) -> Self {
        if options.persistent {
            Self::Retained
        } else {
            Self::Nonpersistent
        }
    }
}

fn matching<'a>(
    check: &'a ConnectorCheck,
    scope: &'a Scope,
    model: &'a str,
) -> impl Iterator<Item = &'a CapabilityEvidence> + Clone {
    let now = Instant::now();
    check.evidence.iter().filter(move |evidence| {
        &evidence.scope == scope
            && evidence.model == model
            && check.report.provider_version.as_ref() == Some(&evidence.provider_version)
            && evidence.expires > now
    })
}

pub(crate) fn status(
    check: &ConnectorCheck,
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
                .filter(|candidate| row.overlaps(candidate))
                .nth(1)
                .is_some()
        {
            return CapabilityStatus::Unknown;
        }
    }
    first.status
}

fn same_features(first: &[Capability], second: &[Capability]) -> bool {
    first.iter().all(|capability| second.contains(capability))
        && second.iter().all(|capability| first.contains(capability))
}

impl CapabilityEvidence {
    fn matches(&self, mode: Mode, capabilities: &[Capability]) -> bool {
        self.mode == mode && same_features(&self.capabilities, capabilities)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.matches(other.mode, &other.capabilities)
            && match (&self.shape, &other.shape) {
                (Some(first), Some(second)) => first == second,
                _ => true,
            }
    }

    fn applies(&self, shape: &RequestShape, features: &[Capability]) -> bool {
        let operation = if self.capabilities.contains(&Capability::Compaction) {
            OperationKind::Compact
        } else {
            OperationKind::Generate
        };
        self.matches(shape.mode, features)
            && shape.operation == operation
            && self
                .shape
                .as_ref()
                .is_none_or(|constraint| constraint == shape)
    }
}

pub(crate) fn require(
    checked: &ConnectorCheck,
    profile: &ResolvedProfile,
    shape: &RequestShape,
) -> Result<(), Error> {
    let model = &profile.profile.model;
    let mut features = shape.features();
    if matches!(profile.profile.config, ConnectorConfig::OllamaLocal { .. }) {
        // Endpoint and digest checks at startup retain their typed diagnostics.
        features.retain(|feature| *feature != Capability::ImageInput);
    }
    if features.is_empty() {
        return Ok(());
    }
    let mut rows =
        matching(checked, &profile.scope, model).filter(|row| row.applies(shape, &features));
    if rows
        .next()
        .is_some_and(|row| row.status == CapabilityStatus::Verified)
        && rows.next().is_none()
    {
        Ok(())
    } else if features.len() == 1 {
        Err(Error::CapabilityUnavailable(features[0]))
    } else {
        Err(Error::CapabilityCombinationUnavailable(
            CapabilityCombination::new(&features),
        ))
    }
}

pub(crate) fn needs_evidence(shape: &RequestShape, config: &ConnectorConfig) -> bool {
    shape.features().into_iter().any(|feature| {
        feature != Capability::ImageInput || !matches!(config, ConnectorConfig::OllamaLocal { .. })
    })
}

pub(crate) fn qualification_diagnostic(error: Error) -> Diagnostic {
    match error {
        Error::CapabilityCombinationUnavailable(_) => Diagnostic::CapabilityCombinationUnverified,
        _ => Diagnostic::CapabilityUnverified,
    }
}
