use std::{fmt, time::Duration};

/// Provider supported by the connector contract.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum Provider {
    /// Qwen Code.
    Qwen,
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// Ollama.
    Ollama,
    /// oMLX.
    Omlx,
    #[cfg(test)]
    Echo,
}

/// Built-in connector used to communicate with a provider.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum ConnectorId {
    /// Agent Client Protocol over stdio.
    QwenAcp,
    /// Isolated Qwen Code headless JSON stream.
    QwenHeadless,
    /// Print-mode JSON stream.
    ClaudePrint,
    /// App Server over stdio.
    CodexAppServer,
    /// Native HTTP chat.
    OllamaChat,
    /// oMLX over loopback HTTP or WebSocket.
    OmlxChat,
    #[cfg(test)]
    Echo,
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

impl Part {
    /// Creates an image part after checking the PNG container.
    pub fn png(bytes: impl Into<Vec<u8>>) -> Result<Self, super::Error> {
        let bytes = bytes.into();
        crate::media::is_png("image/png", &bytes)
            .then_some(Self::Image {
                media_type: "image/png".into(),
                bytes,
            })
            .ok_or(super::Error::InvalidRequest)
    }

    /// Creates an image part after checking the JPEG container.
    pub fn jpeg(bytes: impl Into<Vec<u8>>) -> Result<Self, super::Error> {
        let bytes = bytes.into();
        crate::media::is_jpeg("image/jpeg", &bytes)
            .then_some(Self::Image {
                media_type: "image/jpeg".into(),
                bytes,
            })
            .ok_or(super::Error::InvalidRequest)
    }

    /// Creates an image part after checking the framing of a simple opaque WebP still.
    pub fn webp(bytes: impl Into<Vec<u8>>) -> Result<Self, super::Error> {
        let bytes = bytes.into();
        crate::media::is_webp("image/webp", &bytes)
            .then_some(Self::Image {
                media_type: "image/webp".into(),
                bytes,
            })
            .ok_or(super::Error::InvalidRequest)
    }

    /// Creates an `image/heif` part after checking the container.
    ///
    /// Accepts only an `avif`-branded, `mif1`-compatible file whose primary
    /// item is AV1. HEVC HEIC files are rejected.
    pub fn heif(bytes: impl Into<Vec<u8>>) -> Result<Self, super::Error> {
        let bytes = bytes.into();
        crate::media::is_heif("image/heif", &bytes)
            .then_some(Self::Image {
                media_type: "image/heif".into(),
                bytes,
            })
            .ok_or(super::Error::InvalidRequest)
    }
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
#[non_exhaustive]
pub enum ReasoningEffort {
    /// Disable reasoning on models that accept the native `none` level.
    Off,
    /// Minimal effort, where supported.
    Minimal,
    /// Low effort.
    Low,
    /// Medium effort.
    Medium,
    /// High effort.
    High,
    /// Extra-high effort.
    ExtraHigh,
    /// Maximum effort, where supported.
    Max,
}

/// Reasoning effort selected for a Claude Code turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ClaudeReasoningEffort {
    /// Disable extended thinking on models and providers that allow it.
    Off,
    /// Low effort.
    Low,
    /// Medium effort.
    Medium,
    /// High effort.
    High,
    /// Extra-high effort, where supported by the selected model.
    ExtraHigh,
    /// Maximum effort, where supported by the selected model.
    Max,
}

/// Typed generation settings for one request.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum ProviderOptions {
    /// Use profile defaults.
    #[default]
    Default,
    /// Qwen Code settings for ACP or headless.
    Qwen(QwenOptions),
    /// Claude Code settings.
    Claude(ClaudeOptions),
    /// Codex settings.
    Codex(CodexOptions),
    /// Ollama chat settings.
    Ollama(OllamaOptions),
    /// oMLX chat settings.
    Omlx(OmlxOptions),
    /// Load an oMLX model without a prompt. Use an empty message list and text
    /// output. Aliases and IDs that contain `/` can't be loaded, and neither can
    /// a model that the server lists only by an alias.
    OmlxWarmup,
    /// Generation settings for a local-only Ollama profile.
    OllamaLocal(OllamaLocalOptions),
    /// Warm up a local-only Ollama model. Use an empty message list and text output.
    OllamaWarmup(OllamaWarmupOptions),
}

