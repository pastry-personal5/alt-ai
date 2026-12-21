//! Request support lookup for an inspected profile and model.

use super::{
    Mode, OperationKind, TurnShape,
    capability::{EVIDENCE_LIFETIME, Match, allows_unqualified, find_match},
    request::{Prepared, validate_session_request},
};
use crate::{api::*, connector::ConnectorCheck, profile::ResolvedProfile};
use tokio::time::Instant;

/// Private half of a [`CapabilityReport`], used to match later lookups.
pub(crate) struct Observation {
    pub(crate) checked: ConnectorCheck,
    pub(crate) profile: ResolvedProfile,
    /// Taken before the first provider contact, so it expires before any row.
    pub(crate) started: Instant,
}

impl CapabilityReport {
    /// Whether the observation is too old to support an optional request.
    pub fn is_expired(&self) -> bool {
        self.observation.started.elapsed() >= EVIDENCE_LIFETIME
    }

    /// Decides whether a request of this shape can run, without any I/O.
    ///
    /// Returns [`Error::InvalidRequest`] for a shape the connector can't
    /// represent, as submission does. The answer is advisory, and
    /// [`CapabilityReport::conditions`] lists what it can't cover. Baseline
    /// text and restrictions don't expire.
    pub fn support(&self, shape: &RequestShape) -> Result<Support, Error> {
        let Observation {
            checked, profile, ..
        } = &*self.observation;
        let turn = turn_shape(profile, shape)?;
        if let Some(answer) = crate::connector::restriction(profile, &turn, &checked.report) {
            return Ok(answer);
        }
        let features = turn.features();
        if features.is_empty() {
            return Ok(Support::Baseline);
        }
        let combination = CapabilityCombination::new(&features);
        Ok(if self.is_expired() {
            Support::Unknown(UnknownReason::Expired)
        } else {
            match find_match(checked, profile, &turn, &features) {
                Match::One(CapabilityStatus::Verified) => Support::Verified,
                Match::One(CapabilityStatus::Unsupported) => {
                    Support::Unsupported(UnsupportedReason::Incompatible(combination))
                }
                Match::Many => Support::Unknown(UnknownReason::Ambiguous(combination)),
                Match::One(CapabilityStatus::Unknown) | Match::None => {
                    if observed(&profile.profile.config, &checked.report)
                        && allows_unqualified(profile, &turn, &checked.report)
                    {
                        let image_allowed = !turn.has_images()
                            || match &profile.profile.config {
                                ConnectorConfig::Ollama(_)
                                | ConnectorConfig::OllamaLocal { .. }
                                | ConnectorConfig::Omlx(_) => self
                                    .image_input
                                    .as_ref()
                                    .is_some_and(|declaration| declaration.supported),
                                _ => self
                                    .image_input
                                    .as_ref()
                                    .is_none_or(|declaration| declaration.supported),
                            };
                        if image_allowed {
                            return Ok(Support::AllowedUnqualified);
                        }
                    }
                    Support::Unknown(if observed(&profile.profile.config, &checked.report) {
                        UnknownReason::Unqualified(combination)
                    } else {
                        UnknownReason::ObservationFailed
                    })
                }
            }
        })
    }
}

/// Runs submission's own validation on placeholder content.
fn turn_shape(profile: &ResolvedProfile, shape: &RequestShape) -> Result<TurnShape, Error> {
    let session = |persistent| {
        if persistent {
            Mode::Retained
        } else {
            Mode::Nonpersistent
        }
    };
    let mode = match shape.operation {
        OperationShape::OneShot => Mode::OneShot,
        OperationShape::SessionTurn { persistent } | OperationShape::Compaction { persistent } => {
            session(persistent)
        }
    };
    let compact = matches!(shape.operation, OperationShape::Compaction { .. });
    let request = Request {
        messages: shape
            .messages
            .iter()
            .map(|message| Message {
                role: message.role,
                parts: message.parts.iter().map(placeholder).collect(),
            })
            .collect(),
        output: if shape.json_schema {
            OutputMode::JsonSchema(serde_json::json!({}))
        } else {
            OutputMode::Text
        },
        options: shape.options.clone(),
        ..Request::default()
    };
    if compact {
        // `Session::compact` takes no content or settings from the caller.
        if request != Request::default() {
            return Err(Error::InvalidRequest);
        }
    } else {
        let mut profile = profile.clone();
        profile.profile.limits = Limits::default();
        Prepared::new(&profile, &request, false)?;
        if mode != Mode::OneShot {
            validate_session_request(&profile, &request)?;
        }
    }
    let turn = TurnShape::new(&request, mode, compact);
    debug_assert_eq!(turn.operation == OperationKind::Compact, compact);
    Ok(turn)
}

fn placeholder(part: &PartShape) -> Part {
    match part {
        PartShape::Text => Part::Text("x".into()),
        PartShape::Image { media_type } => Part::Image {
            media_type: media_type.clone(),
            bytes: match media_type.as_str() {
                "image/jpeg" => crate::media::PLACEHOLDER_JPEG,
                "image/webp" => crate::media::PLACEHOLDER_WEBP,
                "image/heif" => crate::media::PLACEHOLDER_HEIF,
                _ => crate::media::RED_PNG,
            }
            .to_vec(),
        },
    }
}

/// Whether the stages this connector needs for its evidence rows passed.
fn observed(config: &ConnectorConfig, report: &CheckReport) -> bool {
    let passed = |stage| stage == StageStatus::Passed;
    report.provider_version.is_some()
        && match config {
            ConnectorConfig::Codex(_) => passed(report.authentication) && passed(report.model),
            ConnectorConfig::Claude(_) => passed(report.authentication),
            ConnectorConfig::Ollama(_) | ConnectorConfig::OllamaLocal { .. } => {
                passed(report.model)
            }
            ConnectorConfig::Omlx(_) => passed(report.authentication) && passed(report.model),
            ConnectorConfig::Qwen(_) | ConnectorConfig::QwenHeadless(_) => true,
            #[cfg(test)]
            ConnectorConfig::Echo => true,
        }
}
