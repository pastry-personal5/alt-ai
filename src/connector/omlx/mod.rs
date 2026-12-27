use super::{Connector, ConnectorCheck, Exchange, Inspection, SessionSetup, Task, Turn};
use crate::{
    api::*,
    connector::cli::qualifies,
    live::Audio,
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode, TurnShape},
    transport::http_json,
};
use reqwest::{
    Client, RequestBuilder, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::IpAddr, sync::Arc};
use tokio::time::timeout;

mod live;
mod load;
mod stream;

/// The first qualified version; later versions with the same major version also qualify.
const QUALIFIED_VERSION: &str = "0.8.5";
/// Independently qualified file and microphone routes.
const FILE_VERSION: &str = "0.8.9";
const LIVE_VERSION: &str = "0.8.9";
/// The speech model qualified for vocabulary prompts on the file route.
const FILE_PROMPT_MODEL: &str = "Qwen3-ASR-1.7B-bf16";
/// The model whose image input and schema output were probed on the qualified version.
const QUALIFIED_MODEL: &str = "Qwen4-35B-A3B-oQ6e-mtp";
/// Bounds health, catalog, version, and load replies. The chat stream uses `Limits::wire_bytes`.
const CONTROL_REPLY_BYTES: usize = 1024 * 1024;
const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/heif"];

pub(super) struct Omlx {
    client: Option<Client>,
    resolver: Option<Arc<dyn CredentialResolver>>,
}

impl Omlx {
    pub(super) fn new(resolver: Option<Arc<dyn CredentialResolver>>) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .build()
                .ok(),
            resolver,
        }
    }

    fn endpoint<'a>(&'a self, profile: &'a ResolvedProfile) -> Result<Endpoint<'a>, Diagnostic> {
        let ConnectorConfig::Omlx(config) = &profile.profile.config else {
            unreachable!("runtime selected the oMLX connector");
        };
        Ok(Endpoint {
            client: self.client.as_ref().ok_or(Diagnostic::TransportFailed)?,
            config,
        })
    }

    async fn secret(&self, config: &OmlxConfig) -> Result<Option<Secret>, Diagnostic> {
        let Some(reference) = &config.credential else {
            return Ok(None);
        };
        let unavailable = Diagnostic::CredentialUnavailable;
        let secret = self
            .resolver
            .as_ref()
            .ok_or(unavailable)?
            .resolve(reference)
            .await
            .map_err(|_| unavailable)?;
        if secret.0.trim().is_empty() {
            return Err(unavailable);
        }
        Ok(Some(secret))
    }

    async fn authorization(&self, config: &OmlxConfig) -> Result<Option<HeaderValue>, Diagnostic> {
        self.secret(config).await?.as_ref().map(bearer).transpose()
    }

    async fn open_audio(&self, turn: &Turn, audio: Audio) -> Result<Box<dyn Exchange>, Diagnostic> {
        let endpoint = self.endpoint(&turn.profile)?;
        let secret = self.secret(endpoint.config).await?;
        let authorization = secret.as_ref().map(bearer).transpose()?;
        let catalog = endpoint.catalog(authorization.as_ref()).await?;
        if catalog.get(&turn.model).and_then(Option::as_deref) != Some("audio_stt") {
            return Err(Diagnostic::ModelUnavailable);
        }
        let floor = match audio {
            Audio::Live(_) => LIVE_VERSION,
            Audio::File { .. } => FILE_VERSION,
        };
        if !qualifies(&endpoint.version().await?, floor) {
            return Err(Diagnostic::ToolUnavailable);
        }
        match audio {
            Audio::Live(live) => Ok(Box::new(live::Live::new(
                &endpoint.config.endpoint,
                secret,
                turn,
                live,
            )?)),
            Audio::File {
                wav,
                language,
                prompt,
            } => {
                if prompt.is_some() && turn.model != FILE_PROMPT_MODEL {
                    return Err(Diagnostic::CapabilityUnverified);
                }
                let request = authorize(
                    endpoint
                        .client
                        .post(endpoint.url("/v1/audio/transcriptions")),
                    authorization.as_ref(),
                );
                Ok(Box::new(stream::Stream::file(
                    request,
                    turn.model.clone(),
                    turn.operation_id,
                    &turn.profile.profile.limits,
                    wav,
                    language,
                    prompt.map(String::from),
                )?))
            }
        }
    }

    async fn observe(&self, profile: &ResolvedProfile) -> Inspection {
        use StageStatus::{Failed, Passed, Unknown};
        let mut report = CheckReport::default();
        let mut image_input = None;
        let mut evidence = Vec::new();
        if let Ok(endpoint) = self.endpoint(profile) {
            // Leave time for the caller to receive any stages that did complete.
            let budget = profile.profile.limits.startup * 3 / 4;
            let (health, catalog, version) = tokio::join!(
                timeout(budget, endpoint.health()),
                timeout(budget, async {
                    let authorization = self.authorization(endpoint.config).await?;
                    endpoint.catalog(authorization.as_ref()).await
                }),
                timeout(budget, endpoint.version()),
            );
            report.transport = match health {
                Ok(Ok(())) => Passed,
                Ok(Err(_)) => Failed,
                Err(_) => Unknown,
            };
            match catalog {
                Ok(Ok(catalog)) => {
                    report.authentication = Passed;
                    report.transport = Passed;
                    report.model = Failed;
                    if let Some(kind) = catalog
                        .get(&profile.profile.model)
                        .filter(|kind| is_chat(kind))
                    {
                        report.model = Passed;
                        image_input = match kind.as_deref() {
                            Some("vlm") => Some(true),
                            Some("llm") => Some(false),
                            _ => None,
                        }
                        .map(|supported| ImageDeclaration {
                            supported,
                            source: DeclarationSource::Model,
                        });
                    }
                }
                Ok(Err(Diagnostic::AuthenticationFailed | Diagnostic::CredentialUnavailable)) => {
                    report.authentication = Failed;
                }
                _ => {}
            }
            report.provider_version = version.ok().and_then(Result::ok);
            report.tools = match report.provider_version.as_deref() {
                Some(version) if qualifies(version, QUALIFIED_VERSION) => Passed,
                Some(_) => Failed,
                None => Unknown,
            };
            if let Some(version) = report.provider_version.as_deref()
                && report.tools == Passed
                && report.model == Passed
                && profile.profile.model == QUALIFIED_MODEL
            {
                // The server enforces the schema; the runtime still validates the reply.
                evidence.push(CapabilityEvidence::verified(
                    profile,
                    version,
                    Mode::OneShot,
                    &[Capability::StructuredOutput],
                ));
                if image_input.as_ref().is_some_and(|image| image.supported) {
                    evidence.extend(image_evidence(profile, version));
                }
            }
        }
        Inspection {
            checked: ConnectorCheck { report, evidence },
            image_input,
            reasoning: ModelReasoning::Unreported,
        }
    }
}

