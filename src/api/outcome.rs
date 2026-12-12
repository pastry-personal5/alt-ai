use super::{ConnectorId, Provider};
use std::{fmt, time::Duration};

/// Provisional information from one operation.
#[derive(Clone, Eq, PartialEq)]
#[non_exhaustive]
pub enum Event {
    /// Provisional text delta in provider order.
    Text(String),
    /// Protocol progress without a text delta.
    Progress,
    /// Activity for a tool that the profile allows, or that Claude registered
    /// for a profile with `managed_tools`.
    ///
    /// Events have no call ID, so parallel calls to one tool can't be matched.
    Tool {
        /// Exact name from the profile's allowed tools or Claude's registered inventory.
        name: String,
        /// What the CLI or the runtime reported for the call.
        status: ToolStatus,
    },
}

/// Reported state of one tool call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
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
#[non_exhaustive]
pub enum FinalStatus {
    /// Correlated completion satisfying the output contract.
    Completed,
    /// The request was rejected before execution.
    Rejected,
    /// The provider refused the request.
    Refused,
    /// Known partial completion.
    Incomplete,
    /// The request was removed before dispatch or interruption was confirmed.
    Cancelled,
    /// A known failure prevented completion.
    Failed,
    /// Provider execution or result remains unresolved.
    Uncertain,
}

/// Sanitized local observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Diagnostic {
    /// Provisional delivery exceeded its count or byte limit.
    EventOverflow,
    /// The request expired while waiting for admission.
    QueueDeadline,
    /// The provider failed to finish startup in time.
    StartupDeadline,
    /// The operation reached its wall deadline.
    WallDeadline,
    /// The operation made no meaningful progress within the allowed interval.
    NoProgressDeadline,
    /// The encoded request exceeded a configured bound.
    RequestLimit,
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
    /// The requested model was unavailable or a qualified turn changed models.
    ModelUnavailable,
    /// The final value did not satisfy the requested schema.
    SchemaInvalid,
    /// The optional request mode could no longer be verified before dispatch.
    CapabilityUnverified,
    /// No qualification covers the requested capabilities together.
    CapabilityCombinationUnverified,
    /// Claude reported that the requested slash command is unavailable in print mode.
    PromptCommandUnavailable,
    /// The CLI or the runtime denied a tool call. The operation continues and
    /// can still complete, but its result might be missing information.
    ToolDenied,
    /// A tool or MCP server appeared or ran against the profile policy, or a
    /// Codex hook or remote-control change violated the execution policy.
    /// The operation stops and any effects that already occurred may persist.
    ToolViolation,
    /// The connector couldn't confirm the profile's tool policy, so it sent no
    /// prompt. This can also happen on text-only Qwen or Codex profiles.
    ToolUnavailable,
    /// Local shutdown did not finish safely within its budget.
    CleanupFailed,
    /// A supervised process or connection failed locally.
    TransportFailed,
    /// The local Ollama connector could not open the connection.
    ConnectionFailed,
    /// The local Ollama endpoint did not speak the expected HTTP protocol.
    InvalidProtocol,
    /// The local Ollama endpoint returned this HTTP error status.
    HttpStatus(u16),
    /// A local Ollama HTTP reply ended before the body was received.
    ReplyInterrupted(u16),
    /// A local Ollama success-status envelope contained a provider error.
    ProviderReplyError,
    /// The local Ollama reply identified a remote execution path.
    RemoteModel,
    /// The local Ollama reply did not identify the requested model.
    ModelMismatch,
}

/// Library-observed timing for an operation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Timings {
    /// Time from request receipt to final outcome publication.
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
    /// Time from dispatch to the first correlated provider terminal, when observed.
    pub turn: Option<Duration>,
    /// Time from the correlated terminal through final validation and cleanup.
    pub finalization: Option<Duration>,
    /// Longest observed interval without progress during the turn.
    pub longest_wait: Option<ProgressWait>,
    /// Time spent reconciling a stop, when attempted.
    pub reconciliation: Option<Duration>,
    /// Time spent on local cleanup, when attempted.
    pub cleanup: Option<Duration>,
}

/// An interval without observable progress during the active exchange.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProgressWait {
    /// Elapsed time without progress.
    pub elapsed: Duration,
    /// Last known stage when the interval began.
    pub since: TurnStage,
}

/// An observed stage of a dispatched turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum TurnStage {
    /// The connector started dispatch.
    Dispatch,
    /// The provider acknowledged the request.
    Accepted,
    /// A protocol event indicated progress.
    Protocol,
    /// The connector received visible assistant text.
    Text,
    /// The connector observed tool or approval activity.
    Tool,
    /// The connector received a correlated terminal.
    Terminal,
}

/// Timings measured and reported by the provider, currently on Ollama chat terminals.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProviderTimings {
    /// Total duration reported by the provider.
    pub total: Option<Duration>,
    /// Time the provider spent loading the model.
    pub model_load: Option<Duration>,
    /// Time the provider spent evaluating the prompt.
    pub prompt_evaluation: Option<Duration>,
    /// Time the provider spent generating the response.
    pub generation: Option<Duration>,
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
    /// Selected connector.
    pub connector: ConnectorId,
    /// Caller-supplied profile revision.
    pub profile_revision: u64,
    /// Requested model.
    pub requested_model: String,
    /// Last effective model reported during the turn or by its terminal. A model
    /// reported during the turn is kept even if the terminal never arrives.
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
    /// Provider-reported timings, when present on a terminal record.
    pub provider_timings: Option<ProviderTimings>,
}

/// Result of reconciling a cancellation request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CancelReport {
    /// The final operation classification after reconciliation.
    pub status: FinalStatus,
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
            .field("connector", &self.connector)
            .field("profile_revision", &self.profile_revision)
            .field("requested_model", &self.requested_model)
            .field("effective_model", &self.effective_model)
            .field("usage", &self.usage)
            .field("status", &self.status)
            .field("provider_status", &self.provider_status)
            .field("diagnostics", &self.diagnostics)
            .field("timings", &self.timings)
            .field("provider_timings", &self.provider_timings)
            .finish_non_exhaustive()
    }
}
