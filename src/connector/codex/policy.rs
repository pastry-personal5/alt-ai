use super::{
    turn,
    worker::{Message, Worker},
};
use crate::{
    CheckReport, ConnectorConfig, Diagnostic, StageStatus, Support, UnknownReason,
    UnsupportedReason,
    connector::ConnectorEventKind,
    connector::cli::{ProvenTools, Version, tool_stage},
    profile::ResolvedProfile,
    runtime::{Mode, TurnShape},
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    ffi::OsString,
};

pub(super) const FILESYSTEM_SERVER: &str = "alt_ai_filesystem";
const FILESYSTEM_TOOLS: &[&str] = &[
    "directory_tree",
    "get_file_info",
    "list_allowed_directories",
    "list_directory",
    "list_directory_with_sizes",
    "read_file",
    "read_media_file",
    "read_multiple_files",
    "read_text_file",
    "search_files",
];
const PROVEN_TOOLS: &ProvenTools = &[
    ("read_media_file", Version(0, 172, 0)),
    ("read_text_file", Version(0, 172, 0)),
    ("web_search", Version(0, 172, 0)),
];

const DISABLED_FEATURES: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "hooks",
    "code_mode",
    "code_mode_only",
    "multi_agent",
    "multi_agent_v2",
    "image_generation",
    "view_image",
    "sleep_tool",
    "tool_suggest",
    "request_permissions_tool",
    "send_message_to_user_async",
    "current_time_reminder",
    "token_budget",
    "deferred_executor",
    "goals",
];

pub(super) struct Thread {
    pub(super) id: String,
    pub(super) model: String,
}

pub(super) enum PrepareError {
    BeforeThread,
    Rejected(Diagnostic),
}

pub(super) fn config(profile: &ResolvedProfile) -> &crate::CodexConfig {
    let ConnectorConfig::Codex(config) = &profile.profile.config else {
        unreachable!("Codex connector profile")
    };
    config
}

pub(super) fn tools(profile: &ResolvedProfile, version: Option<Version>) -> StageStatus {
    eligibility(profile, version, PROVEN_TOOLS)
}

/// Limits that hold for a shape under this policy and observation.
pub(in crate::connector) fn restriction(
    profile: &ResolvedProfile,
    shape: &TurnShape,
    report: &CheckReport,
) -> Option<Support> {
    let policy = &config(profile).cli.policy;
    if shape.mode == Mode::Nonpersistent {
        return Some(Support::Unsupported(UnsupportedReason::NoConnectorPath));
    }
    // Without a version, a tool fails only if no version proves it.
    if tools(profile, None) == StageStatus::Failed
        || (shape.mode == Mode::Retained && !policy.allow_persistence)
    {
        return Some(Support::Unsupported(UnsupportedReason::ProfilePolicy));
    }
    if report.model == StageStatus::Failed {
        return Some(Support::Unsupported(UnsupportedReason::ModelUnavailable));
    }
    let version = report.provider_version.as_deref().and_then(Version::parse);
    match tools(profile, version) {
        StageStatus::Passed | StageStatus::Inapplicable => None,
        StageStatus::Failed => Some(Support::Unsupported(UnsupportedReason::ProviderVersion)),
        StageStatus::Unknown => Some(Support::Unknown(UnknownReason::ObservationFailed)),
    }
}

fn eligibility(
    profile: &ResolvedProfile,
    version: Option<Version>,
    proven: &ProvenTools,
) -> StageStatus {
    let config = config(profile);
    let allowed = &config.cli.policy.allowed_tools;
    let filesystem = config.filesystem.is_some();
    if filesystem && !(allowed.contains("read_text_file") && allowed.contains("read_media_file"))
        || allowed.iter().any(|name| {
            name != "web_search" && !(filesystem && FILESYSTEM_TOOLS.contains(&name.as_str()))
        })
    {
        return StageStatus::Failed;
    }
    tool_stage(&config.cli.policy, version, proven)
}

fn search_mode(profile: &ResolvedProfile) -> &'static str {
    if config(profile)
        .cli
        .policy
        .allowed_tools
        .contains("web_search")
    {
        "cached"
    } else {
        "disabled"
    }
}

pub(super) fn launch_args(profile: &ResolvedProfile, catalog_path: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["app-server", "--listen", "stdio://"]
        .map(Into::into)
        .to_vec();
    for &feature in DISABLED_FEATURES {
        args.extend(["--disable".into(), feature.into()]);
    }
    for setting in [
        format!("web_search=\"{}\"", search_mode(profile)),
        "tools.update_plan.enabled=false".to_owned(),
        "tools.experimental_request_user_input.enabled=false".to_owned(),
    ] {
        args.extend(["-c".into(), setting.into()]);
    }
    if let Some(path) = catalog_path {
        args.extend([
            "-c".into(),
            format!("model_catalog_json={}", json!(path)).into(),
        ]);
    }
    args
}

