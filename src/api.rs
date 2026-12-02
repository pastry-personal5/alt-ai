use crate::CredentialRef;
use std::{fmt, future::Future, pin::Pin, time::Duration};

/// Resolves a caller-owned credential reference to its current secret.
///
/// The connector calls once per credentialed check or admitted operation.
/// The returned future must be safe to drop on cancellation or timeout.
pub trait CredentialResolver: Send + Sync {
    /// Looks up the secret associated with the configured reference.
    fn resolve<'a>(
        &'a self,
        credential: &'a CredentialRef,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, CredentialError>> + Send + 'a>>;
}

/// Opaque secret whose debug representation is redacted.
///
/// Dropping the secret does not wipe its memory.
pub struct Secret(pub(crate) String);

impl Secret {
    /// Wraps the resolved credential value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// Credential resolution failed. The error carries no private details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CredentialError;

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("credential resolution failed")
    }
}

impl std::error::Error for CredentialError {}

/// Provider supported by the connector contract.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Provider {
    /// Qwen Code.
    Qwen,
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// Ollama.
    Ollama,
}

/// Route used to communicate with a provider.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Transport {
    /// Agent Client Protocol over stdio.
    QwenAcp,
    /// Print-mode JSON stream.
    ClaudePrint,
    /// App Server over stdio.
    CodexAppServer,
    /// Native HTTP chat.
    OllamaChat,
}

/// Role of a caller-supplied message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// Application instructions.
    System,
    /// User input.
    User,
    /// Prior assistant output.
    Assistant,
}

/// Ordered content within a message.
#[derive(Clone, PartialEq)]
pub enum Part {
    /// UTF-8 text.
    Text(String),
    /// Encoded image data.
    Image {
        /// Media type declared by the caller.
        media_type: String,
        /// Encoded image bytes.
        bytes: Vec<u8>,
    },
}

/// A caller-owned message.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// Message role.
    pub role: Role,
    /// Ordered content.
    pub parts: Vec<Part>,
}

/// Required shape of the final result.
#[derive(Clone, Default, PartialEq)]
pub enum OutputMode {
    /// Plain text.
    #[default]
    Text,
    /// JSON validated against the supplied schema.
    JsonSchema(serde_json::Value),
}

/// Reasoning budget selected for a Codex turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReasoningEffort {
    /// Low effort.
    Low,
    /// Medium effort.
    Medium,
    /// High effort.
    High,
    /// Extra-high effort.
    ExtraHigh,
}

/// Typed settings selecting the model or generation options for one request.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ProviderOptions {
    /// Use profile defaults.
    #[default]
    Default,
    /// Qwen Code settings.
    Qwen {
        /// Model override.
        model: Option<String>,
    },
    /// Claude Code settings.
    Claude {
        /// Model override.
        model: Option<String>,
    },
    /// Codex settings.
    Codex {
        /// Model override.
        model: Option<String>,
        /// Reasoning effort override.
        reasoning_effort: Option<ReasoningEffort>,
    },
    /// Ollama settings.
    Ollama {
        /// Model override.
        model: Option<String>,
        /// Whether to request thinking.
        think: Option<bool>,
        /// Maximum number of predicted tokens.
        prediction_limit: Option<u32>,
    },
}

impl ProviderOptions {
    pub(crate) fn route(&self) -> Option<(Provider, Option<&str>)> {
        let (provider, model) = match self {
            Self::Default => return None,
            Self::Qwen { model } => (Provider::Qwen, model),
            Self::Claude { model } => (Provider::Claude, model),
            Self::Codex { model, .. } => (Provider::Codex, model),
            Self::Ollama { model, .. } => (Provider::Ollama, model),
        };
        Some((provider, model.as_deref()))
    }
}

/// Overrides bounded by the selected profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnLimits {
    /// Wall-clock budget for active work.
    pub wall_time: Option<Duration>,
    /// Budget for provider stop reconciliation.
    pub stop_wait: Option<Duration>,
    /// Budget for local cleanup after reconciliation.
    pub cleanup: Option<Duration>,
}

/// One-shot conversation or new native-session input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    /// Ordered messages.
    pub messages: Vec<Message>,
    /// Final output contract.
    pub output: OutputMode,
    /// Provider-specific turn settings.
    pub options: ProviderOptions,
    /// Per-turn resource overrides.
    pub limits: TurnLimits,
}

impl Request {
    /// Creates a one-message text request using profile defaults.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            messages: vec![Message {
                role: Role::User,
                parts: vec![Part::Text(text.into())],
            }],
            ..Self::default()
        }
    }
}

/// Optional behavior that requires scoped evidence.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Capability {
    /// Schema-constrained results.
    StructuredOutput,
    /// Image input.
    ImageInput,
    /// Native session continuation.
    NativeSession,
    /// Confirmed native compaction.
    Compaction,
    /// Provider-confirmed interruption.
    Cancellation,
}

