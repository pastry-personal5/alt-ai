use crate::{Diagnostic, Error, Provider, StageStatus, Transport};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

/// Non-secret reference understood by the caller's credential configuration.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CredentialRef(pub String);

/// CLI launch settings captured by the caller.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CliConfig {
    /// Executable path, or a binary name resolved within the captured search path.
    pub executable: PathBuf,
    /// Captured executable search directories, in order.
    pub search_path: Vec<PathBuf>,
    /// Working directory for child processes.
    pub workspace: PathBuf,
    /// Captured absolute login home.
    pub login_home: PathBuf,
    /// Exact environment additions allowed by the caller.
    ///
    /// On macOS, set `USER` to the account name for `login_home` when using
    /// Claude Code's existing login. The child environment is cleared before
    /// these additions are applied. For Qwen Code, `QWEN_HOME` names the
    /// configuration directory itself and defaults to `login_home/.qwen`.
    pub environment: BTreeMap<OsString, OsString>,
    /// Optional stable credential source reference.
    pub credential: Option<CredentialRef>,
    /// Policy for approval requests and native handle persistence.
    pub policy: CliPolicy,
}

/// Effective permissions requested by a CLI profile.
#[derive(Clone, Default, Eq, Hash, PartialEq)]
pub struct CliPolicy {
    /// Explicitly permitted tool names.
    pub allowed_tools: BTreeSet<String>,
    /// Whether a native handle may outlive its local session.
    pub allow_persistence: bool,
    /// Lets Qwen Code run commands with the user's full account access.
    ///
    /// They can use the network and read any file the account can read,
    /// including logins. Other tool limits can't contain them. Only valid for
    /// Qwen profiles.
    pub allow_unconfined_commands: bool,
}

/// Settings for launching Codex App Server for one-shot text.
///
/// A connector can reuse a process for the same resolved profile and model.
/// Each turn gets a new ephemeral thread. Increment the profile revision
/// after changes to configuration, login, or executable contents at the same
/// path. Allow `web_search` to request cached search.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CodexProfileConfig {
    /// Common CLI launch configuration. Codex uses its own login. Leave
    /// `credential` unset and supply no keys through the child environment.
    pub cli: CliConfig,
    /// Absolute existing directory for Codex configuration and state.
    pub home: Option<PathBuf>,
    /// Opts in to read-only filesystem MCP. The policy must allow both
    /// `read_text_file` and `read_media_file`. Filesystem access is off by default.
    pub filesystem: Option<CodexFilesystem>,
}

/// Filesystem access for an ephemeral Codex thread.
///
/// The server runs outside Codex's command sandbox. It can read files in the
/// workspace and listed folders, including private files and login data, and
/// send their contents to the model service. Resource reads do not emit tool
/// events. When `web_search` is also allowed, file contents could enter search
/// queries even in cached mode.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CodexFilesystem {
    /// Absolute path to a pinned, trusted executable supporting
    /// `@modelcontextprotocol/server-filesystem` 2.4.1 launch options.
    /// Increment the profile revision when replacing it at the same path.
    pub command: PathBuf,
    /// Additional absolute, readable directories. Symlinks are resolved.
    pub extra_folders: Vec<PathBuf>,
}

/// Settings for the native Ollama chat route.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct OllamaProfileConfig {
    /// Plain HTTP endpoint base URL. Credentials require a literal loopback IP.
    pub endpoint: String,
    /// Optional stable credential source reference.
    pub credential: Option<CredentialRef>,
}

/// Provider-specific profile settings.
#[derive(Clone, Eq, Hash, PartialEq)]
pub enum ProfileConfig {
    /// Qwen Code ACP profile.
    Qwen(CliConfig),
    /// Claude Code print-mode profile.
    Claude(CliConfig),
    /// Codex App Server profile.
    Codex(CodexProfileConfig),
    /// Ollama native chat profile.
    Ollama(OllamaProfileConfig),
}

impl ProfileConfig {
    /// Returns the configured provider.
    pub fn provider(&self) -> Provider {
        match self {
            Self::Qwen(_) => Provider::Qwen,
            Self::Claude(_) => Provider::Claude,
            Self::Codex(_) => Provider::Codex,
            Self::Ollama(_) => Provider::Ollama,
        }
    }

