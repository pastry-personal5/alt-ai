//! Non-streaming Ollama exchanges for approved cloud-disabled loopback servers.

use super::*;
use crate::{OllamaLocalOptions, OllamaWarmupOptions, Request};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// The first qualified version; later versions with the same major version also qualify.
const IMAGE_VERSION: &str = "0.40.3";
const IMAGE_MODEL: &str = "qwen3.6:35b-a3b";
pub(super) const JPEG_MODEL_DIGEST: &str =
    "0ce5ff81f9ffdf89dd8192ca7b5d34cefd8996a875b3aaaaafaf5c4813569eba";
pub(super) const JPEG_MODEL_REFRESHED_DIGEST: &str =
    "ea74e05c0c271485864cebc537b70e9af425b60ad29603063c46f81fec29a318";
const PROBE_BYTES: usize = 64 * 1024;

pub(super) fn client() -> Option<Client> {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .ok()
}

pub(in crate::connector) fn resolve_local_endpoint(endpoint: &mut String) -> Result<(), Error> {
    let (_, rest) = endpoint.split_once("://").ok_or(Error::InvalidProfile)?;
    let authority = rest.trim_end_matches('/');
    if authority.contains('/') {
        return Err(Error::InvalidProfile);
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split_once(']').ok_or(Error::InvalidProfile)?.0
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let ip = host.parse::<IpAddr>().map_err(|_| Error::InvalidProfile)?;
    if !ip.is_loopback() {
        return Err(Error::InvalidProfile);
    }
    let mut config = OllamaConfig {
        endpoint: endpoint.clone(),
        credential: None,
    };
    super::resolve_endpoint(&mut config)?;
    let url = reqwest::Url::parse(&config.endpoint).map_err(|_| Error::InvalidProfile)?;
    if url.path() != "/" || url.port() == Some(0) {
        return Err(Error::InvalidProfile);
    }
    *endpoint = config.endpoint;
    Ok(())
}

pub(in crate::connector) fn validate_local_request(request: &Request) -> Result<(), Error> {
    if request.output != OutputMode::Text {
        return Err(Error::InvalidRequest);
    }
    match request.options {
        ProviderOptions::OllamaWarmup(OllamaWarmupOptions { num_ctx, .. })
            if request.messages.is_empty() && num_ctx != 0 =>
        {
            return Ok(());
        }
        ProviderOptions::OllamaLocal(OllamaLocalOptions {
            num_ctx,
            prediction_limit,
            temperature,
            ..
        }) if !request.messages.is_empty()
            && num_ctx != 0
            && prediction_limit != 0
            && temperature.is_finite()
            && temperature >= 0.0 => {}
        _ => return Err(Error::InvalidRequest),
    }
    let has_images = request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, Part::Image { .. }));
    if has_images && local_image(request).is_none() {
        return Err(Error::InvalidRequest);
    }
    Ok(())
}

fn local_image(request: &Request) -> Option<(&str, &[u8])> {
    let [message] = request.messages.as_slice() else {
        return None;
    };
    let [Part::Text(_), Part::Image { media_type, bytes }] = message.parts.as_slice() else {
        return None;
    };
    let valid = match media_type.as_str() {
        "image/jpeg" => crate::media::is_jpeg(media_type, bytes),
        "image/png" => crate::media::is_png(media_type, bytes),
        "image/webp" => crate::media::is_webp(media_type, bytes),
        _ => false,
    };
    (message.role == Role::User && valid).then_some((media_type, bytes))
}

fn model_base(model: &str) -> Option<&str> {
    fn has_source_suffix(model: &str) -> bool {
        model.rsplit_once(':').is_some_and(|(_, suffix)| {
            let suffix = suffix.trim().to_ascii_lowercase();
            matches!(suffix.as_str(), "local" | "cloud")
                || (!suffix.contains('/') && suffix.ends_with("-cloud"))
        })
    }
    let model = model.trim();
    let base = model
        .rsplit_once(':')
        .filter(|(_, suffix)| suffix.trim().eq_ignore_ascii_case("local"))
        .map_or(model, |(base, _)| base);
    (!base.trim().is_empty() && !has_source_suffix(base)).then_some(base)
}

fn verified_model(reply: &str, base: &str) -> bool {
    let reply = reply.strip_suffix(":local").unwrap_or(reply);
    reply == base
        || (!base.rsplit('/').next().unwrap_or(base).contains(':')
            && reply.strip_suffix(":latest") == Some(base))
}

struct LocalEndpoint<'a> {
    client: &'a Client,
    base: &'a str,
}

