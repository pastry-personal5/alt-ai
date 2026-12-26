use super::{Worker, policy};
use crate::{
    Capability, DeclarationSource, ImageDeclaration, MessageShape, ModelInfo, ModelReasoning,
    PartShape, ReasoningEffort, Role, StageStatus,
    connector::cli::qualifies,
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode, OperationKind, TurnShape},
};
use serde_json::{Value, json};

// Qualified with the restricted model catalog.
const OPTION_MODES: &[(Mode, &[Capability])] = &[
    (Mode::OneShot, &[Capability::StructuredOutput]),
    (Mode::OneShot, &[Capability::ImageInput]),
    (Mode::Retained, &[Capability::NativeSession]),
    (
        Mode::Retained,
        &[Capability::NativeSession, Capability::Compaction],
    ),
];

pub(super) fn optional_evidence(
    profile: &ResolvedProfile,
    version: Option<&str>,
) -> Vec<CapabilityEvidence> {
    let config = policy::config(profile);
    let Some(version) = version.filter(|version| qualifies(version, "0.172.0")) else {
        return Vec::new();
    };
    if profile.profile.model != "gpt-5.6-luna"
        || config.filesystem.is_some()
        || !config.cli.policy.allowed_tools.is_empty()
    {
        return Vec::new();
    }
    let mut rows: Vec<_> = OPTION_MODES
        .iter()
        .filter(|(mode, _)| *mode != Mode::Retained || config.cli.policy.allow_persistence)
        .map(|&(mode, features)| CapabilityEvidence::verified(profile, version, mode, features))
        .collect();
    rows.push(CapabilityEvidence {
        shape: Some(TurnShape {
            operation: OperationKind::Generate,
            mode: Mode::OneShot,
            messages: vec![MessageShape::new(
                Role::User,
                vec![
                    PartShape::Text,
                    PartShape::Image {
                        media_type: "image/png".into(),
                    },
                ],
            )],
            schema: true,
            codex_effort: Some(ReasoningEffort::Low),
            qwen_effort: None,
        }),
        ..CapabilityEvidence::verified(
            profile,
            version,
            Mode::OneShot,
            &[Capability::ImageInput, Capability::StructuredOutput],
        )
    });
    rows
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

/// Returns the model's entry once every page has been read.
pub(super) async fn find_model(worker: &mut Worker, model: &str) -> Option<Value> {
    let (models, complete) = model_pages(worker).await;
    complete
        .then(|| models.into_iter().find(|entry| entry["model"] == model))
        .flatten()
}

/// An absent or malformed field declares nothing.
pub(super) fn image_declaration(entry: &Value) -> Option<ImageDeclaration> {
    entry["inputModalities"]
        .as_array()
        .map(|modalities| ImageDeclaration {
            supported: modalities.iter().any(|modality| modality == "image"),
            source: DeclarationSource::Model,
        })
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
        let next = match &page["nextCursor"] {
            Value::Null => return (models, true),
            Value::String(value) if value.is_empty() => return (models, true),
            Value::String(value) => value,
            _ => break,
        };
        if !seen.insert(next.clone()) {
            break;
        }
        cursor = Value::String(next.clone());
    }
    (models, false)
}

pub(super) fn model_info(entry: &Value) -> Option<ModelInfo> {
    let model = entry["model"].as_str().filter(|model| !model.is_empty())?;
    let supported = entry["supportedReasoningEfforts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| effort(&option["reasoningEffort"]))
        .collect::<Vec<_>>();
    let display_only = entry["supportedReasoningEfforts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| option["reasoningEffort"].as_str())
        .filter(|level| !level.is_empty() && effort_name(level).is_none())
        .map(str::to_owned)
        .collect();
    let default = effort(&entry["defaultReasoningEffort"]).filter(|e| supported.contains(e));
    Some(ModelInfo {
        model: model.to_owned(),
        display_name: entry["displayName"].as_str().map(str::to_owned),
        reasoning: ModelReasoning::Codex {
            supported,
            default,
            display_only,
        },
    })
}

fn effort(value: &Value) -> Option<ReasoningEffort> {
    effort_name(value.as_str()?)
}

fn effort_name(level: &str) -> Option<ReasoningEffort> {
    Some(match level {
        "none" => ReasoningEffort::Off,
        "minimal" => ReasoningEffort::Minimal,
        "low" => ReasoningEffort::Low,
        "medium" => ReasoningEffort::Medium,
        "high" => ReasoningEffort::High,
        "xhigh" => ReasoningEffort::ExtraHigh,
        "max" => ReasoningEffort::Max,
        _ => return None,
    })
}
