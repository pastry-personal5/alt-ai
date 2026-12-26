use crate::{CliPolicy, ConnectorConfig, Error, Profile};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct Scope {
    id: String,
    revision: u64,
    config: ConnectorConfig,
    default_home: Option<PathBuf>,
}

#[derive(Clone)]
pub(crate) struct ResolvedProfile {
    pub(crate) scope: Scope,
    pub(crate) profile: Profile,
    pub(crate) allow_unqualified_one_shot: bool,
}

impl ResolvedProfile {
    pub(crate) fn resolve(profile: &Profile) -> Result<Self, Error> {
        let mut profile = profile.clone();
        let limits = &profile.limits;
        if profile.id.trim().is_empty()
            || !crate::api::valid_model_id(&profile.model)
            || limits.active == 0
            || limits.active.saturating_add(limits.queued) > tokio::sync::Semaphore::MAX_PERMITS
            || [
                limits.queue_wait,
                limits.startup,
                limits.no_progress,
                limits.wall_time.ceiling,
                limits.stop_wait.ceiling,
                limits.cleanup.ceiling,
            ]
            .into_iter()
            .any(|duration| duration.is_zero() || duration > Duration::from_secs(86_400))
            || [limits.wall_time, limits.stop_wait, limits.cleanup]
                .into_iter()
                .any(|budget| budget.choose(None).is_err())
        {
            return Err(Error::InvalidProfile);
        }
        let default_home = crate::connector::resolve_config(&mut profile.config)?;
        Ok(Self {
            scope: Scope {
                id: profile.id.clone(),
                revision: profile.revision,
                config: profile.config.clone(),
                default_home,
            },
            profile,
            allow_unqualified_one_shot: false,
        })
    }

    /// Replaces the default model with the caller's choice, if any.
    pub(crate) fn select_model(&mut self, model: Option<&str>) -> Result<(), Error> {
        if let Some(model) = model {
            if !crate::api::valid_model_id(model)
                || matches!(self.profile.config, ConnectorConfig::OllamaLocal { .. })
            {
                return Err(Error::InvalidRequest);
            }
            model.clone_into(&mut self.profile.model);
        }
        Ok(())
    }

    pub(crate) fn policy(&self) -> Option<&CliPolicy> {
        crate::connector::policy(&self.profile.config)
    }

    pub(crate) fn endpoint_scope(&self) -> Option<String> {
        crate::connector::endpoint_scope(&self.profile.config)
    }
}

