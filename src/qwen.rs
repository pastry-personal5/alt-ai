//! Qwen ACP preflight. The installed CLI has no verified session tool inventory.

use crate::{
    CheckReport, Diagnostic, Error, ProfileConfig, StageStatus, Transport,
    profile::{ProvenTools, ResolvedProfile, Version, check_tools, tool_stage},
    runtime::{Adapter, AdapterCheck, Exchange, SessionWork, Task, Work},
    transport::{CliPipe, probe},
};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path};

pub(crate) struct Qwen;

const PROVEN_TOOLS: &ProvenTools = &[];
// Workspace inventory observed on 0.26.4. Exclusion alone cannot qualify a session.
const KNOWN_TOOLS: &[&str] = &[
    "agent",
    "ask_user_question",
    "autofix_pr",
    "cron_create",
    "cron_delete",
    "cron_list",
    "edit",
    "enter_plan_mode",
    "enter_worktree",
    "exit_plan_mode",
    "exit_worktree",
    "get_goal",
    "glob",
    "grep_search",
    "list_agents",
    "loop_wakeup",
    "manage_memory",
    "monitor",
    "notebook_edit",
    "read_file",
    "read_mcp_resource",
    "record_artifact",
    "report_findings",
    "run_shell_command",
    "search_memory",
    "send_message",
    "skill",
    "task_stop",
    "tool_call",
    "tool_search",
    "update_goal",
    "web_fetch",
    "write_file",
    "zoom_image",
];

fn environment(profile: &ResolvedProfile) -> Vec<(OsString, OsString)> {
    let ProfileConfig::Qwen(cli) = &profile.profile.config else {
        unreachable!("Qwen profile required");
    };
    let home = cli
        .environment
        .get(std::ffi::OsStr::new("QWEN_HOME"))
        .cloned()
        .unwrap_or_else(|| cli.login_home.join(".qwen").into_os_string());
    vec![
        ("QWEN_TELEMETRY_ENABLED".into(), "0".into()),
        ("QWEN_HOME".into(), home),
    ]
}

fn arguments(profile: &ResolvedProfile, model: &str) -> Vec<OsString> {
    let policy = profile.policy().expect("CLI policy");
    let mut args: Vec<OsString> = [
        "--acp",
        "--safe-mode",
        "--approval-mode",
        "default",
        "--chat-recording=false",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    // A model ID beginning with a dash must remain a single option value.
    args.push(format!("--model={model}").into());
    args.push("--exclude-tools".into());
    args.extend(
        KNOWN_TOOLS
            .iter()
            .copied()
            .filter(|tool| !policy.allowed_tools.contains(*tool))
            .map(OsString::from),
    );
    args
}

async fn request(
    pipe: &mut CliPipe,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, Diagnostic> {
    let mut frame = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        .to_string()
        .into_bytes();
    frame.push(b'\n');
    pipe.queue_control(frame, false)?;
    while let Some(bytes) = pipe.next().await? {
        let frame: Value =
            serde_json::from_slice(&bytes).map_err(|_| Diagnostic::TransportFailed)?;
        if !frame.is_object() || frame["jsonrpc"] != "2.0" {
            return Err(Diagnostic::TransportFailed);
        }
        let method = frame.get("method");
        if method.is_some_and(|value| !value.is_string())
            || (method.is_some() && (frame.get("result").is_some() || frame.get("error").is_some()))
        {
            return Err(Diagnostic::TransportFailed);
        }
        if frame["id"] == id && method.is_none() {
            if frame.get("error").is_some() {
                return Err(Diagnostic::TransportFailed);
            }
            return frame
                .get("result")
                .filter(|result| result.is_object())
                .cloned()
                .ok_or(Diagnostic::TransportFailed);
        }
        if let Some(id) = frame
            .get("id")
            .filter(|id| id.is_string() || id.is_i64() || id.is_u64())
            && method.is_some()
        {
            let mut reply = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
                .to_string().into_bytes();
            reply.push(b'\n');
            pipe.queue_control(reply, false)?;
        }
    }
    Err(Diagnostic::TransportFailed)
}

async fn initialize(pipe: &mut CliPipe) -> Result<Option<String>, Diagnostic> {
    let result = request(
        pipe,
        1,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{}}),
    )
    .await?;
    if result["protocolVersion"] != 1 {
        return Err(Diagnostic::TransportFailed);
    }
    Ok(result["agentInfo"]["version"]
        .as_str()
        .filter(|version| Version::parse(version).is_some())
        .map(str::to_owned))
}