impl ProviderOptions {
    pub(crate) fn provider(&self) -> Option<Provider> {
        match self {
            Self::Default => None,
            Self::Qwen(_) => Some(Provider::Qwen),
            Self::Claude(_) => Some(Provider::Claude),
            Self::Codex(_) => Some(Provider::Codex),
            Self::Omlx(_) | Self::OmlxWarmup => Some(Provider::Omlx),
            Self::Ollama(_) | Self::OllamaLocal(_) | Self::OllamaWarmup(_) => {
                Some(Provider::Ollama)
            }
        }
    }
}

/// Reasoning selection for Qwen Code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum QwenReasoningEffort {
    /// Disable thinking.
    Off,
    /// Low effort.
    Low,
    /// Medium effort.
    Medium,
    /// High effort.
    High,
    /// Extra-high effort.
    ExtraHigh,
    /// Maximum effort.
    Max,
}

/// Generation settings for a Qwen Code turn.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct QwenOptions {
    /// Reasoning selection for this turn. Omission uses the configured default.
    pub reasoning_effort: Option<QwenReasoningEffort>,
}

/// Generation settings for a Codex turn.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct CodexOptions {
    /// Reasoning effort override. Omission uses the provider default.
    pub reasoning_effort: Option<ReasoningEffort>,
}

/// Generation settings for a Claude Code turn.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ClaudeOptions {
    /// Reasoning effort override. Omission uses the provider default.
    pub reasoning_effort: Option<ClaudeReasoningEffort>,
}

/// Generation settings for Ollama chat.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct OllamaOptions {
    /// Whether to request thinking.
    pub think: Option<bool>,
    /// Explicit thinking selection. Takes precedence over `think`.
    pub reasoning_effort: Option<OllamaReasoningEffort>,
    /// Maximum number of predicted tokens.
    pub prediction_limit: Option<u32>,
}

/// Thinking selection for a model that reports its controls through Ollama.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OllamaReasoningEffort {
    /// Disable thinking.
    Off,
    /// Enable thinking using the model's ungraded on setting.
    On,
    /// Select an exact level advertised by the model, such as `low`, `medium`,
    /// or `high`.
    Level(String),
}

/// Native reasoning levels for Qwen4 on oMLX.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OmlxReasoningEffort {
    /// Disable thinking and override the Qwen4 preset's effort.
    Off,
    /// Low effort.
    Low,
    /// High effort.
    High,
    /// Extra-high effort.
    ExtraHigh,
}

/// Generation settings for oMLX Chat Completions.
#[derive(Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct OmlxOptions {
    /// Set to `Some(true)` to enable thinking for this turn without a named level.
    /// The selected model's chat template controls support.
    pub enable_thinking: Option<bool>,
    /// Explicit Qwen4 reasoning selection. A positive level enables thinking if
    /// the toggle is omitted. An explicit false toggle turns thinking off.
    pub reasoning_effort: Option<OmlxReasoningEffort>,
    /// Finite nonnegative sampling temperature. Omission uses the server's
    /// setting. A server with `force_sampling` on ignores this value.
    pub temperature: Option<f64>,
    /// Maximum generated tokens, at least one. Omission uses the server's
    /// setting. Reaching it returns [`FinalStatus::Incomplete`](super::FinalStatus::Incomplete).
    pub max_tokens: Option<u32>,
    /// Nucleus sampling, above 0 and up to 1. Omission uses the server's
    /// setting. A server with `force_sampling` on ignores this value.
    pub top_p: Option<f64>,
    /// Number of most likely tokens to sample from. 0 turns it off. Omission
    /// uses the server's setting. A server with `force_sampling` on ignores
    /// this value.
    pub top_k: Option<u32>,
    /// Minimum probability relative to the most likely token, from 0 to 1.
    /// Omission uses the server's setting.
    pub min_p: Option<f64>,
    /// Finite penalty above 0 for repeated tokens. 1.0 turns it off. Omission
    /// uses the server's setting.
    pub repetition_penalty: Option<f64>,
    /// Finite penalty for tokens that already appeared. Omission uses the
    /// server's setting.
    pub presence_penalty: Option<f64>,
    /// Finite penalty that grows with each appearance of a token. Omission uses
    /// the server's setting.
    pub frequency_penalty: Option<f64>,
    /// Best-effort sampling seed. The same seed can still give different text.
    pub seed: Option<u64>,
    /// Maximum reasoning tokens. Sent only when the request turns thinking on.
    /// Omission uses the server's setting.
    pub thinking_budget: Option<u32>,
    /// Nonempty strings that end the reply. An empty list sets none.
    pub stop: Vec<String>,
}