    /// Returns the configured route.
    pub fn transport(&self) -> Transport {
        match self {
            Self::Qwen(_) => Transport::QwenAcp,
            Self::Claude(_) => Transport::ClaudePrint,
            Self::Codex(_) => Transport::CodexAppServer,
            Self::Ollama(_) => Transport::OllamaChat,
        }
    }
}

/// Default and maximum duration for a turn-overridable budget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimeBudget {
    /// Budget used when the request has no override.
    pub default: Duration,
    /// Largest allowed override.
    pub ceiling: Duration,
}

impl TimeBudget {
    pub(crate) fn choose(self, value: Option<Duration>) -> Result<Duration, Error> {
        let value = value.unwrap_or(self.default);
        if value.is_zero() || value > self.ceiling {
            return Err(Error::InvalidRequest);
        }
        Ok(value)
    }
}

/// Limits enforced at the boundaries of a connector operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Maximum request content bytes, including the full encoded payload for optional modes.
    pub request_bytes: usize,
    /// Maximum bytes in one wire record.
    pub record_bytes: usize,
    /// Maximum cumulative wire bytes.
    pub wire_bytes: usize,
    /// Maximum bytes in accumulated result text or the serialized structured value.
    pub result_bytes: usize,
    /// Maximum retained stderr bytes per child.
    pub stderr_bytes: usize,
    /// Maximum buffered provisional event count.
    pub event_count: usize,
    /// Maximum buffered provisional payload bytes.
    pub event_bytes: usize,
    /// Maximum operations awaiting admission per profile.
    pub queued: usize,
    /// Maximum active operations per profile.
    pub active: usize,
    /// Maximum wait for admission.
    pub queue_wait: Duration,
    /// Maximum time for route startup or connection.
    pub startup: Duration,
    /// Maximum time between meaningful progress observations.
    pub no_progress: Duration,
    /// Maximum time for active work.
    pub wall_time: TimeBudget,
    /// Time allowed to reconcile a stop.
    pub stop_wait: TimeBudget,
    /// Time allowed to clean up afterward.
    pub cleanup: TimeBudget,
}

impl Default for Limits {
    fn default() -> Self {
        let budget = |default, ceiling| TimeBudget {
            default: Duration::from_secs(default),
            ceiling: Duration::from_secs(ceiling),
        };
        Self {
            request_bytes: 4 * 1024 * 1024,
            record_bytes: 1024 * 1024,
            wire_bytes: 32 * 1024 * 1024,
            result_bytes: 4 * 1024 * 1024,
            stderr_bytes: 8192,
            event_count: 128,
            event_bytes: 256 * 1024,
            queued: 32,
            active: 4,
            queue_wait: Duration::from_secs(30),
            startup: Duration::from_secs(15),
            no_progress: Duration::from_secs(90),
            wall_time: budget(300, 1800),
            stop_wait: budget(5, 30),
            cleanup: budget(5, 30),
        }
    }
}

/// Caller-owned connector configuration.
#[derive(Clone)]
pub struct Profile {
    /// Stable caller-assigned identity.
    pub id: String,
    /// Revision to change when settings or provider state change in place.
    pub revision: u64,
    /// Requested default model.
    pub model: String,
    /// Typed route configuration.
    pub config: ProfileConfig,
    /// Resource limits for this profile.
    pub limits: Limits,
}

/// Opaque, in-memory reference bound to its connector, profile, and model.
#[derive(Clone, Eq, PartialEq)]
pub struct SessionHandle {
    pub(crate) owner: u64,
    pub(crate) scope: Scope,
    pub(crate) model: String,
    pub(crate) identity: SessionIdentity,
}

#[derive(Clone)]
pub(crate) enum SessionIdentity {
    Loaded(String),
    Deferred {
        key: u64,
        provider_id: Arc<OnceLock<String>>,
    },
}

impl SessionIdentity {
    pub(crate) fn provider_id(&self) -> Option<&str> {
        match self {
            Self::Loaded(id) => Some(id),
            Self::Deferred { provider_id, .. } => provider_id.get().map(String::as_str),
        }
    }

