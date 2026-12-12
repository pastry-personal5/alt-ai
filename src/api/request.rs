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

/// Reasoning effort selected for a Claude Code turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ClaudeReasoningEffort {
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

/// Typed settings selecting the model or generation options for one request.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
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
        /// Reasoning effort override. `None` uses Claude Code's default.
        reasoning_effort: Option<ClaudeReasoningEffort>,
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
    /// Generation settings for a local-only Ollama profile.
    OllamaLocal {
        /// Model context length in tokens.
        num_ctx: u32,
        /// Model residency in seconds. Negative values request indefinite residency.
        keep_alive: i64,
        /// Whether to request thinking.
        think: bool,
        /// Maximum number of predicted tokens.
        prediction_limit: u32,
        /// Finite nonnegative sampling temperature.
        temperature: f64,
    },
    /// Warm up a local-only Ollama model. Use an empty message list and text output.
    OllamaWarmup {
        /// Model context length in tokens.
        num_ctx: u32,
        /// Model residency in seconds. Negative values request indefinite residency.
        keep_alive: i64,
    },
}

impl ProviderOptions {
    pub(crate) fn provider_and_model(&self) -> Option<(Provider, Option<&str>)> {
        let (provider, model) = match self {
            Self::Default => return None,
            Self::Qwen { model } => (Provider::Qwen, model),
            Self::Claude { model, .. } => (Provider::Claude, model),
            Self::Codex { model, .. } => (Provider::Codex, model),
            Self::Ollama { model, .. } => (Provider::Ollama, model),
            Self::OllamaLocal { .. } | Self::OllamaWarmup { .. } => {
                return Some((Provider::Ollama, None));
            }
        };
        Some((provider, model.as_deref()))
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

/// A model reported by a profile's connector.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ModelInfo {
    /// Value for the model field of the matching [`ProviderOptions`] variant.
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
    /// Levels for [`ProviderOptions::Codex`]. Levels that [`ReasoningEffort`]
    /// can't express, such as `max` and `ultra`, are left out.
    Codex {
        /// Accepted levels.
        supported: Vec<ReasoningEffort>,
        /// The provider's default level, when it is one of `supported`.
        default: Option<ReasoningEffort>,
    },
    /// Levels for [`ProviderOptions::Claude`]. Empty when the model takes no effort setting.
    Claude {
        /// Accepted levels.
        supported: Vec<ClaudeReasoningEffort>,
    },
}