async fn fallback_version(profile: &ResolvedProfile) -> Option<String> {
    let (exit, bytes) = probe(profile, &["--version".into()], &environment(profile))
        .await
        .ok()?;
    let version = std::str::from_utf8(&bytes).ok()?.trim();
    Version::parse(version)?;
    exit.success().then(|| version.to_owned())
}

async fn verify_session(
    pipe: &mut CliPipe,
    workspace: &Path,
    model: &str,
) -> Result<(), Diagnostic> {
    let cwd = workspace.to_str().ok_or(Diagnostic::TransportFailed)?;
    let session = request(pipe, 2, "session/new", json!({"cwd":cwd,"mcpServers":[]})).await?;
    if session["sessionId"].as_str().is_none_or(str::is_empty)
        || session["modes"]["currentModeId"] != "default"
    {
        return Err(Diagnostic::TransportFailed);
    }
    let effective = session["models"]["currentModelId"]
        .as_str()
        .ok_or(Diagnostic::TransportFailed)?;
    // Qwen 0.26.4 appends the provider type to the bare Responses model ID.
    if effective != model && effective.strip_suffix("(openai-responses)") != Some(model) {
        return Err(Diagnostic::ModelUnavailable);
    }
    Ok(())
}

impl Adapter for Qwen {
    fn transport(&self) -> Transport {
        Transport::QwenAcp
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, AdapterCheck> {
        Box::pin(async move {
            let init = async {
                let mut pipe = CliPipe::spawn(
                    profile,
                    &arguments(profile, &profile.profile.model),
                    &environment(profile),
                )
                .map_err(|_| Diagnostic::TransportFailed)?;
                let initialized = initialize(&mut pipe).await;
                if !pipe
                    .shutdown(profile.profile.limits.cleanup.default * 3 / 4)
                    .await
                {
                    return Err(Diagnostic::CleanupFailed);
                }
                initialized
            }
            .await;
            let transport = if init.is_ok() {
                StageStatus::Passed
            } else {
                StageStatus::Failed
            };
            let provider_version = match init {
                Ok(None) => fallback_version(profile).await,
                Ok(Some(version)) => Some(version),
                Err(_) => None,
            };
            let tools = tool_stage(
                profile.policy().expect("CLI policy"),
                provider_version.as_deref().and_then(Version::parse),
                PROVEN_TOOLS,
            );
            AdapterCheck {
                report: CheckReport {
                    transport,
                    provider_version,
                    tools,
                    ..CheckReport::default()
                },
                evidence: Vec::new(),
            }
        })
    }

    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let profile = &work.profile;
            let ProfileConfig::Qwen(cli) = &profile.profile.config else {
                return Err(Diagnostic::TransportFailed);
            };
            let policy = &cli.policy;
            // Unknown names can be rejected without consulting the installed CLI.
            // The version check still uses the process that opened the session.
            if tool_stage(policy, None, PROVEN_TOOLS) == StageStatus::Failed {
                return Err(Diagnostic::ToolUnavailable);
            }
            let budget = profile
                .profile
                .limits
                .cleanup
                .choose(work.request.limits.cleanup)
                .map_err(|_| Diagnostic::TransportFailed)?
                * 3
                / 4;
            let mut pipe = CliPipe::spawn(
                profile,
                &arguments(profile, &work.model),
                &environment(profile),
            )
            .map_err(|_| Diagnostic::TransportFailed)?;
            let preflight = async {
                let version = match initialize(&mut pipe).await? {
                    Some(version) => Some(version),
                    None => fallback_version(profile).await,
                };
                check_tools(
                    policy,
                    version.as_deref().and_then(Version::parse),
                    PROVEN_TOOLS,
                )?;
                verify_session(&mut pipe, &cli.workspace, &work.model).await?;
                // The workspace status method observes a different registry. A
                // successful session/new alone cannot qualify its tool policy.
                Err(Diagnostic::ToolUnavailable)
            }
            .await;
            if !pipe.shutdown(budget).await {
                return Err(Diagnostic::CleanupFailed);
            }
            preflight
        })
    }

    fn session(&self, _: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

#[cfg(test)]
mod tests;