impl<'a> LocalEndpoint<'a> {
    fn new(client: Option<&'a Client>, profile: &'a ResolvedProfile) -> Result<Self, Diagnostic> {
        let ConnectorConfig::OllamaLocal { endpoint } = &profile.profile.config else {
            unreachable!("local Ollama was selected");
        };
        Ok(Self {
            client: client.ok_or(Diagnostic::TransportFailed)?,
            base: endpoint,
        })
    }

    fn request(&self, route: &str, body: Option<String>) -> RequestBuilder {
        let url = format!("{}/api/{route}", self.base);
        if let Some(body) = body {
            self.client
                .post(url)
                .header(CONTENT_TYPE, "application/json")
                .body(body)
        } else {
            self.client.get(url)
        }
    }

    async fn version(&self) -> Result<String, Diagnostic> {
        let (reply, _) = response_json(self.request("version", None), PROBE_BYTES, None).await?;
        validate_local_fields(&reply)?;
        reply
            .get("version")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or(Diagnostic::InvalidProtocol)
    }

    async fn show(&self, model: &str) -> Result<Value, Diagnostic> {
        let body = json!({"model": format!("{model}:local")}).to_string();
        let (reply, _) =
            response_json(self.request("show", Some(body)), PROBE_BYTES, Some(model)).await?;
        validate_local_fields(&reply)?;
        Ok(reply)
    }

    async fn qualified_image_types(
        &self,
        version: &str,
        model: &str,
        show: &Value,
        allow_unqualified: bool,
    ) -> Result<&'static [&'static str], Diagnostic> {
        if reports_vision(show) != Some(true) {
            return Err(Diagnostic::CapabilityUnverified);
        }
        if !allow_unqualified
            && (!crate::connector::cli::qualifies(version, IMAGE_VERSION) || model != IMAGE_MODEL)
        {
            return Err(Diagnostic::CapabilityUnverified);
        }
        let (tags, _) = response_json(self.request("tags", None), PROBE_BYTES, None).await?;
        validate_local_fields(&tags)?;
        let digest = tags
            .get("models")
            .and_then(Value::as_array)
            .and_then(|models| {
                let mut matching = models.iter().filter(|entry| {
                    entry["model"].as_str().is_some_and(|name| {
                        if allow_unqualified {
                            verified_model(name, model)
                        } else {
                            name == model
                        }
                    })
                });
                let entry = matching.next()?;
                (matching.next().is_none()).then_some(entry["digest"].as_str()?)
            });
        match digest {
            Some(JPEG_MODEL_DIGEST | JPEG_MODEL_REFRESHED_DIGEST) => {
                Ok(&["image/jpeg", "image/png", "image/webp"])
            }
            Some(digest) if allow_unqualified && !digest.is_empty() => {
                Ok(&["image/jpeg", "image/png", "image/webp"])
            }
            _ => Err(Diagnostic::CapabilityUnverified),
        }
    }
}

pub(super) async fn observe(
    client: Option<&Client>,
    profile: &ResolvedProfile,
    budget: Duration,
) -> Inspection {
    let mut report = CheckReport {
        tools: StageStatus::Inapplicable,
        authentication: StageStatus::Inapplicable,
        ..CheckReport::default()
    };
    let mut evidence = Vec::new();
    let mut probe = ModelProbe::default();
    let result = timeout(budget, async {
        let model = model_base(&profile.profile.model).ok_or(Diagnostic::ModelMismatch)?;
        let endpoint = LocalEndpoint::new(client, profile)?;
        let version = endpoint.version().await?;
        report.transport = StageStatus::Passed;
        report.provider_version = Some(version.clone());
        let show = endpoint.show(model).await?;
        report.model = StageStatus::Passed;
        probe.vision = reports_vision(&show);
        if let Ok(formats) = endpoint
            .qualified_image_types(&version, model, &show, false)
            .await
        {
            for &media_type in formats {
                let mut row = CapabilityEvidence::verified(
                    profile,
                    &version,
                    Mode::OneShot,
                    &[Capability::ImageInput],
                );
                let mut request = Request::text("");
                request.messages[0].parts.push(Part::Image {
                    media_type: media_type.into(),
                    bytes: Vec::new(),
                });
                row.shape = Some(TurnShape::new(&request, Mode::OneShot, false));
                evidence.push(row);
            }
        }
        Ok(())
    })
    .await;
    match result {
        Ok(Err(Diagnostic::ModelUnavailable)) => report.model = StageStatus::Failed,
        Ok(Err(_)) if report.transport != StageStatus::Passed => {
            report.transport = StageStatus::Failed;
        }
        _ => {}
    }
    Inspection {
        checked: ConnectorCheck { report, evidence },
        image_input: probe.image_input(),
        reasoning: ModelReasoning::Unreported,
    }
}

