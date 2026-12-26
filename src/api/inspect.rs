use super::{
    CapabilityCombination, CheckReport, ConnectorId, ModelReasoning, ProviderOptions, Role,
};

/// How one request would use a connector, without its content.
///
/// Pass it to [`CapabilityReport::support`](crate::CapabilityReport::support).
/// It omits message text, image bytes, and the schema. Generation settings
/// can include stop strings. The report supplies the model and policy.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RequestShape {
    /// Operation the request belongs to.
    pub operation: OperationShape,
    /// Ordered messages. Leave empty for compaction or warm-up.
    pub messages: Vec<MessageShape>,
    /// Whether the request asks for JSON validated against a schema.
    pub json_schema: bool,
    /// Generation settings to send with the request.
    pub options: ProviderOptions,
}

impl RequestShape {
    /// Describes a text-output request with default generation settings.
    pub fn new(operation: OperationShape, messages: Vec<MessageShape>) -> Self {
        Self {
            operation,
            messages,
            json_schema: false,
            options: ProviderOptions::Default,
        }
    }
}

/// Operation described by a [`RequestShape`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum OperationShape {
    /// A [`Client::run`](crate::Client::run) request.
    OneShot,
    /// A [`Session::run`](crate::Session::run) request.
    SessionTurn {
        /// Matches [`SessionOptions::persistent`](crate::SessionOptions::persistent).
        persistent: bool,
    },
    /// A [`Session::compact`](crate::Session::compact) request.
    Compaction {
        /// Matches [`SessionOptions::persistent`](crate::SessionOptions::persistent).
        persistent: bool,
    },
}

/// Role and ordered part kinds of one message.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageShape {
    /// Message role.
    pub role: Role,
    /// Ordered part kinds.
    pub parts: Vec<PartShape>,
}

impl MessageShape {
    /// Describes a message.
    pub fn new(role: Role, parts: Vec<PartShape>) -> Self {
        Self { role, parts }
    }
}

/// Kind of one message part.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PartShape {
    /// UTF-8 text.
    Text,
    /// Encoded image.
    Image {
        /// Media type, such as `image/png`.
        media_type: String,
    },
}

/// Answer for one [`RequestShape`]. Submission always makes its own decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Support {
    /// The shape uses no optional capability. Inference can still fail.
    Baseline,
    /// One current qualification covers the whole shape.
    Verified,
    /// The caller opted into attempting this one-shot shape without qualification.
    AllowedUnqualified,
    /// The shape can't run with this connector, profile, or observed provider.
    Unsupported(UnsupportedReason),
    /// Evidence is missing, stale, ambiguous, or out of scope.
    Unknown(UnknownReason),
}

/// Why a request shape can't run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum UnsupportedReason {
    /// The connector has no path for this use.
    NoConnectorPath,
    /// The profile's policy forbids it.
    ProfilePolicy,
    /// The observed provider version blocks every request under this profile.
    ProviderVersion,
    /// The provider's catalog lacks the selected model.
    ModelUnavailable,
    /// A test demonstrated that these capabilities don't work together, or at
    /// all when only one is named.
    Incompatible(CapabilityCombination),
}

/// Why support for a request shape is unknown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum UnknownReason {
    /// The provider, login, or model could not be observed.
    ObservationFailed,
    /// The observation is too old. Inspect the profile again.
    Expired,
    /// No qualification covers these capabilities together in this scope.
    Unqualified(CapabilityCombination),
    /// More than one qualification applies.
    Ambiguous(CapabilityCombination),
}

/// Local description of what a profile lets its backend access.
///
/// This reports configuration. It is not proof of the provider's behavior, and
/// it names no paths.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct AccessReport {
    /// Connector selected by the profile.
    pub connector: ConnectorId,
    /// Where submitted content goes for inference.
    pub inference: InferenceDestination,
    /// File access.
    pub files: AccessLimit,
    /// Readable folders granted by alt-ai, counting the workspace. `None` when
    /// the provider decides.
    pub readable_folders: Option<usize>,
    /// Command execution.
    pub commands: AccessLimit,
    /// Web search. Model traffic is separate.
    pub web_search: AccessLimit,
    /// Provider hooks.
    pub hooks: AccessLimit,
    /// File mentions and slash commands inside a prompt.
    pub prompt_commands: AccessLimit,
    /// What happens when the provider asks for permission.
    pub approvals: ApprovalHandling,
    /// Who can keep and resend conversation history.
    pub history: HistoryReport,
}

/// One access setting and what stands behind it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct AccessLimit {
    /// Configured access.
    pub access: Access,
    /// Who chooses the setting.
    pub control: AccessControl,
    /// Component that enforces it.
    pub enforced_by: Enforcer,
    /// When alt-ai can check it.
    pub checked: AccessCheck,
}

/// Configured level of access.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Access {
    /// Requested off.
    Off,
    /// Read-only access.
    ReadOnly,
    /// Cached web search. The provider can rewrite queries.
    CachedSearch,
    /// The provider or its administrator decides, and alt-ai can't limit it.
    ProviderDecides,
}

