use super::Mode;
use crate::{api::*, profile::ResolvedProfile};
use serde_json::Value;
use std::time::Duration;

pub(crate) struct Prepared {
    pub(super) model: String,
    pub(super) validator: Option<jsonschema::Validator>,
    pub(super) wall: Duration,
    pub(super) stop: Duration,
    pub(super) cleanup: Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OperationKind {
    Generate,
    Compact,
    Warmup,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TurnShape {
    pub(crate) operation: OperationKind,
    pub(crate) mode: Mode,
    pub(crate) messages: Vec<MessageShape>,
    pub(crate) schema: bool,
    pub(crate) codex_effort: Option<ReasoningEffort>,
    pub(crate) qwen_effort: Option<QwenReasoningEffort>,
}

impl TurnShape {
    pub(crate) fn new(request: &Request, mode: Mode, compact: bool) -> Self {
        let operation = if compact {
            OperationKind::Compact
        } else if matches!(
            request.options,
            ProviderOptions::OllamaWarmup(_) | ProviderOptions::OmlxWarmup
        ) {
            OperationKind::Warmup
        } else {
            OperationKind::Generate
        };
        Self {
            operation,
            mode,
            messages: request
                .messages
                .iter()
                .map(|message| MessageShape {
                    role: message.role,
                    parts: message
                        .parts
                        .iter()
                        .map(|part| match part {
                            Part::Text(_) => PartShape::Text,
                            Part::Image { media_type, .. } => PartShape::Image {
                                media_type: media_type.clone(),
                            },
                        })
                        .collect(),
                })
                .collect(),
            schema: matches!(request.output, OutputMode::JsonSchema(_)),
            codex_effort: match &request.options {
                ProviderOptions::Codex(options) => options.reasoning_effort,
                _ => None,
            },
            qwen_effort: match &request.options {
                ProviderOptions::Qwen(options) => options.reasoning_effort,
                _ => None,
            },
        }
    }

    pub(crate) fn has_images(&self) -> bool {
        self.messages
            .iter()
            .flat_map(|message| &message.parts)
            .any(|part| matches!(part, PartShape::Image { .. }))
    }

    /// Whether the request needs a native session, including to compact one.
    pub(crate) fn in_session(&self) -> bool {
        self.mode != Mode::OneShot || self.operation == OperationKind::Compact
    }

    pub(crate) fn features(&self) -> Vec<Capability> {
        let mut features = Vec::new();
        if self.has_images() {
            features.push(Capability::ImageInput);
        }
        if self.schema {
            features.push(Capability::StructuredOutput);
        }
        if self.mode != Mode::OneShot {
            features.push(Capability::NativeSession);
        }
        if self.operation == OperationKind::Compact {
            features.push(Capability::Compaction);
        }
        features
    }
}

/// Rules for a request sent to a session opened with this profile's model.
pub(super) fn validate_session_request(
    profile: &ResolvedProfile,
    request: &Request,
) -> Result<(), Error> {
    let pinned = request
        .model
        .as_ref()
        .is_none_or(|model| *model == profile.profile.model);
    if !pinned
        || request
            .messages
            .iter()
            .any(|message| message.role != Role::User)
    {
        return Err(Error::InvalidRequest);
    }
    Ok(())
}

impl Prepared {
    pub(crate) fn new(
        profile: &ResolvedProfile,
        request: &Request,
        allow_empty: bool,
    ) -> Result<Self, Error> {
        let profile = &profile.profile;
        let limits = &profile.limits;
        if request
            .options
            .provider()
            .is_some_and(|provider| provider != profile.config.provider())
        {
            return Err(Error::InvalidRequest);
        }
        let model = request.model.as_deref().unwrap_or(&profile.model);
        let local = matches!(profile.config, ConnectorConfig::OllamaLocal { .. });
        let local_options = matches!(
            request.options,
            ProviderOptions::OllamaLocal(_) | ProviderOptions::OllamaWarmup(_)
        );
        let warmup = matches!(
            request.options,
            ProviderOptions::OllamaWarmup(_) | ProviderOptions::OmlxWarmup
        );
        if !valid_model_id(model)
            // The load URL builder removes dot segments instead of encoding them.
            || (request.options == ProviderOptions::OmlxWarmup && matches!(model, "." | ".."))
            || local != local_options
            || (local && request.model.is_some())
            || (request.messages.is_empty() && !allow_empty && !warmup)
        {
            return Err(Error::InvalidRequest);
        }
        let mut size = 0usize;
        for message in &request.messages {
            if message.parts.is_empty() {
                return Err(Error::InvalidRequest);
            }
            crate::connector::validate_message(&profile.config, message)?;
            for part in &message.parts {
                let length = match part {
                    Part::Text(text) => text.len(),
                    Part::Image { media_type, bytes } => {
                        bytes.len().saturating_add(media_type.len())
                    }
                };
                size = size.saturating_add(length);
            }
        }
        if size > limits.request_bytes {
            return Err(Error::InvalidRequest);
        }
        // oMLX checks each admitted image format in its own validation.
        let omlx = matches!(profile.config, ConnectorConfig::Omlx(_));
        if !local
            && !omlx
            && request
                .messages
                .iter()
                .flat_map(|message| &message.parts)
                .any(|part| match part {
                    Part::Text(_) => false,
                    Part::Image { media_type, bytes } => {
                        !crate::media::is_png(media_type, bytes)
                            && !crate::media::is_webp(media_type, bytes)
                    }
                })
        {
            return Err(Error::InvalidRequest);
        }
        let size = crate::connector::validate_request(
            &profile.config,
            request,
            size,
            limits.request_bytes,
        )?;
        let validator = match &request.output {
            OutputMode::Text => None,
            OutputMode::JsonSchema(schema) => {
                if schema.to_string().len() > limits.request_bytes - size {
                    return Err(Error::InvalidRequest);
                }
                Some(
                    jsonschema::options()
                        .with_retriever(InlineSchemas)
                        .build(schema)
                        .map_err(|_| Error::InvalidRequest)?,
                )
            }
        };
        Ok(Self {
            model: model.to_owned(),
            validator,
            wall: limits.wall_time.choose(request.limits.wall_time)?,
            stop: limits.stop_wait.choose(request.limits.stop_wait)?,
            cleanup: limits.cleanup.choose(request.limits.cleanup)?,
        })
    }
}

struct InlineSchemas;

impl jsonschema::Retrieve for InlineSchemas {
    fn retrieve(
        &self,
        _: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        Err("external schema retrieval is disabled".into())
    }
}