impl Connector for Omlx {
    fn id(&self) -> ConnectorId {
        ConnectorId::OmlxChat
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async move { self.observe(profile).await.checked })
    }

    fn inspect<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, Inspection> {
        Box::pin(self.observe(profile))
    }

    fn models<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(async move {
            let endpoint = self.endpoint(profile).map_err(Error::ModelListFailed)?;
            let authorization = self
                .authorization(endpoint.config)
                .await
                .map_err(Error::ModelListFailed)?;
            let catalog = endpoint
                .catalog(authorization.as_ref())
                .await
                .map_err(Error::ModelListFailed)?;
            Ok(catalog
                .into_iter()
                .filter(|(_, kind)| is_chat(kind))
                .map(|(model, _)| ModelInfo {
                    model,
                    display_name: None,
                    reasoning: ModelReasoning::Unreported,
                })
                .collect())
        })
    }

    fn open(&self, mut turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let limits = &turn.profile.profile.limits;
            if let Some(audio) = turn.audio.take() {
                return self.open_audio(&turn, audio).await;
            }
            // A warm-up has no chat body.
            let body = match turn.request.options {
                ProviderOptions::OmlxWarmup => None,
                _ => Some(chat_body(&turn, limits.request_bytes)?),
            };
            let endpoint = self.endpoint(&turn.profile)?;
            let authorization = self.authorization(endpoint.config).await?;
            let catalog = endpoint.catalog(authorization.as_ref()).await?;
            let Some(kind) = catalog.get(&turn.model).filter(|kind| is_chat(kind)) else {
                return Err(Diagnostic::ModelUnavailable);
            };
            // Recheck the qualified model just before dispatch.
            if (turn.shape.has_images()
                && (kind.as_deref() != Some("vlm")
                    || (!turn.profile.allow_unqualified_one_shot && turn.model != QUALIFIED_MODEL)))
                || (turn.shape.schema
                    && !turn.profile.allow_unqualified_one_shot
                    && turn.model != QUALIFIED_MODEL)
            {
                return Err(Diagnostic::CapabilityUnverified);
            }
            // This version's chat handler suppresses server-configured MCP tools
            // when the request explicitly sets tool_choice to none.
            let version = endpoint.version().await?;
            if !qualifies(&version, QUALIFIED_VERSION) {
                return Err(Diagnostic::ToolUnavailable);
            }
            let Some(body) = body else {
                let mut url = reqwest::Url::parse(&endpoint.config.endpoint)
                    .map_err(|_| Diagnostic::TransportFailed)?;
                url.path_segments_mut()
                    .map_err(|()| Diagnostic::TransportFailed)?
                    .extend(["v1", "models", turn.model.as_str(), "load"]);
                let request = authorize(endpoint.client.post(url), authorization.as_ref());
                return Ok(
                    Box::new(load::Load::new(request, turn.model, turn.operation_id))
                        as Box<dyn Exchange>,
                );
            };
            let request = authorize(
                endpoint.client.post(endpoint.url("/v1/chat/completions")),
                authorization.as_ref(),
            )
            .header(CONTENT_TYPE, "application/json")
            .body(body);
            Ok(Box::new(stream::Stream::chat(
                request,
                turn.model,
                turn.operation_id,
                limits,
                turn.shape.schema,
            )) as Box<dyn Exchange>)
        })
    }

    fn session(&self, _: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

struct Endpoint<'a> {
    client: &'a Client,
    config: &'a OmlxConfig,
}

