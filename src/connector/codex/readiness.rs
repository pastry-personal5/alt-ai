use super::{Worker, policy};
use crate::{
    Capability, OutputMode, Part, StageStatus, connector::Turn, profile::ResolvedProfile,
    runtime::Mode,
};
use serde_json::{Value, json};

// Qualified on App Server 0.172.0 with the restricted model catalog.
pub(super) const OPTION_MODES: &[(Mode, &[Capability])] = &[
    (Mode::OneShot, &[Capability::StructuredOutput]),
    (Mode::OneShot, &[Capability::ImageInput]),
    (Mode::Retained, &[Capability::NativeSession]),
    (
        Mode::Retained,
        &[Capability::NativeSession, Capability::Compaction],
    ),
];

pub(super) fn qualified(
    profile: &ResolvedProfile,
    version: Option<&str>,
    model: &str,
    mode: Mode,
    features: &[Capability],
) -> bool {
    let config = policy::config(profile);
    version == Some("0.172.0")
        && model == "gpt-5.6-luna"
        && config.filesystem.is_none()
        && config.cli.policy.allowed_tools.is_empty()
        && (mode != Mode::Retained || config.cli.policy.allow_persistence)
        && OPTION_MODES.contains(&(mode, features))
}

pub(super) fn option_features(work: &Turn) -> Vec<Capability> {
    let mut features = Vec::new();
    if matches!(work.request.output, OutputMode::JsonSchema(_)) {
        features.push(Capability::StructuredOutput);
    }
    if work
        .request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, Part::Image { .. }))
    {
        features.push(Capability::ImageInput);
    }
    if work.native_session.is_some() {
        features.push(Capability::NativeSession);
    }
    if work.compact {
        features.push(Capability::Compaction);
    }
    features
}

pub(super) fn authentication(value: &Value) -> StageStatus {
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

pub(super) async fn model_status(worker: &mut Worker, model: &str) -> StageStatus {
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