/// Strength of evidence for a capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityStatus {
    /// A qualifying live probe passed in scope.
    Verified,
    /// The route or tested configuration does not support the capability.
    Unsupported,
    /// Evidence is absent, expired, or outside the applicable scope.
    Unknown,
}

/// Observation for a stage of profile readiness.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StageStatus {
    /// Stage passed.
    Passed,
    /// Stage failed.
    Failed,
    /// Stage was not established.
    #[default]
    Unknown,
    /// Stage is not applicable to this route.
    Inapplicable,
}

/// Readiness observations for the profile's default model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CheckReport {
    /// Local configuration resolution.
    pub configuration: StageStatus,
    /// Transport compatibility.
    pub transport: StageStatus,
    /// Authentication stage.
    pub authentication: StageStatus,
    /// Model availability.
    pub model: StageStatus,
    /// Inference readiness.
    pub inference: StageStatus,
    /// Whether each allowed tool is proven for the observed CLI version.
    ///
    /// CLI adapters separately check the effective policy when opening work.
    pub tools: StageStatus,
    /// Provider version observed during the route check.
    pub provider_version: Option<String>,
    /// Optional capability statuses evaluated in the selected profile scope.
    ///
    /// A verified capability has an applicable mode. Exact feature combinations
    /// are checked when submitting a request.
    pub capabilities: Vec<(Capability, CapabilityStatus)>,
}

/// Rejection before an operation is returned, or failure opening a session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Profile configuration is invalid or inaccessible.
    InvalidProfile,
    /// The request is invalid or cannot be represented.
    InvalidRequest,
    /// This build has no implementation for the profile's route.
    AdapterUnavailable,
    /// A required capability lacks verification in scope.
    CapabilityUnavailable(Capability),
    /// Admission cannot accept more queued work.
    QueueFull,
    /// Native handle belongs to a different connector, profile scope, or model.
    SessionScopeMismatch,
    /// Session creation or resumption failed.
    SessionUnavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProfile => f.write_str("invalid connector profile"),
            Self::InvalidRequest => f.write_str("invalid connector request"),
            Self::AdapterUnavailable => f.write_str("connector route unavailable"),
            Self::CapabilityUnavailable(capability) => {
                write!(f, "unverified capability: {capability:?}")
            }
            Self::QueueFull => f.write_str("connector queue is full"),
            Self::SessionScopeMismatch => f.write_str("native session scope mismatch"),
            Self::SessionUnavailable => f.write_str("native session unavailable"),
        }
    }
}

impl std::error::Error for Error {}

/// The provisional stream was already claimed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventStreamTaken;

impl fmt::Display for EventStreamTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("provisional event stream was already taken")
    }
}

impl std::error::Error for EventStreamTaken {}

/// Provisional information from one operation.
#[derive(Clone, Eq, PartialEq)]
pub enum Event {
    /// Provisional text delta in provider order.
    Text(String),
    /// Protocol progress without a text delta.
    Progress,
    /// Activity for a tool that the profile allows.
    ///
    /// Events have no call ID, so parallel calls to one tool can't be matched.
    Tool {
        /// Exact name from the profile's allowed tools.
        name: String,
        /// What the CLI or the runtime reported for the call.
        status: ToolStatus,
    },
}

/// Reported state of one tool call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolStatus {
    /// The CLI reported the call. This alone doesn't prove that the tool ran.
    Started,
    /// The CLI reported the end of the call.
    Finished {
        /// Whether the call succeeded, or `None` if the CLI didn't report it.
        succeeded: Option<bool>,
    },
    /// The call was denied, so it never reports `Finished`.
    Denied,
}

/// Caller-visible classification of an operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FinalStatus {
    /// Correlated completion satisfying the output contract.
    Completed,
    /// The request was rejected before execution.
    Rejected,
    /// The provider refused the request.
    Refused,
    /// Known partial completion.
    Incomplete,
    /// Work was removed before dispatch or interruption was confirmed.
    Cancelled,
    /// A known failure prevented completion.
    Failed,
    /// Provider execution or result remains unresolved.
    Uncertain,
}

