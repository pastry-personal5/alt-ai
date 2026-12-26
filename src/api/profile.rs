use crate::{ConnectorId, Error, Provider};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::PathBuf,
    time::Duration,
};

/// Non-secret reference understood by the caller's credential configuration.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CredentialRef(pub String);

/// CLI launch settings captured by the caller.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CliConfig {
    /// Executable path, or a binary name resolved within the captured search path.
    ///
    /// The resolved file, or a symlink's target, must not be writable by group
    /// or other users. A binary name resolves to the first executable match.
    pub executable: PathBuf,
    /// Absolute executable search directories in order. Each must fit a single
    /// PATH entry, so it cannot contain a colon or NUL.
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
    ///
    /// Names must be nonempty and can't contain `=`. Neither names nor values
    /// can contain NUL. The connector blocks known credential, policy, and
    /// code-loading names. See the user guide's security warnings.
    pub environment: BTreeMap<OsString, OsString>,
    /// Optional stable credential source reference.
    pub credential: Option<CredentialRef>,
    /// Policy for approval requests and native handle persistence.
    pub policy: CliPolicy,
}

/// Effective permissions requested by a CLI profile.
#[derive(Clone, Default, Eq, Hash, PartialEq)]
pub struct CliPolicy {
    /// Tool names managed by the connector. Qwen profiles require an empty set
    /// and Qwen Code applies its own permissions to built-in tools.
    pub allowed_tools: BTreeSet<String>,
    /// Whether a native handle may outlive its local session.
    pub allow_persistence: bool,
}

/// Claude Code print-mode settings.
///
/// The default for both opt-ins is `false`, which keeps the tools-off text launch.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct ClaudeConfig {
    /// Common CLI launch configuration. Keep `policy.allowed_tools` empty;
    /// otherwise the prompt is withheld with `ToolUnavailable`.
    pub cli: CliConfig,
    /// Opts in to tools and hooks chosen by Claude Code's managed policy.
    ///
    /// Claude decides which tools run and which hooks execute. They can read
    /// or edit files, reach the network, and run commands with the launching
    /// account's access. The workspace must not overlap Claude's login paths.
    /// See the user guide's security warnings before enabling this.
    pub managed_tools: bool,
    /// Passes `@` file mentions and leading slash commands to Claude instead of
    /// rejecting the request. Requires `managed_tools`.
    pub prompt_commands: bool,
}

impl From<CliConfig> for ClaudeConfig {
    /// Tools-off settings with both opt-ins disabled.
    fn from(cli: CliConfig) -> Self {
        Self {
            cli,
            managed_tools: false,
            prompt_commands: false,
        }
    }
}

/// Settings for launching Codex App Server for one-shot text.
///
/// A connector can reuse a process for the same resolved profile and model.
/// Each turn gets a new ephemeral thread. Increment the profile revision
/// after changes to configuration, login, or executable contents at the same
/// path. Allow `web_search` to request cached search.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CodexConfig {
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
    /// It must not be writable by group or other users. Increment the profile
    /// revision when replacing it at the same path.
    pub command: PathBuf,
    /// Additional absolute, readable directories. Symlinks are resolved.
    pub extra_folders: Vec<PathBuf>,
}

/// Settings for the native Ollama chat connector.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct OllamaConfig {
    /// Plain HTTP endpoint base URL. Credentials require a literal loopback IP.
    pub endpoint: String,
    /// Optional stable credential source reference.
    pub credential: Option<CredentialRef>,
}

/// Settings for a caller-managed oMLX server.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct OmlxConfig {
    /// Plain HTTP origin with a literal loopback IP.
    pub endpoint: String,
    /// Optional caller-owned inference credential reference.
    pub credential: Option<CredentialRef>,
}

impl Default for OmlxConfig {
    /// Uses the oMLX reference origin on port 8196 without a credential reference.
    fn default() -> Self {
        Self {
            endpoint: "http://127.0.0.1:8196".into(),
            credential: None,
        }
    }
}

/// Connector-specific profile settings.
#[derive(Clone, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum ConnectorConfig {
    /// Qwen Code ACP profile.
    Qwen(CliConfig),
    /// Isolated Qwen Code one-shot profile for text and schema results.
    QwenHeadless(CliConfig),
    /// Claude Code print-mode profile.
    Claude(ClaudeConfig),
    /// Codex App Server profile.
    Codex(CodexConfig),
    /// Ollama native chat profile.
    Ollama(OllamaConfig),
    /// oMLX loopback profile for chat, warm-up, or live transcription.
    Omlx(OmlxConfig),
    /// Bounded non-streaming native chat on an approved local-only Ollama server.
    OllamaLocal {
        /// Plain HTTP origin with a literal loopback IP and no credentials.
        endpoint: String,
    },
    #[cfg(test)]
    Echo,
}

impl ConnectorConfig {
    /// Returns the configured provider.
    pub fn provider(&self) -> Provider {
        match self {
            Self::Qwen(_) | Self::QwenHeadless(_) => Provider::Qwen,
            Self::Claude(_) => Provider::Claude,
            Self::Codex(_) => Provider::Codex,
            Self::Ollama(_) | Self::OllamaLocal { .. } => Provider::Ollama,
            Self::Omlx(_) => Provider::Omlx,
            #[cfg(test)]
            Self::Echo => Provider::Echo,
        }
    }

    /// Returns the configured connector identity.
    pub fn connector(&self) -> ConnectorId {
        match self {
            Self::Qwen(_) => ConnectorId::QwenAcp,
            Self::QwenHeadless(_) => ConnectorId::QwenHeadless,
            Self::Claude(_) => ConnectorId::ClaudePrint,
            Self::Codex(_) => ConnectorId::CodexAppServer,
            Self::Ollama(_) | Self::OllamaLocal { .. } => ConnectorId::OllamaChat,
            Self::Omlx(_) => ConnectorId::OmlxChat,
            #[cfg(test)]
            Self::Echo => ConnectorId::Echo,
        }
    }
}

/// Default and maximum duration for a request-overridable budget.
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
    /// Includes oMLX stop strings, the live start message or the full multipart
    /// file upload. Excludes live audio chunks.
    pub request_bytes: usize,
    /// Maximum bytes in one wire record.
    pub record_bytes: usize,
    /// Maximum cumulative wire bytes. Live transcription counts incoming message
    /// payloads, including pings and pongs, and excludes outgoing audio.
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
    /// Maximum time for connector startup or connection.
    pub startup: Duration,
    /// Maximum time between meaningful progress observations.
    pub no_progress: Duration,
    /// Maximum time for an active operation.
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
    /// Requested default model. The ID must be nonblank and contain no NUL byte.
    pub model: String,
    /// Typed connector configuration.
    pub config: ConnectorConfig,
    /// Resource limits for this profile.
    pub limits: Limits,
}
