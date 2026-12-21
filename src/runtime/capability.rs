use super::{OperationKind, TurnShape};
use crate::{
    SessionOptions,
    api::*,
    connector::{Connector, ConnectorCheck},
    profile::{ResolvedProfile, Scope},
};
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, timeout};

/// Longest time an observation can support an optional request.
pub(super) const EVIDENCE_LIFETIME: Duration = Duration::from_secs(60);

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
    pub(crate) shape: Option<TurnShape>,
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
            expires: Instant::now() + EVIDENCE_LIFETIME,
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
    // A combination that failed says nothing about each capability alone.
    let mut rows = evidence.clone().filter(|evidence| {
        evidence.capabilities.contains(&capability)
            && (evidence.status != CapabilityStatus::Unsupported
                || evidence.capabilities.len() == 1)
    });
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

    fn applies(&self, shape: &TurnShape, features: &[Capability]) -> bool {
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

/// Rows that cover a request shape.
pub(super) enum Match {
    None,
    One(CapabilityStatus),
    Many,
}

pub(super) fn find_match(
    checked: &ConnectorCheck,
    profile: &ResolvedProfile,
    shape: &TurnShape,
    features: &[Capability],
) -> Match {
    let mut rows = matching(checked, &profile.scope, &profile.profile.model)
        .filter(|row| row.applies(shape, features));
    match (rows.next(), rows.next()) {
        (None, _) => Match::None,
        (Some(row), None) => Match::One(row.status),
        (Some(_), Some(_)) => Match::Many,
    }
}

/// Whether the opt-in policy covers this implemented one-shot request path.
pub(super) fn allows_unqualified(
    profile: &ResolvedProfile,
    shape: &TurnShape,
    report: &CheckReport,
) -> bool {
    profile.allow_unqualified_one_shot
        && !shape.in_session()
        && matches!(
            profile.profile.config,
            ConnectorConfig::Codex(_)
                | ConnectorConfig::Claude(_)
                | ConnectorConfig::Ollama(_)
                | ConnectorConfig::OllamaLocal { .. }
                | ConnectorConfig::Omlx(_)
        )
        && crate::connector::restriction(profile, shape, report).is_none()
        && ![
            report.configuration,
            report.transport,
            report.authentication,
            report.model,
            report.tools,
        ]
        .contains(&StageStatus::Failed)
}

pub(crate) fn require(
    checked: &ConnectorCheck,
    profile: &ResolvedProfile,
    shape: &TurnShape,
) -> Result<(), Error> {
    let mut features = shape.features();
    if matches!(profile.profile.config, ConnectorConfig::OllamaLocal { .. }) {
        // Endpoint and digest checks at startup retain their typed diagnostics.
        features.retain(|feature| *feature != Capability::ImageInput);
    }
    if features.is_empty() {
        return Ok(());
    }
    let matched = find_match(checked, profile, shape, &features);
    if matches!(matched, Match::One(CapabilityStatus::Verified))
        || (matches!(matched, Match::None | Match::One(CapabilityStatus::Unknown))
            && allows_unqualified(profile, shape, &checked.report))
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

pub(crate) fn needs_evidence(shape: &TurnShape, config: &ConnectorConfig) -> bool {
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