pub(super) async fn open(
    client: Option<&Client>,
    turn: Turn,
) -> Result<Box<dyn Exchange>, Diagnostic> {
    let endpoint = LocalEndpoint::new(client, &turn.profile)?;
    let model = model_base(&turn.model).ok_or(Diagnostic::ModelMismatch)?;
    let limits = &turn.profile.profile.limits;
    let preview = local_image(&turn.request);
    if preview.is_none() && turn.shape.features().contains(&Capability::ImageInput) {
        return Err(Diagnostic::CapabilityUnverified);
    }
    let warming = matches!(turn.request.options, ProviderOptions::OllamaWarmup(_));
    let body = local_body(&turn, model, preview.map(|(_, bytes)| bytes));
    if body.len() > limits.request_bytes {
        return Err(Diagnostic::RequestLimit);
    }
    let version = endpoint.version().await?;
    let effort = match &turn.request.options {
        ProviderOptions::OllamaLocal(options) => options.reasoning_effort.as_ref(),
        _ => None,
    };
    if warming || preview.is_some() || effort.is_some() {
        let show = endpoint.show(model).await?;
        if let Some(effort) = effort {
            verify_thinking(thinking_values(&show), effort)?;
        }
        if let Some((media_type, _)) = preview
            && !endpoint
                .qualified_image_types(
                    &version,
                    model,
                    &show,
                    turn.profile.allow_unqualified_one_shot,
                )
                .await?
                .contains(&media_type)
        {
            return Err(Diagnostic::CapabilityUnverified);
        }
    }
    let qualified_image = preview.is_some();
    let request = endpoint.request("chat", Some(body));
    let model = model.to_owned();
    let operation_id = turn.operation_id;
    let reply_limit = limits.record_bytes.min(limits.wire_bytes);
    let record_is_tighter = limits.record_bytes < limits.wire_bytes;
    let response = Box::pin(async move {
        // The whole JSON response is one record. Control probes have only a wire limit.
        let (reply, bytes) = response_json(request, reply_limit, Some(&model))
            .await
            .map_err(|error| match error {
                Diagnostic::WireLimit if record_is_tighter => Diagnostic::RecordLimit,
                other => other,
            })?;
        let mut events = parse_chat(&reply, &model, operation_id, warming, qualified_image)?;
        events.front_mut().expect("chat emits a terminal").bytes = bytes;
        Ok(events)
    });
    Ok(Box::new(LocalExchange {
        response: Some(response),
        events: VecDeque::new(),
    }))
}

pub(super) fn local_body(turn: &Turn, model: &str, preview: Option<&[u8]>) -> String {
    let mut messages: Vec<_> = turn
        .request
        .messages
        .iter()
        .map(|message| {
            let role = match message.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            let content: String = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    Part::Text(text) => Some(text.as_str()),
                    Part::Image { .. } => None,
                })
                .collect();
            json!({"role": role, "content": content})
        })
        .collect();
    if let Some(preview) = preview {
        messages[0]["images"] = json!([crate::media::base64(preview)]);
    }
    match &turn.request.options {
        ProviderOptions::OllamaWarmup(OllamaWarmupOptions { num_ctx, keep_alive }) => json!({
            "model": format!("{model}:local"), "messages": messages, "stream": false,
            "options": {"num_ctx": num_ctx}, "keep_alive": keep_alive,
        }),
        ProviderOptions::OllamaLocal(OllamaLocalOptions { num_ctx, keep_alive, think, reasoning_effort, prediction_limit, temperature }) => json!({
            "model": format!("{model}:local"), "messages": messages, "stream": false,
            "options": {"num_ctx": num_ctx, "num_predict": prediction_limit, "temperature": temperature},
            "keep_alive": keep_alive, "think": reasoning_effort.as_ref().map_or_else(|| json!(think), thinking_value),
        }),
        _ => unreachable!("validated local Ollama request"),
    }.to_string()
}

