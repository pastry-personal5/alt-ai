use crate::{Error, Provider, Transport};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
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
}

/// Settings for launching Codex App Server.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CodexProfileConfig {
    /// Common CLI launch configuration.
    pub cli: CliConfig,
    /// Absolute existing directory for Codex configuration and state.
    pub home: Option<PathBuf>,
}

/// Settings for the native Ollama chat route.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct OllamaProfileConfig {
    /// HTTP or HTTPS endpoint base URL.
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
    /// Maximum request content bytes.
    pub request_bytes: usize,
    /// Maximum bytes in one wire record.
    pub record_bytes: usize,
    /// Maximum cumulative wire bytes.
    pub wire_bytes: usize,
    /// Maximum result text bytes.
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

/// Opaque, profile-bound reference to a native session.
#[derive(Clone, Eq, PartialEq)]
pub struct SessionHandle {
    pub(crate) scope: Scope,
    pub(crate) model: String,
    pub(crate) native_id: String,
}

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
            ProfileConfig::Qwen(cli) | ProfileConfig::Claude(cli) => resolve_cli(cli)?,
            ProfileConfig::Codex(codex) => {
                resolve_cli(&mut codex.cli)?;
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
            ProfileConfig::Ollama(config) => {
                let authority = config
                    .endpoint
                    .strip_prefix("http://")
                    .or_else(|| config.endpoint.strip_prefix("https://"))
                    .and_then(|endpoint| endpoint.split('/').next())
                    .ok_or(Error::InvalidProfile)?;
                if authority.is_empty()
                    || authority.contains('@')
                    || config.endpoint.contains(['?', '#', '\\'])
                    || config
                        .endpoint
                        .chars()
                        .any(|c| c.is_control() || c.is_whitespace())
                {
                    return Err(Error::InvalidProfile);
                }
            }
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

    pub(crate) fn endpoint_scope(&self) -> Option<String> {
        let ProfileConfig::Ollama(config) = &self.profile.config else {
            return None;
        };
        let (scheme, rest) = config.endpoint.split_once("://")?;
        let authority = rest.split('/').next()?.to_ascii_lowercase();
        let default_port = if scheme == "http" { ":80" } else { ":443" };
        let authority = authority.strip_suffix(default_port).unwrap_or(&authority);
        Some(format!("{scheme}://{authority}"))
    }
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

fn resolve_cli(cli: &mut CliConfig) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;

    let executable = |path: &Path| {
        let path = path.canonicalize().ok()?;
        let meta = path.metadata().ok()?;
        (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(path)
    };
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
