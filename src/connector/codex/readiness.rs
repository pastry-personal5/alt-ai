use super::{Worker, policy};
use crate::{
    Capability, ModelInfo, ModelReasoning, OutputMode, Part, ReasoningEffort, StageStatus,
    connector::Turn, profile::ResolvedProfile, runtime::Mode,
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
    let (models, _) = model_pages(worker).await;
    if models.iter().any(|entry| entry["model"] == model) {
        StageStatus::Passed
    } else {
        StageStatus::Unknown
    }
}

/// Lists every model page, or `None` if any page fails.
pub(super) async fn list_models(worker: &mut Worker) -> Option<Vec<ModelInfo>> {
    let (models, complete) = model_pages(worker).await;
    complete.then(|| models.iter().filter_map(model_info).collect())
}

/// Returns the entries read and whether the last page was reached.
async fn model_pages(worker: &mut Worker) -> (Vec<Value>, bool) {
    let mut cursor = Value::Null;
    let mut seen = std::collections::HashSet::new();
    let mut models = Vec::new();
    for _ in 0..10 {
        let Ok(Ok(page)) = worker.call("model/list", json!({"cursor":cursor})).await else {
            break;
        };
        let Some(entries) = page["data"].as_array() else {
            break;
        };
        models.extend(entries.iter().cloned());
        let Some(next) = page["nextCursor"].as_str().filter(|next| !next.is_empty()) else {
            return (models, true);
        };
        if !seen.insert(next.to_owned()) {
            break;
        }
        cursor = Value::String(next.to_owned());
    }
    (models, false)
}

fn model_info(entry: &Value) -> Option<ModelInfo> {
    let model = entry["model"].as_str().filter(|model| !model.is_empty())?;
    let supported = entry["supportedReasoningEfforts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| effort(&option["reasoningEffort"]))
        .collect::<Vec<_>>();
    let default = effort(&entry["defaultReasoningEffort"]).filter(|e| supported.contains(e));
    Some(ModelInfo {
        model: model.to_owned(),
        display_name: entry["displayName"].as_str().map(str::to_owned),
        reasoning: ModelReasoning::Codex { supported, default },
    })
}

// shortcut: drops levels ReasoningEffort lacks (max, ultra); add variants in a major release.
fn effort(value: &Value) -> Option<ReasoningEffort> {
    Some(match value.as_str()? {
        "low" => ReasoningEffort::Low,
        "medium" => ReasoningEffort::Medium,
        "high" => ReasoningEffort::High,
        "xhigh" => ReasoningEffort::ExtraHigh,
        _ => return None,
    })
}