    pub(crate) fn gate_key(&self) -> String {
        match self {
            Self::Loaded(id) => format!("loaded:{id}"),
            Self::Deferred { key, .. } => format!("local:{key}"),
        }
    }
}

impl PartialEq for SessionIdentity {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loaded(first), Self::Loaded(second)) => first == second,
            (Self::Deferred { key: first, .. }, Self::Deferred { key: second, .. }) => {
                first == second
            }
            _ => false,
        }
    }
}

impl Eq for SessionIdentity {}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct Scope {
    id: String,
    revision: u64,
    config: ProfileConfig,
    default_codex_home: Option<PathBuf>,
}

#[derive(Clone)]
pub(crate) struct ResolvedProfile {
    pub(crate) scope: Scope,
    pub(crate) profile: Profile,
}

impl ResolvedProfile {
    pub(crate) fn resolve(profile: &Profile) -> Result<Self, Error> {
        let mut profile = profile.clone();
        let limits = &profile.limits;
        if profile.id.trim().is_empty()
            || profile.model.trim().is_empty()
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
        let mut default_codex_home = None;
        match &mut profile.config {
            ProfileConfig::Qwen(cli) => {
                resolve_cli(cli)?;
                restrict_cli(cli, Provider::Qwen)?;
            }
            ProfileConfig::Claude(cli) => {
                resolve_cli(cli)?;
                restrict_cli(cli, Provider::Claude)?;
            }
            ProfileConfig::Codex(codex) => {
                resolve_cli(&mut codex.cli)?;
                restrict_codex(codex)?;
                codex
                    .cli
                    .environment
                    .remove(std::ffi::OsStr::new("CODEX_HOME"));
                if let Some(home) = &mut codex.home {
                    *home = directory(home)?;
                } else {
                    let home = codex.cli.login_home.join(".codex");
                    default_codex_home = Some(match home.canonicalize() {
                        Ok(path) if path.is_dir() => path,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => home,
                        _ => return Err(Error::InvalidProfile),
                    });
                }
            }
            ProfileConfig::Ollama(config) => resolve_endpoint(config)?,
        }
        Ok(Self {
            scope: Scope {
                id: profile.id.clone(),
                revision: profile.revision,
                config: profile.config.clone(),
                default_codex_home,
            },
            profile,
        })
    }

    pub(crate) fn policy(&self) -> Option<&CliPolicy> {
        match &self.profile.config {
            ProfileConfig::Qwen(cli) | ProfileConfig::Claude(cli) => Some(&cli.policy),
            ProfileConfig::Codex(codex) => Some(&codex.cli.policy),
            ProfileConfig::Ollama(_) => None,
        }
    }

    /// Login and configuration paths for Claude or Qwen. Empty for other providers.
    #[cfg_attr(not(test), allow(dead_code))] // Reserved for P1-M5 tool policies.
    pub(crate) fn protected_paths(&self) -> Vec<PathBuf> {
        match &self.profile.config {
            ProfileConfig::Qwen(cli) => login_paths(cli, Provider::Qwen),
            ProfileConfig::Claude(cli) => login_paths(cli, Provider::Claude),
            ProfileConfig::Codex(_) | ProfileConfig::Ollama(_) => Vec::new(),
        }
    }

    pub(crate) fn endpoint_scope(&self) -> Option<String> {
        let ProfileConfig::Ollama(config) = &self.profile.config else {
            return None;
        };
        reqwest::Url::parse(&config.endpoint)
            .ok()
            .map(|url| url.origin().ascii_serialization())
    }
}

/// A strict `major.minor.patch` CLI version.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Version(pub(crate) u64, pub(crate) u64, pub(crate) u64);

impl Version {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut groups = value.split('.').map(|group| {
            // `u64::from_str` also accepts a leading plus sign.
            let digits = group.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| group.parse().ok()).flatten()
        });
        let version = Self(groups.next()??, groups.next()??, groups.next()??);
        groups.next().is_none().then_some(version)
    }
}

