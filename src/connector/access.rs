//! Local description of what each profile configures. Nothing here contacts a provider.

use crate::{Role, api::*, profile::ResolvedProfile};

const fn limit(
    access: Access,
    control: AccessControl,
    enforced_by: Enforcer,
    checked: AccessCheck,
) -> AccessLimit {
    AccessLimit {
        access,
        control,
        enforced_by,
        checked,
    }
}

/// The connector gives the model no tool for this.
const NO_PATH: AccessLimit = limit(
    Access::Off,
    AccessControl::Fixed,
    Enforcer::Connector,
    AccessCheck::NotNeeded,
);
const DELEGATED: AccessLimit = limit(
    Access::ProviderDecides,
    AccessControl::Provider,
    Enforcer::Provider,
    AccessCheck::Never,
);

pub(super) fn access(profile: &ResolvedProfile) -> AccessReport {
    let config = &profile.profile.config;
    let base = AccessReport {
        connector: config.connector(),
        inference: InferenceDestination::ProviderConfigured,
        files: NO_PATH,
        readable_folders: Some(0),
        commands: NO_PATH,
        web_search: NO_PATH,
        hooks: NO_PATH,
        prompt_commands: NO_PATH,
        approvals: ApprovalHandling::Inapplicable,
        history: history(config),
    };
    match config {
        ConnectorConfig::Codex(codex) => {
            let checked = |access, control| {
                limit(
                    access,
                    control,
                    Enforcer::Provider,
                    AccessCheck::BeforeDispatch,
                )
            };
            let search = codex.cli.policy.allowed_tools.contains("web_search");
            AccessReport {
                files: match &codex.filesystem {
                    Some(_) => limit(
                        Access::ReadOnly,
                        AccessControl::Profile,
                        Enforcer::ToolServer,
                        AccessCheck::BeforeDispatch,
                    ),
                    None => checked(Access::Off, AccessControl::Profile),
                },
                readable_folders: Some(codex.filesystem.as_ref().map_or(0, |filesystem| {
                    filesystem
                        .extra_folders
                        .iter()
                        .chain([&codex.cli.workspace])
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                })),
                commands: checked(Access::Off, AccessControl::Fixed),
                web_search: checked(
                    if search {
                        Access::CachedSearch
                    } else {
                        Access::Off
                    },
                    AccessControl::Profile,
                ),
                hooks: checked(Access::Off, AccessControl::Fixed),
                approvals: ApprovalHandling::Denied,
                ..base
            }
        }
        ConnectorConfig::Claude(claude) => {
            // The CLI reports its tool inventory after it receives the prompt.
            let off = limit(
                Access::Off,
                AccessControl::Profile,
                Enforcer::Provider,
                AccessCheck::AfterDispatch,
            );
            let tools = if claude.managed_tools { DELEGATED } else { off };
            AccessReport {
                files: tools,
                readable_folders: (!claude.managed_tools).then_some(0),
                commands: tools,
                web_search: tools,
                hooks: tools,
                prompt_commands: if claude.prompt_commands {
                    DELEGATED
                } else {
                    limit(
                        Access::Off,
                        AccessControl::Profile,
                        Enforcer::Connector,
                        AccessCheck::NotNeeded,
                    )
                },
                approvals: ApprovalHandling::PromptsDisabled,
                ..base
            }
        }
        ConnectorConfig::Qwen(_) => AccessReport {
            files: DELEGATED,
            readable_folders: None,
            commands: DELEGATED,
            web_search: DELEGATED,
            hooks: DELEGATED,
            approvals: ApprovalHandling::DeclinedIfAsked,
            // `@` text reaches Qwen's own input handling.
            prompt_commands: DELEGATED,
            ..base
        },
        ConnectorConfig::QwenHeadless(_) => {
            let off = limit(
                Access::Off,
                AccessControl::Fixed,
                Enforcer::Provider,
                AccessCheck::AfterDispatch,
            );
            AccessReport {
                files: off,
                commands: off,
                web_search: off,
                // Safe mode is requested, but nothing reports hook activity.
                hooks: limit(
                    Access::Off,
                    AccessControl::Fixed,
                    Enforcer::Provider,
                    AccessCheck::Never,
                ),
                // The pinned literal build is checked by version.
                prompt_commands: limit(
                    Access::Off,
                    AccessControl::Fixed,
                    Enforcer::Provider,
                    AccessCheck::BeforeDispatch,
                ),
                ..base
            }
        }
        ConnectorConfig::Ollama(_) => AccessReport {
            inference: InferenceDestination::Endpoint,
            ..base
        },
        ConnectorConfig::Omlx(_) => {
            let off = limit(
                Access::Off,
                AccessControl::Fixed,
                Enforcer::Provider,
                AccessCheck::AfterDispatch,
            );
            AccessReport {
                inference: InferenceDestination::Endpoint,
                files: off,
                commands: off,
                web_search: off,
                ..base
            }
        }
        ConnectorConfig::OllamaLocal { .. } => AccessReport {
            inference: InferenceDestination::LocalEndpoint,
            ..base
        },
        #[cfg(test)]
        ConnectorConfig::Echo => base,
    }
}

fn history(config: &ConnectorConfig) -> HistoryReport {
    let caller_roles = match config {
        ConnectorConfig::Ollama(_)
        | ConnectorConfig::OllamaLocal { .. }
        | ConnectorConfig::Omlx(_) => {
            vec![Role::System, Role::User, Role::Assistant]
        }
        _ => vec![Role::User],
    };
    let retained = match config {
        ConnectorConfig::Codex(codex) if codex.cli.policy.allow_persistence => {
            HistorySupport::Permitted
        }
        ConnectorConfig::Qwen(cli) if cli.policy.allow_persistence => HistorySupport::Permitted,
        ConnectorConfig::Codex(_) | ConnectorConfig::Qwen(_) => HistorySupport::NeedsPersistence,
        _ => HistorySupport::Unavailable,
    };
    HistoryReport {
        caller_roles,
        provider_stored: retained,
        // Every retained turn reloads its thread, so nothing needs a live worker.
        live_process: HistorySupport::Unavailable,
        process_reload: retained,
        application_restart: HistorySupport::Unavailable,
        compaction: match config {
            ConnectorConfig::Codex(_) => retained,
            _ => HistorySupport::Unavailable,
        },
    }
}