/// Who chooses an access setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum AccessControl {
    /// Fixed by the connector.
    Fixed,
    /// Selected by the application through the profile.
    Profile,
    /// Delegated to the provider.
    Provider,
}

/// Component that enforces an access setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Enforcer {
    /// The connector offers no such path to the model.
    Connector,
    /// The provider's CLI enforces the requested setting.
    Provider,
    /// A separate tool server, outside the provider's command sandbox.
    ToolServer,
}

/// When alt-ai can check that an access setting holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum AccessCheck {
    /// Follows from the connector, so there is nothing to observe.
    NotNeeded,
    /// Checked against the provider before it receives content.
    BeforeDispatch,
    /// Reported by the provider after it receives content.
    AfterDispatch,
    /// Can't be established.
    Never,
}

/// Where submitted content goes for inference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum InferenceDestination {
    /// The CLI's own configuration and login choose the service.
    ProviderConfigured,
    /// The profile's HTTP endpoint. Even a loopback server can route elsewhere.
    Endpoint,
    /// A loopback server whose replies must not report remote execution. This
    /// can't attest to all of the server's network activity.
    LocalEndpoint,
}

/// Handling of the provider's permission requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ApprovalHandling {
    /// alt-ai denies every request, and disabled tools can't run without one.
    Denied,
    /// alt-ai declines requests, but the provider can act without asking.
    DeclinedIfAsked,
    /// The provider is told never to ask.
    PromptsDisabled,
    /// The connector has no tools to approve.
    Inapplicable,
}

/// Who holds conversation history, and what outlives each process.
///
/// A warm worker or a loaded model is not history.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct HistoryReport {
    /// Message roles a caller can resend from its own transcript.
    pub caller_roles: Vec<Role>,
    /// History stored by the provider.
    pub provider_stored: HistorySupport,
    /// Follow-ups that depend on one live provider process.
    pub live_process: HistorySupport,
    /// Reload in a new provider process.
    pub process_reload: HistorySupport,
    /// Recovery after the application restarts.
    pub application_restart: HistorySupport,
    /// Compaction with confirmed completion.
    pub compaction: HistorySupport,
}

/// Availability of one history feature.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum HistorySupport {
    /// The connector doesn't offer it.
    Unavailable,
    /// It needs [`CliPolicy::allow_persistence`](crate::CliPolicy::allow_persistence).
    NeedsPersistence,
    /// The profile permits it. The model still needs a qualification.
    Permitted,
}

/// A provider's own statement about image input. It is not a qualification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ImageDeclaration {
    /// Whether image input was declared.
    pub supported: bool,
    /// What the declaration describes.
    pub source: DeclarationSource,
}

/// Subject of a provider declaration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum DeclarationSource {
    /// The selected model.
    Model,
    /// The agent as a whole, whichever model it uses.
    Agent,
}

/// A rule that depends on content, so only submission can check it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SubmissionCondition {
    /// Encoded content must fit the profile's request limit.
    RequestBytes,
    /// Images must be complete, correctly labeled containers.
    ImageContainer,
    /// The schema must compile without external references.
    SchemaCompiles,
    /// The serialized schema must be smaller than 128 KiB.
    SchemaArgumentBytes,
    /// The prompt must contain visible text.
    NonblankPrompt,
    /// The prompt must not start with `/`.
    NoLeadingSlash,
    /// A prompt containing `@` needs exactly this provider version.
    MentionNeedsVersion(&'static str),
    /// A prompt containing `@` needs one of these exact provider versions.
    MentionNeedsOneOfVersions(&'static [&'static str]),
    /// A prompt containing `@` needs this provider version or a later one with
    /// the same major version.
    MentionNeedsVersionFrom(&'static str),
    /// A prompt containing `@` is rejected.
    NoMentions,
    /// Compaction needs a session that already received a turn.
    CompactionNeedsTurn,
}

/// Bounded observation of one model under one profile.
///
/// Created by [`Client::capabilities`](crate::Client::capabilities). Readiness
/// and qualifications describe the moment of inspection.
#[derive(Clone)]
#[non_exhaustive]
pub struct CapabilityReport {
    /// Selected model ID.
    pub model: String,
    /// Readiness of the selected model, with single-capability summaries.
    pub check: CheckReport,
    /// Configured access and history.
    pub access: AccessReport,
    /// The provider's image declaration, when it made one.
    pub image_input: Option<ImageDeclaration>,
    /// Reasoning levels reported for the selected model. Levels can be accepted
    /// even when this is [`ModelReasoning::Unreported`].
    pub reasoning: ModelReasoning,
    /// Rules that only submission can check.
    pub conditions: Vec<SubmissionCondition>,
    pub(crate) observation: std::sync::Arc<crate::runtime::Observation>,
}

impl std::fmt::Debug for CapabilityReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The observation holds resolved paths and environment values.
        f.debug_struct("CapabilityReport")
            .field("model", &self.model)
            .field("check", &self.check)
            .field("access", &self.access)
            .field("image_input", &self.image_input)
            .field("reasoning", &self.reasoning)
            .field("conditions", &self.conditions)
            .finish_non_exhaustive()
    }
}