pub(super) enum Conversation<'a> {
    Ephemeral,
    Retained,
    Resume(&'a str),
}

pub(super) async fn prepare(
    worker: &mut Worker,
    profile: &ResolvedProfile,
    model: &str,
    conversation: Conversation<'_>,
) -> Result<Thread, PrepareError> {
    let config = config(profile);
    let workspace = config.cli.workspace.to_str().expect("validated workspace");
    let allowed = &config.cli.policy.allowed_tools;
    let rejected = || PrepareError::Rejected(Diagnostic::ToolUnavailable);

    let hooks = call(worker, "hooks/list", json!({"cwds":[workspace]}), true).await?;
    let entries = hooks["data"].as_array().ok_or_else(rejected)?;
    let [entry] = entries.as_slice() else {
        return Err(rejected());
    };
    if entry["cwd"] != workspace || !empty_array(&entry["hooks"]) || !empty_array(&entry["errors"])
    {
        return Err(rejected());
    }

    let result = call(
        worker,
        "config/read",
        json!({"cwd":workspace,"includeLayers":false}),
        true,
    )
    .await?;
    let settings = result["config"].as_object().ok_or_else(rejected)?;
    if let Some(path) = worker.catalog_path() {
        let features = settings
            .get("features")
            .and_then(Value::as_object)
            .ok_or_else(rejected)?;
        if settings.get("model_catalog_json").and_then(Value::as_str) != Some(path)
            || settings.get("web_search").and_then(Value::as_str) != Some(search_mode(profile))
            || DISABLED_FEATURES
                .iter()
                .any(|&name| features.get(name) != Some(&Value::Bool(false)))
        {
            return Err(rejected());
        }
    }
    let mut servers = Map::new();
    if let Some(mcp) = settings.get("mcp_servers").filter(|value| !value.is_null()) {
        for server in mcp.as_object().ok_or_else(rejected)?.keys() {
            if server == FILESYSTEM_SERVER {
                return Err(rejected());
            }
            servers.insert(server.clone(), json!({"enabled":false}));
        }
    }
    let filesystem_tools: HashSet<_> = allowed
        .iter()
        .map(String::as_str)
        .filter(|name| FILESYSTEM_TOOLS.contains(name))
        .collect();
    if let Some(filesystem) = &config.filesystem {
        let mut args = vec!["--read-only", "--confine-roots", "--", workspace];
        args.extend(
            filesystem
                .extra_folders
                .iter()
                .map(|folder| folder.to_str().expect("validated folder")),
        );
        let mut enabled: Vec<_> = filesystem_tools.iter().copied().collect();
        enabled.sort_unstable();
        servers.insert(
            FILESYSTEM_SERVER.into(),
            json!({
                "command":filesystem.command.to_str().expect("validated command"),
                "args":args, "required":true, "enabled_tools":enabled
            }),
        );
    }
    let ephemeral = matches!(conversation, Conversation::Ephemeral);
    let mut params = json!({
        "cwd":workspace,"model":model,"sandbox":"read-only",
        "approvalPolicy":"never","config":{"mcp_servers":servers}
    });
    let method = if let Conversation::Resume(id) = conversation {
        params["threadId"] = json!(id);
        params["excludeTurns"] = json!(true);
        "thread/resume"
    } else {
        params["ephemeral"] = json!(ephemeral);
        "thread/start"
    };
    let thread = call(worker, method, params, true).await?;
    let id = thread["thread"]["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(rejected)?;
    if matches!(conversation, Conversation::Resume(expected) if id != expected)
        || thread["thread"]["ephemeral"] != ephemeral
        || thread["sandbox"]["type"] != "readOnly"
        || thread["approvalPolicy"] != "never"
        || thread["cwd"] != workspace
        || thread["model"] != model
    {
        return Err(rejected());
    }

    let mut seen = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor = Value::Null;
    for _ in 0..10 {
        let page = call(
            worker,
            "mcpServerStatus/list",
            json!({"threadId":id,"detail":"full","cursor":cursor}),
            false,
        )
        .await?;
        for entry in page["data"].as_array().ok_or_else(rejected)? {
            let name = entry["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or_else(rejected)?;
            if !seen.insert(name.to_owned()) || !entry["toolsError"].is_null() {
                return Err(rejected());
            }
            let tools = entry["tools"].as_object().ok_or_else(rejected)?;
            let resources = entry["resources"].as_array().ok_or_else(rejected)?;
            let templates = entry["resourceTemplates"].as_array().ok_or_else(rejected)?;
            if name == FILESYSTEM_SERVER && config.filesystem.is_some() {
                if tools.keys().map(String::as_str).collect::<HashSet<_>>() != filesystem_tools {
                    return Err(rejected());
                }
                if tools
                    .iter()
                    .any(|(name, tool)| tool["name"] != name.as_str())
                {
                    return Err(rejected());
                }
            } else if !tools.is_empty() || !resources.is_empty() || !templates.is_empty() {
                return Err(rejected());
            }
        }
        if page["nextCursor"].is_null() {
            if config.filesystem.is_some() && !seen.contains(FILESYSTEM_SERVER) {
                return Err(rejected());
            }
            while let Some(message) = worker.buffered().map_err(PrepareError::Rejected)? {
                worker.deferred.push_back(message);
            }
            if !worker.remote_control_disabled() || unsafe_preparation(worker, profile, Some(id)) {
                return Err(rejected());
            }
            worker.deferred.clear();
            // A reserved retained worker may reload the same verified thread.
            let reserved_resume = cfg!(test) && matches!(conversation, Conversation::Resume(_));
            if !worker.remember_thread(id) && !reserved_resume {
                return Err(rejected());
            }
            return Ok(Thread {
                id: id.to_owned(),
                model: model.to_owned(),
            });
        }
        let next = page["nextCursor"]
            .as_str()
            .filter(|next| !next.is_empty())
            .ok_or_else(rejected)?;
        if !cursors.insert(next.to_owned()) {
            return Err(rejected());
        }
        cursor = Value::String(next.to_owned());
    }
    Err(rejected())
}

async fn call(
    worker: &mut Worker,
    method: &str,
    params: Value,
    before_thread: bool,
) -> Result<Value, PrepareError> {
    match worker.call(method, params).await {
        Ok(Ok(value)) if value.is_object() => Ok(value),
        Ok(_) => Err(PrepareError::Rejected(Diagnostic::ToolUnavailable)),
        Err(Diagnostic::TransportFailed) if before_thread => Err(PrepareError::BeforeThread),
        Err(Diagnostic::TransportFailed) => {
            Err(PrepareError::Rejected(Diagnostic::ToolUnavailable))
        }
        Err(error) => Err(PrepareError::Rejected(error)),
    }
}

pub(super) fn empty_array(value: &Value) -> bool {
    value.as_array().is_some_and(Vec::is_empty)
}

/// Checks process policy notifications. With no current thread, check all threads.
pub(super) fn unsafe_notification(
    method: &str,
    params: &Value,
    thread: Option<&str>,
    filesystem: bool,
) -> bool {
    if method == "remoteControl/status/changed" {
        return params["status"] != "disabled";
    }
    if thread
        .zip(params["threadId"].as_str())
        .is_some_and(|(a, b)| a != b)
    {
        return false;
    }
    match method {
        "hook/started" => true,
        "mcpServer/startupStatus/updated" => {
            !filesystem
                || params["name"] != FILESYSTEM_SERVER
                || !matches!(params["status"].as_str(), Some("starting" | "ready"))
        }
        _ => false,
    }
}

pub(super) fn unsafe_preparation(
    worker: &Worker,
    profile: &ResolvedProfile,
    thread: Option<&str>,
) -> bool {
    let config = config(profile);
    worker.deferred.iter().any(|message| {
        // If thread/start lost its response, notifications for threads already
        // used by this worker are stale. Other IDs may belong to the new thread.
        if thread.is_none()
            && let Message::Notification { method, params, .. } = message
            && method != "remoteControl/status/changed"
            && params["threadId"]
                .as_str()
                .is_some_and(|id| worker.knows_thread(id))
        {
            return false;
        }
        unsafe_message(
            message,
            thread,
            &config.cli.policy.allowed_tools,
            config.filesystem.is_some(),
        )
    })
}

pub(super) fn unsafe_message(
    message: &Message,
    thread: Option<&str>,
    tools: &BTreeSet<String>,
    filesystem: bool,
) -> bool {
    let Message::Notification { method, params, .. } = message else {
        return true;
    };
    if unsafe_notification(method, params, thread, filesystem) {
        return true;
    }
    if thread
        .zip(params["threadId"].as_str())
        .is_some_and(|(a, b)| a != b)
        || !matches!(method.as_str(), "item/started" | "item/completed")
    {
        return false;
    }
    matches!(
        turn::tool_record(
            &params["item"],
            method == "item/completed",
            tools,
            filesystem
        ),
        Ok(ConnectorEventKind::Violation | ConnectorEventKind::Denied { .. }) | Err(_)
    )
}

pub(super) fn resource_allowed(server: &str, tool: &str) -> bool {
    match server {
        FILESYSTEM_SERVER => matches!(
            tool,
            "list_mcp_resources" | "list_mcp_resource_templates" | "read_mcp_resource"
        ),
        "codex" => matches!(tool, "list_mcp_resources" | "list_mcp_resource_templates"),
        _ => false,
    }
}