impl Endpoint<'_> {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.config.endpoint)
    }

    async fn health(&self) -> Result<(), Diagnostic> {
        let mut reply = self
            .client
            .get(self.url("/health"))
            .send()
            .await
            .map_err(send_error)?;
        let status = reply.status();
        let body = control_json(&mut reply).await?;
        match (status, body["status"].as_str()) {
            (StatusCode::OK, Some("healthy"))
            | (StatusCode::SERVICE_UNAVAILABLE, Some("loading")) => Ok(()),
            _ => Err(Diagnostic::InvalidProtocol),
        }
    }

    async fn version(&self) -> Result<String, Diagnostic> {
        let mut reply = self
            .client
            .get(self.url("/openapi.json"))
            .send()
            .await
            .map_err(send_error)?;
        if reply.status() != StatusCode::OK {
            return Err(http_failure(reply.status()).1);
        }
        let schema = control_json(&mut reply).await?;
        let info = &schema["info"];
        if info["title"] != "oMLX API" {
            return Err(Diagnostic::InvalidProtocol);
        }
        info["version"]
            .as_str()
            .filter(|version| {
                !version.is_empty()
                    && version.len() <= 64
                    && version.bytes().all(|b| b.is_ascii_graphic())
            })
            .map(str::to_owned)
            .ok_or(Diagnostic::InvalidProtocol)
    }

    async fn catalog(
        &self,
        authorization: Option<&HeaderValue>,
    ) -> Result<BTreeMap<String, Option<String>>, Diagnostic> {
        let mut reply = authorize(self.client.get(self.url("/v1/models")), authorization)
            .send()
            .await
            .map_err(send_error)?;
        if reply.status() != StatusCode::OK {
            return Err(http_failure(reply.status()).1);
        }
        let body = control_json(&mut reply).await?;
        parse_catalog(&body)
    }
}

fn send_error(error: reqwest::Error) -> Diagnostic {
    if error.is_connect() {
        Diagnostic::ConnectionFailed
    } else {
        Diagnostic::TransportFailed
    }
}

fn http_failure(status: StatusCode) -> (FinalStatus, Diagnostic) {
    use FinalStatus::{Failed, Rejected};
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            (Rejected, Diagnostic::AuthenticationFailed)
        }
        StatusCode::TOO_MANY_REQUESTS => (Failed, Diagnostic::RateLimited),
        _ if status.is_client_error() => (Rejected, Diagnostic::HttpStatus(status.as_u16())),
        _ => (Failed, Diagnostic::HttpStatus(status.as_u16())),
    }
}

async fn control_json(reply: &mut reqwest::Response) -> Result<Value, Diagnostic> {
    http_json(reply, CONTROL_REPLY_BYTES)
        .await
        .map_err(|diagnostic| match diagnostic {
            Diagnostic::InvalidTerminal => Diagnostic::InvalidProtocol,
            other => other,
        })
}