pub(crate) fn directory(path: &Path) -> Result<PathBuf, Error> {
    if !path.is_absolute() {
        return Err(Error::InvalidProfile);
    }
    let resolved = path.canonicalize().map_err(|_| Error::InvalidProfile)?;
    if !resolved.is_dir() || resolved.read_dir().is_err() {
        return Err(Error::InvalidProfile);
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FixtureDirs;
    use crate::{CliConfig, CodexConfig, CredentialRef, Limits, OllamaConfig, Provider};
    use crate::{
        Diagnostic, StageStatus,
        connector::cli::{Version, check_tools, tool_stage},
    };
    use std::ffi::OsStr;
    use std::os::unix::fs::symlink;
    use std::{collections::BTreeMap, ffi::OsString};

    /// Resolves a profile with `first` as its login home and `second` as its workspace.
    fn resolve_cli_profile(
        dirs: &FixtureDirs,
        provider: Provider,
        change: impl FnOnce(&mut CliConfig),
    ) -> Result<ResolvedProfile, Error> {
        let mut cli = CliConfig {
            executable: "/bin/sh".into(),
            search_path: vec!["/bin".into()],
            workspace: dirs.second.clone(),
            login_home: dirs.first.clone(),
            environment: BTreeMap::new(),
            credential: None,
            policy: CliPolicy::default(),
        };
        change(&mut cli);
        ResolvedProfile::resolve(&Profile {
            id: "profile".into(),
            revision: 1,
            model: "model".into(),
            config: match provider {
                Provider::Claude => ConnectorConfig::Claude(cli.into()),
                Provider::Qwen => ConnectorConfig::Qwen(cli),
                _ => ConnectorConfig::Codex(CodexConfig {
                    cli,
                    home: None,
                    filesystem: None,
                }),
            },
            limits: Limits::default(),
        })
    }

    fn with_env(name: &str, value: impl AsRef<OsStr>) -> impl FnOnce(&mut CliConfig) {
        let entry = (OsString::from(name), value.as_ref().to_owned());
        move |cli| cli.environment.extend([entry])
    }

    fn environment(profile: &ResolvedProfile) -> &BTreeMap<OsString, OsString> {
        match &profile.profile.config {
            ConnectorConfig::Claude(crate::ClaudeConfig { cli, .. })
            | ConnectorConfig::Qwen(cli) => &cli.environment,
            _ => unreachable!(),
        }
    }

    fn tools(names: &[&str]) -> CliPolicy {
        CliPolicy {
            allowed_tools: names.iter().map(|name| name.to_string()).collect(),
            ..CliPolicy::default()
        }
    }

    #[test]
    fn rejects_unrepresentable_cli_environment_and_search_paths() {
        let dirs = FixtureDirs::new();
        for provider in [Provider::Claude, Provider::Qwen, Provider::Codex] {
            assert!(matches!(
                resolve_cli_profile(&dirs, provider, with_env("LANG", "en\0US")),
                Err(Error::InvalidProfile)
            ));
            for path in ["/bin:/usr/bin", "/usr/\0bin"] {
                assert!(matches!(
                    resolve_cli_profile(&dirs, provider, |cli| cli.search_path.push(path.into())),
                    Err(Error::InvalidProfile)
                ));
            }
        }
    }

    #[test]
    fn rejects_cli_secrets_and_reserved_environment() {
        let dirs = FixtureDirs::new();
        let credential = |cli: &mut CliConfig| {
            cli.credential = Some(CredentialRef("token".into()));
        };
        let reserved = [
            // Credentials
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_CUSTOM_HEADERS",
            "AWS_SESSION_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "DASHSCOPE_API_KEY",
            "MCP_CLIENT_SECRET",
            "OPENAI_API_KEY",
            "QWENCLOUD_API_KEY",
            "QWENCLOUD_TOKEN_PLAN_API_KEY",
            // Sandbox and policy
            "BUILD_SANDBOX",
            "CLAUDE_CODE_PLUGIN_DIRS",
            "CLAUDE_CODE_SAFE_MODE",
            "CLAUDE_CODE_SHELL",
            "ENABLE_TOOL_SEARCH",
            "IS_SANDBOX",
            "QWEN_CODE_TRUSTED_FOLDERS_PATH",
            "QWEN_MANAGED_MCP_CONFIG",
            "QWEN_SANDBOX",
            "QWEN_SYSTEM_MD",
            "SANDBOX",
            "SANDBOX_FLAGS",
            "SEATBELT_PROFILE",
            // TLS verification
            "NODE_TLS_REJECT_UNAUTHORIZED",
            // Code loading
            "BASH_ENV",
            "DYLD_INSERT_LIBRARIES",
            "ENV",
            "NODE_OPTIONS",
            "SHELL",
            "ZDOTDIR",
            // Set by the connector
            "DISABLE_AUTOUPDATER",
            "HOME",
            "PATH",
            "QWEN_TELEMETRY_ENABLED",
        ];
        for provider in [Provider::Claude, Provider::Qwen] {
            assert!(matches!(
                resolve_cli_profile(&dirs, provider, credential),
                Err(Error::InvalidProfile)
            ));
            for name in reserved {
                assert!(
                    matches!(
                        resolve_cli_profile(&dirs, provider, with_env(name, "value")),
                        Err(Error::InvalidProfile)
                    ),
                    "{provider:?} {name}"
                );
            }
            for name in ["LANG", "USER"] {
                assert!(
                    resolve_cli_profile(&dirs, provider, with_env(name, "value")).is_ok(),
                    "{provider:?} {name}"
                );
            }
        }
        // Each config directory variable belongs to one provider.
        for (provider, name) in [
            (Provider::Claude, "QWEN_HOME"),
            (Provider::Qwen, "CLAUDE_CONFIG_DIR"),
        ] {
            assert!(resolve_cli_profile(&dirs, provider, with_env(name, &dirs.second)).is_err());
        }
        // The child reads `NAME=x` plus `=` and the value as variable `NAME`, so
        // these names would get around the exact-name and suffix checks.
        for provider in [Provider::Claude, Provider::Qwen, Provider::Codex] {
            for name in [
                "NODE_OPTIONS=--require=/x",
                "OPENAI_API_KEY=sk",
                "CODEX_HOME=/x",
                "",
                "A\0B",
            ] {
                assert!(
                    matches!(
                        resolve_cli_profile(&dirs, provider, with_env(name, "value")),
                        Err(Error::InvalidProfile)
                    ),
                    "{provider:?} {name:?}"
                );
            }
        }
        assert!(resolve_cli_profile(&dirs, Provider::Codex, credential).is_err());
        for name in reserved.into_iter().chain(["LANG", "USER"]) {
            let blocked = matches!(
                name,
                "OPENAI_API_KEY"
                    | "BASH_ENV"
                    | "DYLD_INSERT_LIBRARIES"
                    | "ENV"
                    | "NODE_OPTIONS"
                    | "NODE_TLS_REJECT_UNAUTHORIZED"
                    | "ZDOTDIR"
            );
            assert_eq!(
                resolve_cli_profile(&dirs, Provider::Codex, with_env(name, "value")).is_err(),
                blocked,
                "{name}"
            );
        }
    }

    #[test]
    fn rejects_executables_others_can_write() {
        use crate::CodexFilesystem;
        use std::os::unix::fs::PermissionsExt;

        let dirs = FixtureDirs::new();
        let (early, late) = (dirs.root.join("early"), dirs.root.join("late"));
        for dir in [&early, &late] {
            std::fs::create_dir(dir).unwrap();
        }
        let tool = |dir: &Path, mode| {
            let path = dir.join("tool");
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let resolves = |executable: PathBuf, search_path: Vec<PathBuf>| {
            resolve_cli_profile(&dirs, Provider::Claude, |cli| {
                cli.executable = executable;
                cli.search_path = search_path;
            })
            .is_ok()
        };
        for (mode, ok) in [
            (0o700, true),
            (0o755, true),
            (0o775, false),
            (0o757, false),
            (0o777, false),
        ] {
            assert_eq!(resolves(tool(&early, mode), vec![]), ok, "{mode:o}");
        }
        // A symlink is judged by its writable target.
        let link = dirs.root.join("link");
        symlink(early.join("tool"), &link).unwrap();
        assert!(!resolves(link, vec![]));

        // A bare name stops at the first executable match instead of skipping
        // an unsafe one, but skips a non-executable file as a PATH lookup does.
        tool(&late, 0o755);
        let search = vec![early.clone(), late.clone()];
        assert!(!resolves("tool".into(), search.clone()));
        tool(&early, 0o755);
        assert!(resolves("tool".into(), search.clone()));
        tool(&early, 0o664);
        assert!(resolves("tool".into(), search));

        let codex = |mode| {
            let command = tool(&late, mode);
            let mut profile = resolve_cli_profile(&dirs, Provider::Codex, |_| {})
                .unwrap()
                .profile;
            let ConnectorConfig::Codex(config) = &mut profile.config else {
                unreachable!()
            };
            config.filesystem = Some(CodexFilesystem {
                command,
                extra_folders: Vec::new(),
            });
            ResolvedProfile::resolve(&profile).is_ok()
        };
        assert!(codex(0o755));
        assert!(!codex(0o775));
    }

    #[test]
    fn qwen_requires_an_empty_tool_allowlist() {
        let dirs = FixtureDirs::new();
        let resolve = |names: &[&str]| {
            resolve_cli_profile(&dirs, Provider::Qwen, |cli| cli.policy = tools(names))
        };
        assert!(resolve(&[]).is_ok());
        for name in ["read_file", "run_shell_command", "unknown_tool"] {
            assert!(matches!(resolve(&[name]), Err(Error::InvalidProfile)));
        }
    }

    #[test]
    fn normalizes_cli_config_directories() {
        let dirs = FixtureDirs::new();
        let claude = dirs.first.join(".claude");
        let qwen = dirs.first.join(".qwen");
        let other = dirs.root.join("other");
        for dir in [&claude, &qwen, &other] {
            std::fs::create_dir(dir).unwrap();
        }
        let claude_link = dirs.root.join("claude-link");
        let other_link = dirs.root.join("other-link");
        symlink(&claude, &claude_link).unwrap();
        symlink(&other, &other_link).unwrap();
        let resolved = other.canonicalize().unwrap();

        for (dir, expected) in [
            (&claude, None),
            (&claude_link, None),
            (&other, Some(&resolved)),
            (&other_link, Some(&resolved)),
        ] {
            let change = with_env("CLAUDE_CONFIG_DIR", dir);
            let profile = resolve_cli_profile(&dirs, Provider::Claude, change).unwrap();
            assert_eq!(
                environment(&profile).get(OsStr::new("CLAUDE_CONFIG_DIR")),
                expected.map(|path| path.clone().into_os_string()).as_ref()
            );
        }
        let change = with_env("QWEN_HOME", &other_link);
        let profile = resolve_cli_profile(&dirs, Provider::Qwen, change).unwrap();
        assert_eq!(
            environment(&profile).get(OsStr::new("QWEN_HOME")),
            Some(&resolved.into_os_string())
        );
        for (provider, name) in [
            (Provider::Claude, "CLAUDE_CONFIG_DIR"),
            (Provider::Qwen, "QWEN_HOME"),
        ] {
            for invalid in [PathBuf::from("relative"), dirs.root.join("missing")] {
                assert!(matches!(
                    resolve_cli_profile(&dirs, provider, with_env(name, invalid)),
                    Err(Error::InvalidProfile)
                ));
            }
        }
    }

    #[test]
    fn rejects_tool_workspaces_that_overlap_logins() {
        let dirs = FixtureDirs::new();
        let custom = dirs.root.join("custom");
        std::fs::create_dir_all(custom.join("inside")).unwrap();
        std::fs::write(dirs.first.join(".claude.json"), "{}").unwrap();
        let check = |workspace: &Path, config: Option<&Path>, overlaps| {
            for names in [&[][..], &["tool"][..]] {
                let result = resolve_cli_profile(&dirs, Provider::Claude, |cli| {
                    cli.workspace = workspace.to_owned();
                    cli.policy = tools(names);
                    if let Some(path) = config {
                        with_env("CLAUDE_CONFIG_DIR", path)(cli);
                    }
                });
                let rejected = matches!(result, Err(Error::InvalidProfile));
                assert_eq!(
                    rejected,
                    overlaps && !names.is_empty(),
                    "{} {names:?}",
                    workspace.display()
                );
            }
        };
        // The default directory doesn't exist yet.
        check(&dirs.first, None, true);
        check(&dirs.second, None, false);

        let default = dirs.first.join(".claude");
        let inside = default.join("inside");
        std::fs::create_dir_all(&inside).unwrap();
        let link = dirs.root.join("link-claude");
        symlink(&inside, &link).unwrap();
        for workspace in [&dirs.root, &dirs.first, &default, &inside, &link] {
            check(workspace, None, true);
        }

        let config = Some(custom.as_path());
        for workspace in [&dirs.root, &custom, &custom.join("inside")] {
            check(workspace, config, true);
        }
        check(&dirs.second, config, false);
        // Only `.claude.json` overlaps here, because the config directory is elsewhere.
        check(&dirs.first, config, true);

        // Codex has no login-overlap rule.
        let codex = resolve_cli_profile(&dirs, Provider::Codex, |cli| {
            cli.workspace = dirs.first.clone();
            cli.policy = tools(&["tool"]);
        });
        assert!(codex.is_ok());
    }

    #[test]
    fn checks_exact_tools_and_versions() {
        let proven = [("Read", Version(2, 1, 333))];
        for (name, version, ok) in [
            ("Read", "2.1.333", true),
            ("Read", "2.4.0", true),
            ("Read", "2.1.332", false),
            ("Read", "3.0.0", false),
            ("Read(*)", "2.1.333", false),
            ("read", "2.1.333", false),
        ] {
            let version = Version::parse(version);
            assert!(version.is_some());
            let checked = check_tools(&tools(&[name]), version, &proven);
            let expected = if ok {
                (Ok(()), StageStatus::Passed)
            } else {
                (Err(Diagnostic::ToolUnavailable), StageStatus::Failed)
            };
            let stage = tool_stage(&tools(&[name]), version, &proven);
            assert_eq!((checked, stage), expected, "{name} {version:?}");
        }
        for bad in [
            "2.1",
            "v2.1.333",
            "2.1.333-beta",
            "2.1.333.1",
            "2..333",
            "+2.1.333",
            "",
            "18446744073709551616.0.0",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }

        let qwen = [("read_file", Version(0, 26, 4))];
        for (version, ok) in [("0.26.3", false), ("0.26.4", true), ("0.27.0", true)] {
            let checked = check_tools(&tools(&["read_file"]), Version::parse(version), &qwen);
            assert_eq!(checked.is_ok(), ok, "{version}");
        }

        // Every name must qualify.
        let mixed = tools(&["Read", "Write"]);
        let current = Some(Version(2, 1, 333));
        assert_eq!(
            check_tools(&mixed, current, &proven),
            Err(Diagnostic::ToolUnavailable)
        );
        for (policy, version, stage) in [
            (tools(&[]), None, StageStatus::Inapplicable),
            (tools(&[]), current, StageStatus::Inapplicable),
            (tools(&["Read"]), None, StageStatus::Unknown),
            (tools(&["Write"]), None, StageStatus::Failed),
            (mixed, current, StageStatus::Failed),
        ] {
            assert_eq!(tool_stage(&policy, version, &proven), stage);
        }
        assert_eq!(check_tools(&tools(&[]), None, &proven), Ok(()));
        assert_eq!(
            check_tools(&tools(&["Read"]), None, &proven),
            Err(Diagnostic::ToolUnavailable)
        );
    }

    fn resolve(endpoint: &str, credentialed: bool) -> Result<ResolvedProfile, Error> {
        ResolvedProfile::resolve(&Profile {
            id: "profile".into(),
            revision: 1,
            model: "model".into(),
            config: ConnectorConfig::Ollama(OllamaConfig {
                endpoint: endpoint.into(),
                credential: credentialed.then(|| CredentialRef("token".into())),
            }),
            limits: Limits::default(),
        })
    }

    #[test]
    fn distinguishes_implicit_codex_home_from_explicit_default() {
        let dirs = FixtureDirs::new();
        let default_home = dirs.first.join(".codex");
        std::fs::create_dir(&default_home).unwrap();
        let implicit = resolve_cli_profile(&dirs, Provider::Codex, |_| {}).unwrap();
        let mut profile = implicit.profile.clone();
        let ConnectorConfig::Codex(config) = &mut profile.config else {
            unreachable!()
        };
        config.home = Some(default_home);
        let explicit = ResolvedProfile::resolve(&profile).unwrap();
        let scopes = std::collections::HashSet::from([implicit.scope]);
        assert!(!scopes.contains(&explicit.scope));
        assert!(scopes.contains(&ResolvedProfile::resolve(&implicit.profile).unwrap().scope));
    }

    #[test]
    fn normalizes_ollama_scope_and_origin() {
        let first = resolve("HTTP://127.1:80/proxy///", true).unwrap();
        let second = resolve("http://127.0.0.1/proxy", true).unwrap();
        let third = resolve("http://127.0.0.1/alternate", true).unwrap();
        assert!(first.scope == second.scope);
        assert!(first.scope != third.scope);
        assert_eq!(first.endpoint_scope().as_deref(), Some("http://127.0.0.1"));
        assert_eq!(first.endpoint_scope(), third.endpoint_scope());
    }

    #[test]
    fn rejects_invalid_ollama_endpoints_and_unsafe_credential_hosts() {
        for url in [
            "https://127.0.0.1",
            "http:host",
            "http:///host",
            "http://@host",
            "http://user:secret@host",
            "http://host?",
            "http://host#",
            "http://host:bad",
            "http://host:65536",
            "http://host /",
            "http://host/\\else",
            "http://host/\t",
        ] {
            assert!(
                matches!(resolve(url, false), Err(Error::InvalidProfile)),
                "{url}"
            );
        }
        for host in ["localhost", "local.test", "192.0.2.1", "[::ffff:127.0.0.1]"] {
            let url = format!("http://{host}");
            assert!(
                matches!(resolve(&url, true), Err(Error::InvalidProfile)),
                "{url}"
            );
            assert!(resolve(&url, false).is_ok(), "{url}");
        }
        for host in ["127.0.0.1", "127.1", "[::1]", "0x7f000001", "127.0.0.1."] {
            assert!(resolve(&format!("http://{host}"), true).is_ok(), "{host}");
        }
    }
}