/// Sanitized local observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Diagnostic {
    /// Provisional delivery exceeded its count or byte limit.
    EventOverflow,
    /// Work expired while waiting for admission.
    QueueDeadline,
    /// The provider failed to finish startup in time.
    StartupDeadline,
    /// Active work reached its wall deadline.
    WallDeadline,
    /// Active work made no meaningful progress within the allowed interval.
    NoProgressDeadline,
    /// Wire bytes exceeded a configured bound.
    WireLimit,
    /// One record exceeded a configured bound.
    RecordLimit,
    /// Final output exceeded a configured bound.
    ResultLimit,
    /// A qualifying terminal was absent or invalid.
    InvalidTerminal,
    /// The provider returned a rate-limit failure.
    RateLimited,
    /// The configured credential could not be resolved or used.
    CredentialUnavailable,
    /// The endpoint rejected authentication.
    AuthenticationFailed,
    /// The endpoint reported that the requested model was unavailable.
    ModelUnavailable,
    /// The final value did not satisfy the requested schema.
    SchemaInvalid,
    /// The optional request mode could no longer be verified before dispatch.
    CapabilityUnverified,
    /// The CLI or the runtime denied a tool call. The operation continues and
    /// can still complete, but its result might be missing information.
    ToolDenied,
    /// A tool or MCP server appeared or ran against the profile policy, or a
    /// Codex hook or remote-control change violated the execution policy.
    /// The operation stops and any effects that already occurred may persist.
    ToolViolation,
    /// The route couldn't confirm the profile's tool policy, so it sent no
    /// prompt. This can also happen on text-only Qwen or Codex profiles.
    ToolUnavailable,
    /// Local shutdown did not finish safely within its budget.
    CleanupFailed,
    /// A supervised process or connection failed locally.
    TransportFailed,
}

/// Library-observed timing for an operation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Timings {
    /// Time from submission to finalization.
    pub total: Duration,
    /// Time spent preparing the request before admission.
    pub preparation: Duration,
    /// Time waiting for admission.
    pub queue: Duration,
    /// Time spent starting the exchange, when attempted.
    pub startup: Option<Duration>,
    /// Time until the first protocol event, when observed.
    pub first_protocol_event: Option<Duration>,
    /// Time until the first text delta, when observed.
    pub first_text: Option<Duration>,
    /// Time spent reconciling a stop, when attempted.
    pub reconciliation: Option<Duration>,
    /// Time spent on local cleanup, when attempted.
    pub cleanup: Option<Duration>,
}

/// Usage reported by the provider for the active operation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Usage {
    /// Number of input tokens observed, if reported.
    pub input_tokens: Option<u64>,
    /// Number of output tokens observed, if reported.
    pub output_tokens: Option<u64>,
}

/// Immutable final outcome of one submitted operation.
#[derive(Clone, PartialEq)]
pub struct Outcome {
    /// Runtime-local operation ID.
    pub operation_id: u64,
    /// Selected provider.
    pub provider: Provider,
    /// Selected transport.
    pub transport: Transport,
    /// Caller-supplied profile revision.
    pub profile_revision: u64,
    /// Requested model.
    pub requested_model: String,
    /// Effective model when observed.
    pub effective_model: Option<String>,
    /// Usage observed before finalization, including on failure.
    pub usage: Usage,
    /// Caller-visible status.
    pub status: FinalStatus,
    /// Correlated provider status, independently of local validation.
    pub provider_status: Option<FinalStatus>,
    /// Visible assistant text in provider order, including text between tool calls.
    pub text: String,
    /// Locally validated structured result.
    pub structured: Option<serde_json::Value>,
    /// Sanitized diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Observed library timing.
    pub timings: Timings,
}

/// Result of reconciling a cancellation request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CancelReport {
    /// The final operation classification after reconciliation.
    pub status: FinalStatus,
}

/// Options for opening a native session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionOptions {
    /// Permit the provider to retain history and expose an in-memory continuation handle.
    pub persistent: bool,
}

/// Options for compacting native session history.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CompactOptions {
    /// Optional bound on time spent compacting.
    pub wall_time: Option<Duration>,
}

/// Result of a native compaction attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct CompactOutcome {
    /// Evidence for the compaction operation.
    pub outcome: Outcome,
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Text(_) => "Text([redacted])",
            Self::Image { .. } => "Image([redacted])",
        })
    }
}

impl fmt::Debug for OutputMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Text => "Text",
            Self::JsonSchema(_) => "JsonSchema([redacted])",
        })
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => f.write_str("Text([redacted])"),
            Self::Progress => f.write_str("Progress"),
            Self::Tool { name, status } => f
                .debug_struct("Tool")
                .field("name", name)
                .field("status", status)
                .finish(),
        }
    }
}

impl fmt::Debug for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Outcome")
            .field("operation_id", &self.operation_id)
            .field("provider", &self.provider)
            .field("transport", &self.transport)
            .field("profile_revision", &self.profile_revision)
            .field("requested_model", &self.requested_model)
            .field("effective_model", &self.effective_model)
            .field("usage", &self.usage)
            .field("status", &self.status)
            .field("provider_status", &self.provider_status)
            .field("diagnostics", &self.diagnostics)
            .field("timings", &self.timings)
            .finish_non_exhaustive()
    }
}