fn parse_catalog(body: &Value) -> Result<BTreeMap<String, Option<String>>, Diagnostic> {
    if body["object"] != "list" {
        return Err(Diagnostic::InvalidProtocol);
    }
    let entries = body["data"].as_array().ok_or(Diagnostic::InvalidProtocol)?;
    let mut models = BTreeMap::new();
    for entry in entries {
        let id = entry["id"]
            .as_str()
            .filter(|id| valid_model_id(id))
            .ok_or(Diagnostic::InvalidProtocol)?;
        let kind = match &entry["model_type"] {
            Value::Null => None,
            Value::String(kind) => Some(kind.clone()),
            _ => return Err(Diagnostic::InvalidProtocol),
        };
        if models.insert(id.to_owned(), kind).is_some() {
            return Err(Diagnostic::InvalidProtocol);
        }
    }
    Ok(models)
}

fn is_chat(kind: &Option<String>) -> bool {
    !matches!(
        kind.as_deref(),
        Some(
            "embedding"
                | "reranker"
                | "decision"
                | "audio_stt"
                | "audio_tts"
                | "audio_sts"
                | "markitdown"
        )
    )
}

fn bearer(secret: &Secret) -> Result<HeaderValue, Diagnostic> {
    let mut header = HeaderValue::from_str(&format!("Bearer {}", secret.0))
        .map_err(|_| Diagnostic::CredentialUnavailable)?;
    header.set_sensitive(true);
    Ok(header)
}

fn authorize(request: RequestBuilder, authorization: Option<&HeaderValue>) -> RequestBuilder {
    match authorization {
        Some(value) => request.header(AUTHORIZATION, value.clone()),
        None => request,
    }
}

fn chat_body(turn: &Turn, limit: usize) -> Result<String, Diagnostic> {
    if turn.request.messages.len() > limit / 20 {
        return Err(Diagnostic::RequestLimit);
    }
    let messages = turn
        .request
        .messages
        .iter()
        .map(|message| {
            let role = match message.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            if message.parts.iter().all(|part| matches!(part, Part::Text(_))) {
                let mut content = String::new();
                for part in &message.parts {
                    if let Part::Text(text) = part {
                        content.push_str(text);
                    }
                }
                return Ok(json!({"role": role, "content": content}));
            }
            let content: Vec<_> = message
                .parts
                .iter()
                .map(|part| match part {
                    Part::Text(text) => json!({"type": "text", "text": text}),
                    Part::Image { media_type, bytes } => json!({
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:{media_type};base64,{}", crate::media::base64(bytes))
                        }
                    }),
                })
                .collect();
            Ok(json!({"role": role, "content": content}))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (enable_thinking, effort) = match &turn.request.options {
        ProviderOptions::Omlx(options) => {
            let effort = options.reasoning_effort;
            let enabled = effort != Some(OmlxReasoningEffort::Off)
                && options.enable_thinking.unwrap_or(effort.is_some());
            (enabled, effort)
        }
        _ => (false, None),
    };
    let mut body = json!({
        "model": turn.model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
        "tool_choice": "none",
        "enable_thinking": enable_thinking
    });
    if let Some(effort) = effort {
        body["reasoning_effort"] = json!(match (enable_thinking, effort) {
            (false, _) => "off",
            (true, OmlxReasoningEffort::Off) => "off",
            (true, OmlxReasoningEffort::Low) => "low",
            (true, OmlxReasoningEffort::High) => "high",
            (true, OmlxReasoningEffort::ExtraHigh) => "xhigh",
        });
    }
    if let ProviderOptions::Omlx(options) = &turn.request.options {
        let stop = (!options.stop.is_empty()).then_some(&options.stop);
        // For some models the server applies a budget to the answer when thinking is off.
        let thinking_budget = options.thinking_budget.filter(|_| enable_thinking);
        for (key, value) in [
            ("temperature", options.temperature.map(Value::from)),
            ("max_tokens", options.max_tokens.map(Value::from)),
            ("top_p", options.top_p.map(Value::from)),
            ("top_k", options.top_k.map(Value::from)),
            ("min_p", options.min_p.map(Value::from)),
            (
                "repetition_penalty",
                options.repetition_penalty.map(Value::from),
            ),
            (
                "presence_penalty",
                options.presence_penalty.map(Value::from),
            ),
            (
                "frequency_penalty",
                options.frequency_penalty.map(Value::from),
            ),
            ("seed", options.seed.map(Value::from)),
            ("thinking_budget", thinking_budget.map(Value::from)),
            ("stop", stop.map(|stop| json!(stop))),
        ] {
            if let Some(value) = value {
                body[key] = value;
            }
        }
    }
    if let OutputMode::JsonSchema(schema) = &turn.request.output {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "output", "strict": true, "schema": schema}
        });
    }
    let body = body.to_string();
    if body.len() > limit {
        return Err(Diagnostic::RequestLimit);
    }
    Ok(body)
}