async fn response_json(
    request: RequestBuilder,
    limit: usize,
    model: Option<&str>,
) -> Result<(Value, usize), Diagnostic> {
    let mut response = request.send().await.map_err(|error| {
        if error.is_connect() {
            Diagnostic::ConnectionFailed
        } else {
            Diagnostic::InvalidProtocol
        }
    })?;
    let status = response.status();
    if !status.is_success() && status != StatusCode::NOT_FOUND {
        return Err(Diagnostic::HttpStatus(status.as_u16()));
    }
    let reply = async {
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return Err(Diagnostic::WireLimit);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| Diagnostic::ReplyInterrupted(status.as_u16()))?
        {
            if chunk.len() > limit - bytes.len() {
                return Err(Diagnostic::WireLimit);
            }
            bytes.extend_from_slice(&chunk);
        }
        let json: Value =
            serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
        if !json.is_object() {
            return Err(Diagnostic::InvalidTerminal);
        }
        Ok((json, bytes.len()))
    }
    .await;
    if status == StatusCode::NOT_FOUND {
        if model.is_some_and(|expected| {
            reply
                .as_ref()
                .is_ok_and(|(json, _)| missing_model(json, expected))
        }) {
            return Err(Diagnostic::ModelUnavailable);
        }
        return Err(Diagnostic::HttpStatus(404));
    }
    reply
}

fn missing_model(reply: &Value, expected: &str) -> bool {
    reply
        .get("error")
        .and_then(Value::as_str)
        .and_then(|text| text.strip_prefix("model '"))
        .and_then(|text| {
            text.strip_suffix("' not found")
                .or_else(|| text.strip_suffix("' not found, try pulling it first"))
        })
        .is_some_and(|name| verified_model(name, expected))
}

fn validate_local_fields(reply: &Value) -> Result<(), Diagnostic> {
    if ["remote_model", "remote_host"]
        .iter()
        .any(|key| !matches!(&reply[*key], Value::Null) && reply[*key].as_str() != Some(""))
    {
        return Err(Diagnostic::RemoteModel);
    }
    if reply.get("error").is_some() {
        return Err(Diagnostic::ProviderReplyError);
    }
    Ok(())
}

fn parse_chat(
    reply: &Value,
    model: &str,
    operation_id: u64,
    warming: bool,
    qualified_image: bool,
) -> Result<VecDeque<ConnectorEvent>, Diagnostic> {
    validate_local_fields(reply)?;
    validate_reply_message(&reply["message"])?;
    if reply["done"].as_bool() != Some(true) {
        return Err(Diagnostic::InvalidTerminal);
    }
    let effective = reply["model"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .ok_or(Diagnostic::ModelMismatch)?;
    let model_matches = verified_model(effective, model);
    if !model_matches && !qualified_image {
        return Err(Diagnostic::ModelMismatch);
    }
    let mut events = VecDeque::new();
    let mut emit = |kind| events.push_back(ConnectorEvent { kind, bytes: 0 });
    emit(ConnectorEventKind::Accepted);
    let reason = field(&reply["done_reason"], Value::as_str)?;
    let status = match (warming, reason) {
        (true, Some("load")) | (false, None | Some("stop")) => FinalStatus::Completed,
        (false, Some("length")) => FinalStatus::Incomplete,
        _ => return Err(Diagnostic::InvalidTerminal),
    };
    if !warming && model_matches {
        let text = field(&reply["message"]["content"], Value::as_str)?;
        if status == FinalStatus::Completed && text.is_none() {
            return Err(Diagnostic::InvalidTerminal);
        }
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            emit(ConnectorEventKind::Text(text.to_owned()));
        }
    }
    let usage = Usage {
        input_tokens: reply["prompt_eval_count"].as_u64(),
        output_tokens: reply["eval_count"].as_u64(),
    };
    if usage != Usage::default() {
        emit(ConnectorEventKind::Usage(usage));
    }
    let duration = |name: &str| reply[name].as_u64().map(Duration::from_nanos);
    let timings = ProviderTimings {
        total: duration("total_duration"),
        model_load: duration("load_duration"),
        prompt_evaluation: duration("prompt_eval_duration"),
        generation: duration("eval_duration"),
    };
    if timings != ProviderTimings::default() {
        emit(ConnectorEventKind::ProviderTimings(timings));
    }
    emit(ConnectorEventKind::Terminal {
        operation_id,
        status,
        effective_model: Some(effective.to_owned()),
        diagnostic: (!model_matches).then_some(Diagnostic::ModelMismatch),
    });
    Ok(events)
}

type ResponseEvents = Task<'static, Result<VecDeque<ConnectorEvent>, Diagnostic>>;

struct LocalExchange {
    response: Option<ResponseEvents>,
    events: VecDeque<ConnectorEvent>,
}

impl Exchange for LocalExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            if let Some(response) = &mut self.response {
                let result = response.await;
                self.response = None;
                self.events = result?;
            }
            Ok(self.events.pop_front())
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async { self.response = None })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async {
            self.response = None;
            self.events.clear();
            true
        })
    }
}