impl fmt::Debug for OmlxOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OmlxOptions")
            .field("enable_thinking", &self.enable_thinking)
            .field("reasoning_effort", &self.reasoning_effort)
            .field("temperature", &self.temperature)
            .field("max_tokens", &self.max_tokens)
            .field("top_p", &self.top_p)
            .field("top_k", &self.top_k)
            .field("min_p", &self.min_p)
            .field("repetition_penalty", &self.repetition_penalty)
            .field("presence_penalty", &self.presence_penalty)
            .field("frequency_penalty", &self.frequency_penalty)
            .field("seed", &self.seed)
            .field("thinking_budget", &self.thinking_budget)
            .field("stop_count", &self.stop.len())
            .finish()
    }
}

/// Generation settings for a local-only Ollama profile.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct OllamaLocalOptions {
    /// Model context length in tokens.
    pub num_ctx: u32,
    /// Model residency in seconds. Negative values request indefinite residency.
    pub keep_alive: i64,
    /// Whether to request thinking.
    pub think: bool,
    /// Explicit thinking selection. Takes precedence over `think`.
    pub reasoning_effort: Option<OllamaReasoningEffort>,
    /// Maximum number of predicted tokens.
    pub prediction_limit: u32,
    /// Finite nonnegative sampling temperature.
    pub temperature: f64,
}

impl OllamaLocalOptions {
    /// Creates settings. The client validates the values at submission.
    pub fn new(
        num_ctx: u32,
        keep_alive: i64,
        think: bool,
        prediction_limit: u32,
        temperature: f64,
    ) -> Self {
        Self {
            num_ctx,
            keep_alive,
            think,
            reasoning_effort: None,
            prediction_limit,
            temperature,
        }
    }
}

/// Warm-up settings for a local-only Ollama profile.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct OllamaWarmupOptions {
    /// Model context length in tokens.
    pub num_ctx: u32,
    /// Model residency in seconds. Negative values request indefinite residency.
    pub keep_alive: i64,
}

impl OllamaWarmupOptions {
    /// Creates settings. The client validates the values at submission.
    pub fn new(num_ctx: u32, keep_alive: i64) -> Self {
        Self {
            num_ctx,
            keep_alive,
        }
    }
}

/// Overrides bounded by the selected profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestLimits {
    /// Wall-clock budget for an active operation.
    pub wall_time: Option<Duration>,
    /// Budget for provider stop reconciliation.
    pub stop_wait: Option<Duration>,
    /// Budget for local cleanup after reconciliation.
    pub cleanup: Option<Duration>,
}

/// One-shot conversation or new native-session input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    /// Model ID from the selected connector. Omission uses the session pin or profile default.
    /// An explicit ID must be nonblank and contain no NUL byte.
    pub model: Option<String>,
    /// Ordered messages.
    pub messages: Vec<Message>,
    /// Final output contract.
    pub output: OutputMode,
    /// Provider-specific turn settings.
    pub options: ProviderOptions,
    /// Per-turn resource overrides.
    pub limits: RequestLimits,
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

pub(crate) fn valid_model_id(model: &str) -> bool {
    !model.trim().is_empty() && !model.contains('\0')
}

/// A model reported by a profile's connector.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ModelInfo {
    /// Value to pass unchanged as [`Request::model`].
    pub model: String,
    /// Name the provider shows for the model, when reported.
    pub display_name: Option<String>,
    /// Reasoning levels the model accepts.
    pub reasoning: ModelReasoning,
}

/// Reasoning levels a listed model accepts, typed for its [`ProviderOptions`] variant.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum ModelReasoning {
    /// The provider reports no settable levels.
    #[default]
    Unreported,
    /// Levels for [`CodexOptions::reasoning_effort`].
    Codex {
        /// Accepted levels.
        supported: Vec<ReasoningEffort>,
        /// The provider's default level, when it is one of `supported`.
        default: Option<ReasoningEffort>,
        /// Reported levels without a selectable variant, such as `ultra`.
        display_only: Vec<String>,
    },
    /// Levels for [`ClaudeOptions::reasoning_effort`]. Empty when the model takes no effort setting.
    Claude {
        /// Accepted levels.
        supported: Vec<ClaudeReasoningEffort>,
    },
}
