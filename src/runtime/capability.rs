use crate::{
    SessionOptions,
    api::*,
    connector::{Connector, ConnectorCheck},
    profile::{ResolvedProfile, Scope},
};
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, timeout};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Mode {
    OneShot,
    Retained,
    Nonpersistent,
}

pub(crate) struct CapabilityEvidence {
    pub(crate) capabilities: Vec<Capability>,
    pub(crate) mode: Mode,
    pub(crate) status: CapabilityStatus,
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
    pub(crate) fn session(options: SessionOptions) -> Self {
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
                .filter(|candidate| candidate.matches(row.mode, &row.capabilities))
                .nth(1)
                .is_some()
        {
            return CapabilityStatus::Unknown;
        }
    }
    first.status
}

impl CapabilityEvidence {
    fn matches(&self, mode: Mode, capabilities: &[Capability]) -> bool {
        self.mode == mode
            && self.capabilities.len() == capabilities.len()
            && capabilities
                .iter()
                .all(|capability| self.capabilities.contains(capability))
    }
}

pub(crate) fn require(
    checked: &ConnectorCheck,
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