pub(super) fn resolve_endpoint(config: &mut OmlxConfig) -> Result<(), Error> {
    use Error::InvalidProfile;
    let (scheme, rest) = config.endpoint.split_once("://").ok_or(InvalidProfile)?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if !scheme.eq_ignore_ascii_case("http")
        || authority.contains(['@', '?', '#', '/', '\\'])
        || authority
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(InvalidProfile);
    }
    let (host, port) = if let Some(ipv6) = authority.strip_prefix('[') {
        ipv6.split_once(']').ok_or(InvalidProfile)?
    } else {
        authority
            .find(':')
            .map_or((authority, ""), |index| authority.split_at(index))
    };
    let ip = host.parse::<IpAddr>().map_err(|_| InvalidProfile)?;
    if !ip.is_loopback()
        || ip.is_ipv6() != authority.starts_with('[')
        || (!port.is_empty()
            && !port.strip_prefix(':').is_some_and(|port| {
                !port.is_empty()
                    && port.bytes().all(|b| b.is_ascii_digit())
                    && port.parse::<u16>().is_ok_and(|port| port > 0)
            }))
    {
        return Err(InvalidProfile);
    }
    let url = reqwest::Url::parse(&config.endpoint).map_err(|_| InvalidProfile)?;
    config.endpoint = url.origin().ascii_serialization();
    Ok(())
}

/// One row per probed format, for one user message with text then an image.
fn image_evidence(profile: &ResolvedProfile, version: &str) -> Vec<CapabilityEvidence> {
    IMAGE_TYPES
        .into_iter()
        .map(|media_type| {
            let mut request = Request::text("");
            request.messages[0].parts.push(Part::Image {
                media_type: media_type.into(),
                bytes: Vec::new(),
            });
            CapabilityEvidence {
                shape: Some(TurnShape::new(&request, Mode::OneShot, false)),
                ..CapabilityEvidence::verified(
                    profile,
                    version,
                    Mode::OneShot,
                    &[Capability::ImageInput],
                )
            }
        })
        .collect()
}

fn valid_settings(options: &OmlxOptions) -> bool {
    options.max_tokens != Some(0)
        && options
            .temperature
            .is_none_or(|value| value.is_finite() && value >= 0.0)
        && options
            .top_p
            .is_none_or(|value| value > 0.0 && value <= 1.0)
        && options
            .min_p
            .is_none_or(|value| (0.0..=1.0).contains(&value))
        && options
            .repetition_penalty
            .is_none_or(|value| value.is_finite() && value > 0.0)
        && options.presence_penalty.is_none_or(f64::is_finite)
        && options.frequency_penalty.is_none_or(f64::is_finite)
        && !options.stop.iter().any(String::is_empty)
}

/// Rejects invalid generation settings, warm-ups with content, and image parts
/// whose container doesn't match a qualified format.
pub(super) fn validate_request(
    request: &Request,
    mut size: usize,
    limit: usize,
) -> Result<usize, Error> {
    if request.options == ProviderOptions::OmlxWarmup
        && (!request.messages.is_empty() || request.output != OutputMode::Text)
    {
        return Err(Error::InvalidRequest);
    }
    if let ProviderOptions::Omlx(options) = &request.options {
        if !valid_settings(options) {
            return Err(Error::InvalidRequest);
        }
        for stop in &options.stop {
            size = size
                .checked_add(stop.len())
                .filter(|&total| total <= limit)
                .ok_or(Error::InvalidRequest)?;
        }
    }
    let valid = |media_type: &str, bytes: &[u8]| match media_type {
        "image/png" => crate::media::is_png(media_type, bytes),
        "image/jpeg" => crate::media::is_jpeg(media_type, bytes),
        "image/webp" => crate::media::is_webp(media_type, bytes),
        "image/heif" => crate::media::is_heif(media_type, bytes),
        _ => false,
    };
    let all_valid = request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .all(|part| match part {
            Part::Text(_) => true,
            Part::Image { media_type, bytes } => valid(media_type, bytes),
        });
    if all_valid {
        Ok(size)
    } else {
        Err(Error::InvalidRequest)
    }
}

pub(super) fn restriction(shape: &TurnShape, report: &CheckReport) -> Option<Support> {
    if shape.in_session() {
        Some(Support::Unsupported(UnsupportedReason::NoConnectorPath))
    } else if report.model == StageStatus::Failed {
        Some(Support::Unsupported(UnsupportedReason::ModelUnavailable))
    } else if report.tools == StageStatus::Failed {
        Some(Support::Unsupported(UnsupportedReason::ProviderVersion))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