/// Exact tool names, each with the first version that passed its proof.
pub(crate) type ProvenTools = [(&'static str, Version)];

/// Fails unless every allowed name is proven for this version.
pub(crate) fn check_tools(
    policy: &CliPolicy,
    version: Option<Version>,
    proven: &ProvenTools,
) -> Result<(), Diagnostic> {
    match tool_stage(policy, version, proven) {
        StageStatus::Passed | StageStatus::Inapplicable => Ok(()),
        StageStatus::Failed | StageStatus::Unknown => Err(Diagnostic::ToolUnavailable),
    }
}

/// Reports whether the table covers the allowed tools, without opening a session.
pub(crate) fn tool_stage(
    policy: &CliPolicy,
    version: Option<Version>,
    proven: &ProvenTools,
) -> StageStatus {
    if policy.allowed_tools.is_empty() {
        return StageStatus::Inapplicable;
    }
    let qualifies = |name: &String| {
        proven.iter().any(|(tool, first)| {
            tool == name && version.is_none_or(|version| version.0 == first.0 && version >= *first)
        })
    };
    if !policy.allowed_tools.iter().all(qualifies) {
        StageStatus::Failed
    } else if version.is_none() {
        StageStatus::Unknown
    } else {
        StageStatus::Passed
    }
}

/// Returns a provider's config directory variable and its default name.
fn config_directory(provider: Provider) -> (&'static str, &'static str) {
    match provider {
        Provider::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        _ => ("QWEN_HOME", ".qwen"),
    }
}

/// Whether a variable could supply a secret, change the CLI's policy, or load code.
///
/// Qwen settings can use any variable name for a key, so this can't catch every key.
fn reserved_variable(name: &str) -> bool {
    const PREFIXES: [&str; 6] = [
        "ANTHROPIC_",
        "CLAUDE",
        "DYLD_",
        "QWEN",
        "SANDBOX",
        "SEATBELT_",
    ];
    const SUFFIXES: [&str; 4] = ["_API_KEY", "_SANDBOX", "_SECRET", "_TOKEN"];
    const NAMES: [&str; 9] = [
        "BASH_ENV",
        "DISABLE_AUTOUPDATER",
        "ENABLE_TOOL_SEARCH",
        "ENV",
        "HOME",
        "NODE_OPTIONS",
        "PATH",
        "SHELL",
        "ZDOTDIR",
    ];
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        || NAMES.contains(&name)
}

/// Applies the rules for Claude and Qwen profiles to resolved CLI settings.
fn restrict_cli(cli: &mut CliConfig, provider: Provider) -> Result<(), Error> {
    let (variable, default) = config_directory(provider);
    let reserved = |name: &OsString| name != variable && reserved_variable(&name.to_string_lossy());
    if cli.credential.is_some() || cli.environment.keys().any(reserved) {
        return Err(Error::InvalidProfile);
    }
    let commands = cli.policy.allowed_tools.contains("run_shell_command");
    let unconfined = cli.policy.allow_unconfined_commands;
    if match provider {
        Provider::Qwen => commands && !unconfined,
        _ => unconfined,
    } {
        return Err(Error::InvalidProfile);
    }
    if let Some(value) = cli.environment.get_mut(OsStr::new(variable)) {
        let path = directory(Path::new(value))?;
        // Claude's default login works only when this variable is unset.
        if provider == Provider::Claude
            && cli.login_home.join(default).canonicalize().ok().as_ref() == Some(&path)
        {
            cli.environment.remove(OsStr::new(variable));
        } else {
            *value = path.into_os_string();
        }
    }
    let overlaps =
        |path: &PathBuf| cli.workspace.starts_with(path) || path.starts_with(&cli.workspace);
    if !cli.policy.allowed_tools.is_empty() && login_paths(cli, provider).iter().any(overlaps) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

/// Returns each login and configuration path, along with its target if it's a symlink.
fn login_paths(cli: &CliConfig, provider: Provider) -> Vec<PathBuf> {
    let (variable, default) = config_directory(provider);
    let mut paths = vec![match cli.environment.get(OsStr::new(variable)) {
        Some(path) => PathBuf::from(path),
        None => cli.login_home.join(default),
    }];
    if provider == Provider::Claude {
        paths.push(cli.login_home.join(".claude.json"));
    }
    let targets: Vec<_> = paths.iter().flat_map(|path| path.canonicalize()).collect();
    paths.extend(targets);
    paths.sort();
    paths.dedup();
    paths
}

fn resolve_endpoint(config: &mut OllamaProfileConfig) -> Result<(), Error> {
    let (scheme, rest) = config
        .endpoint
        .split_once("://")
        .ok_or(Error::InvalidProfile)?;
    let authority = rest.split('/').next().unwrap_or_default();
    if !scheme.eq_ignore_ascii_case("http")
        || authority.is_empty()
        || authority.contains('@')
        || config.endpoint.contains(['?', '#', '\\'])
        || config
            .endpoint
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(Error::InvalidProfile);
    }
    let url = reqwest::Url::parse(&config.endpoint).map_err(|_| Error::InvalidProfile)?;
    if config.credential.is_some() {
        let host = url.host_str().ok_or(Error::InvalidProfile)?;
        let ip = host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .map_err(|_| Error::InvalidProfile)?;
        if !ip.is_loopback() {
            return Err(Error::InvalidProfile);
        }
    }
    config.endpoint = url.as_str().trim_end_matches('/').to_owned();
    Ok(())
}

fn directory(path: &Path) -> Result<PathBuf, Error> {
    if !path.is_absolute() {
        return Err(Error::InvalidProfile);
    }
    let resolved = path.canonicalize().map_err(|_| Error::InvalidProfile)?;
    if !resolved.is_dir() || resolved.read_dir().is_err() {
        return Err(Error::InvalidProfile);
    }
    Ok(resolved)
}

fn restrict_codex(codex: &mut CodexProfileConfig) -> Result<(), Error> {
    let cli = &codex.cli;
    if cli.credential.is_some()
        || cli.policy.allow_unconfined_commands
        || cli.workspace.to_str().is_none()
        || cli.environment.keys().any(|name| {
            let name = name.to_string_lossy();
            matches!(
                name.as_ref(),
                "OPENAI_API_KEY"
                    | "CODEX_API_KEY"
                    | "CODEX_ACCESS_TOKEN"
                    | "NODE_OPTIONS"
                    | "BASH_ENV"
                    | "ENV"
                    | "ZDOTDIR"
            ) || name.starts_with("DYLD_")
        })
    {
        return Err(Error::InvalidProfile);
    }
    if let Some(filesystem) = &mut codex.filesystem {
        filesystem.command = executable(&filesystem.command).ok_or(Error::InvalidProfile)?;
        let mut folders = filesystem
            .extra_folders
            .iter()
            .map(|path| directory(path))
            .collect::<Result<Vec<_>, _>>()?;
        if filesystem.command.to_str().is_none()
            || folders.iter().any(|path| path.to_str().is_none())
        {
            return Err(Error::InvalidProfile);
        }
        folders.retain(|path| *path != cli.workspace);
        folders.sort();
        folders.dedup();
        filesystem.extra_folders = folders;
    }
    Ok(())
}

fn executable(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    if !path.is_absolute() {
        return None;
    }
    let path = path.canonicalize().ok()?;
    let meta = path.metadata().ok()?;
    (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(path)
}

fn resolve_cli(cli: &mut CliConfig) -> Result<(), Error> {
    cli.executable = if cli.executable.is_absolute() {
        executable(&cli.executable)
    } else if cli.executable.file_name() == Some(cli.executable.as_os_str()) {
        cli.search_path
            .iter()
            .filter(|dir| dir.is_absolute())
            .find_map(|dir| executable(&dir.join(&cli.executable)))
    } else {
        None
    }
    .ok_or(Error::InvalidProfile)?;
    cli.workspace = directory(&cli.workspace)?;
    cli.login_home = directory(&cli.login_home)?;
    if cli.search_path.iter().any(|path| !path.is_absolute()) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::tests::FixtureDirs;
    use std::os::unix::fs::symlink;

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
                Provider::Claude => ProfileConfig::Claude(cli),
                Provider::Qwen => ProfileConfig::Qwen(cli),
                _ => ProfileConfig::Codex(CodexProfileConfig {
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
            ProfileConfig::Claude(cli) | ProfileConfig::Qwen(cli) => &cli.environment,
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
            // Code loading
            "BASH_ENV",
            "DYLD_INSERT_LIBRARIES",
            "ENV",
            "NODE_OPTIONS",
            "SHELL",
            "ZDOTDIR",
            // Set by the adapter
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
        assert!(resolve_cli_profile(&dirs, Provider::Codex, credential).is_err());
        for name in reserved.into_iter().chain(["LANG", "USER"]) {
            let blocked = matches!(
                name,
                "OPENAI_API_KEY"
                    | "BASH_ENV"
                    | "DYLD_INSERT_LIBRARIES"
                    | "ENV"
                    | "NODE_OPTIONS"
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
    fn scopes_unconfined_commands_to_qwen() {
        let dirs = FixtureDirs::new();
        let resolve = |provider, names: &[&str], allow| {
            resolve_cli_profile(&dirs, provider, |cli| {
                cli.policy = tools(names);
                cli.policy.allow_unconfined_commands = allow;
            })
        };
        for provider in [Provider::Claude, Provider::Codex] {
            assert!(matches!(
                resolve(provider, &[], true),
                Err(Error::InvalidProfile)
            ));
        }
        let command = ["run_shell_command"];
        assert!(matches!(
            resolve(Provider::Qwen, &command, false),
            Err(Error::InvalidProfile)
        ));
        assert!(resolve(Provider::Qwen, &command, true).is_ok());
        let off = resolve(Provider::Qwen, &[], false).unwrap();
        let on = resolve(Provider::Qwen, &[], true).unwrap();
        assert!(off.scope != on.scope);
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
        let check = |provider, workspace: &Path, config: Option<(&str, &Path)>, overlaps| {
            for names in [&[][..], &["tool"][..]] {
                let result = resolve_cli_profile(&dirs, provider, |cli| {
                    cli.workspace = workspace.to_owned();
                    cli.policy = tools(names);
                    if let Some((name, path)) = config {
                        with_env(name, path)(cli);
                    }
                });
                let rejected = matches!(result, Err(Error::InvalidProfile));
                assert_eq!(
                    rejected,
                    overlaps && !names.is_empty(),
                    "{provider:?} {} {names:?}",
                    workspace.display()
                );
            }
        };
        for (provider, name, variable) in [
            (Provider::Claude, ".claude", "CLAUDE_CONFIG_DIR"),
            (Provider::Qwen, ".qwen", "QWEN_HOME"),
        ] {
            // The default directory doesn't exist yet.
            check(provider, &dirs.first, None, true);
            check(provider, &dirs.second, None, false);

            let default = dirs.first.join(name);
            let inside = default.join("inside");
            std::fs::create_dir_all(&inside).unwrap();
            let link = dirs.root.join(format!("link{name}"));
            symlink(&inside, &link).unwrap();
            for workspace in [&dirs.root, &dirs.first, &default, &inside, &link] {
                check(provider, workspace, None, true);
            }

            let config = Some((variable, custom.as_path()));
            for workspace in [&dirs.root, &custom, &custom.join("inside")] {
                check(provider, workspace, config, true);
            }
            check(provider, &dirs.second, config, false);
        }
        // Only `.claude.json` overlaps here, because the config directory is elsewhere.
        let config = Some(("CLAUDE_CONFIG_DIR", custom.as_path()));
        check(Provider::Claude, &dirs.first, config, true);

        // The default directory can itself be a symlink.
        let target = dirs.root.join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::remove_dir_all(dirs.first.join(".qwen")).unwrap();
        symlink(&target, dirs.first.join(".qwen")).unwrap();
        check(Provider::Qwen, &target, None, true);
        check(Provider::Qwen, &dirs.first, None, true);
        let profile = resolve_cli_profile(&dirs, Provider::Qwen, |_| {}).unwrap();
        assert!(
            profile
                .protected_paths()
                .contains(&target.canonicalize().unwrap())
        );
        let codex = resolve_cli_profile(&dirs, Provider::Codex, |cli| {
            cli.workspace = dirs.first.clone();
            cli.policy = tools(&["tool"]);
        });
        assert!(codex.unwrap().protected_paths().is_empty());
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
            config: ProfileConfig::Ollama(OllamaProfileConfig {
                endpoint: endpoint.into(),
                credential: credentialed.then(|| CredentialRef("token".into())),
            }),
            limits: Limits::default(),
        })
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
