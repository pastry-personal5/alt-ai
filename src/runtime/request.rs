use super::Mode;
use crate::{api::*, profile::ResolvedProfile};
use serde_json::Value;
use std::time::Duration;

pub(crate) struct Prepared {
    pub(super) model: String,
    pub(super) mode: Mode,
    pub(super) required: Vec<Capability>,
    pub(super) validator: Option<jsonschema::Validator>,
    pub(super) wall: Duration,
    pub(super) stop: Duration,
    pub(super) cleanup: Duration,
}

impl Prepared {
    pub(crate) fn new(
        profile: &ResolvedProfile,
        request: &Request,
        compact: bool,
    ) -> Result<Self, Error> {
        let profile = &profile.profile;
        let limits = &profile.limits;
        let model = match request.options.provider_and_model() {
            Some((provider, model)) if provider == profile.config.provider() => {
                model.unwrap_or(&profile.model)
            }
            Some(_) => return Err(Error::InvalidRequest),
            None => &profile.model,
        };
        let local = matches!(profile.config, ConnectorConfig::OllamaLocal { .. });
        let warmup = matches!(request.options, ProviderOptions::OllamaWarmup { .. });
        let local_options =
            warmup || matches!(request.options, ProviderOptions::OllamaLocal { .. });
        if model.trim().is_empty()
            || local != local_options
            || (request.messages.is_empty() && !compact && !warmup)
        {
            return Err(Error::InvalidRequest);
        }
        let mut required = Vec::new();
        let mut size = 0usize;
        for message in &request.messages {
            if message.parts.is_empty() {
                return Err(Error::InvalidRequest);
            }
            crate::connector::validate_message(&profile.config, message)?;
            for part in &message.parts {
                let length = match part {
                    Part::Text(text) => text.len(),
                    Part::Image { media_type, bytes }
                        if !bytes.is_empty() && media_type.starts_with("image/") =>
                    {
                        // Local Ollama verifies the endpoint and model at connector startup,
                        // so failed probes retain typed diagnostics in the final outcome.
                        if !local && !required.contains(&Capability::ImageInput) {
                            required.push(Capability::ImageInput);
                        }
                        bytes.len().saturating_add(media_type.len())
                    }
                    Part::Image { .. } => return Err(Error::InvalidRequest),
                };
                size = size.saturating_add(length);
            }
        }
        if size > limits.request_bytes {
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
                required.push(Capability::StructuredOutput);
                Some(
                    jsonschema::options()
                        .with_retriever(InlineSchemas)
                        .build(schema)
                        .map_err(|_| Error::InvalidRequest)?,
                )
            }
        };
        if compact {
            required.push(Capability::Compaction);
        }
        Ok(Self {
            model: model.to_owned(),
            mode: Mode::OneShot,
            required,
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
