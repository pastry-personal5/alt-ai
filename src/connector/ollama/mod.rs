use crate::{
    Capability, CapabilityStatus, CheckReport, ConnectorConfig, ConnectorId, CredentialResolver,
    DeclarationSource, Diagnostic, Error, FinalStatus, ImageDeclaration, ModelInfo, ModelReasoning,
    OllamaConfig, OllamaOptions, OllamaReasoningEffort, OutputMode, Part, ProviderOptions,
    ProviderTimings, Role, StageStatus, UnsupportedReason, Usage,
    connector::{
        Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, Inspection,
        SessionSetup, Task, Turn,
    },
    profile::ResolvedProfile,
    runtime::{CapabilityEvidence, Mode, TurnShape},
    transport::{WireRecordDecoder, http_json},
};
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue},
};
use serde_json::{Value, json};
use std::{collections::VecDeque, net::IpAddr, sync::Arc, time::Duration};
use tokio::time::timeout;

mod local;

/// The first qualified version; later versions with the same major version also qualify.
const QUALIFIED_VERSION: &str = "0.40.3";

pub(super) use local::{resolve_local_endpoint, validate_local_request};

pub(crate) struct Ollama {
    client: Option<Client>,
    local_client: Option<Client>,
    resolver: Option<Arc<dyn CredentialResolver>>,
    #[cfg(test)]
    reference_endpoint: Option<String>,
}

impl Ollama {
    pub(crate) fn new(resolver: Option<Arc<dyn CredentialResolver>>) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .build()
                .ok(),
            local_client: local::client(),
            resolver,
            #[cfg(test)]
            reference_endpoint: None,
        }
    }

    fn reference_profile(&self, profile: &ResolvedProfile, version: &str, model: &str) -> bool {
        let endpoint = "http://127.0.0.1:8186";
        #[cfg(test)]
        let endpoint = self.reference_endpoint.as_deref().unwrap_or(endpoint);
        crate::connector::cli::qualifies(version, QUALIFIED_VERSION)
            && model == "qwen3.6:35b-a3b"
            && matches!(&profile.profile.config, ConnectorConfig::Ollama(config)
                if config.endpoint == endpoint && config.credential.is_none())
    }

    async fn endpoint<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Result<Endpoint<'a>, Diagnostic> {
        let ConnectorConfig::Ollama(config) = &profile.profile.config else {
            unreachable!("runtime selected the Ollama connector");
        };
        let client = self.client.as_ref().ok_or(Diagnostic::TransportFailed)?;
        let authorization = if let Some(reference) = &config.credential {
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
            let mut header =
                HeaderValue::from_str(&format!("Bearer {}", secret.0)).map_err(|_| unavailable)?;
            header.set_sensitive(true);
            Some(header)
        } else {
            None
        };
        Ok(Endpoint {
            client,
            base: &config.endpoint,
            authorization,
            wire_limit: profile.profile.limits.wire_bytes,
        })
    }

    /// Reads the version and the selected model's metadata within the budget.
    async fn observe(&self, profile: &ResolvedProfile, budget: Duration) -> Inspection {
        let config = match &profile.profile.config {
            ConnectorConfig::Ollama(config) => config,
            _ => return local::observe(self.local_client.as_ref(), profile, budget).await,
        };
        let mut report = CheckReport {
            tools: StageStatus::Inapplicable,
            authentication: if config.credential.is_some() {
                StageStatus::Unknown
            } else {
                StageStatus::Inapplicable
            },
            ..CheckReport::default()
        };
        let mut probe = ModelProbe::default();
        let result = timeout(budget, async {
            let endpoint = self.endpoint(profile).await?;
            report.provider_version = Some(endpoint.version().await?);
            report.transport = StageStatus::Passed;
            probe = endpoint.probe_model(&profile.profile.model).await;
            Ok(())
        })
        .await;
        match result {
            Ok(Err(Diagnostic::CredentialUnavailable | Diagnostic::AuthenticationFailed)) => {
                report.authentication = StageStatus::Failed;
            }
            Ok(Err(Diagnostic::RateLimited)) | Ok(Ok(())) | Err(_) => {}
            Ok(Err(_)) => report.transport = StageStatus::Failed,
        }
        report.model = probe.status;
        if probe.auth_failed {
            report.authentication = StageStatus::Failed;
        }
        let evidence = match &report.provider_version {
            Some(version) => self.evidence(profile, version, &probe),
            None => Vec::new(),
        };
        Inspection {
            checked: ConnectorCheck { report, evidence },
            image_input: probe.image_input(),
            reasoning: ModelReasoning::Unreported,
        }
    }

    fn evidence(
        &self,
        profile: &ResolvedProfile,
        version: &str,
        probe: &ModelProbe,
    ) -> Vec<CapabilityEvidence> {
        let row = |status, capability| CapabilityEvidence {
            status,
            ..CapabilityEvidence::verified(profile, version, Mode::OneShot, &[capability])
        };
        let mut evidence = vec![
            row(CapabilityStatus::Unsupported, Capability::NativeSession),
            row(CapabilityStatus::Unsupported, Capability::Compaction),
        ];
        if probe.status == StageStatus::Passed
            && self.reference_profile(profile, version, &profile.profile.model)
        {
            if probe.vision == Some(true) {
                evidence.push(row(CapabilityStatus::Verified, Capability::ImageInput));
            }
            evidence.push(row(
                CapabilityStatus::Unsupported,
                Capability::StructuredOutput,
            ));
        }
        evidence
    }
}

struct Endpoint<'a> {
    client: &'a Client,
    base: &'a str,
    authorization: Option<HeaderValue>,
    wire_limit: usize,
}

#[derive(Default)]
struct ModelProbe {
    status: StageStatus,
    auth_failed: bool,
    /// Absent when the server lists no capabilities.
    vision: Option<bool>,
    thinking: Option<Vec<Value>>,
}

impl ModelProbe {
    fn image_input(&self) -> Option<ImageDeclaration> {
        self.vision.map(|supported| ImageDeclaration {
            supported,
            source: DeclarationSource::Model,
        })
    }
}

fn reports_vision(show: &Value) -> Option<bool> {
    show["capabilities"]
        .as_array()
        .map(|items| items.iter().any(|item| item == "vision"))
}

fn thinking_values(show: &Value) -> Option<&Vec<Value>> {
    show["thinking"]["values"].as_array()
}

fn thinking_value(effort: &OllamaReasoningEffort) -> Value {
    match effort {
        OllamaReasoningEffort::Off => json!(false),
        OllamaReasoningEffort::On => json!(true),
        OllamaReasoningEffort::Level(level) => json!(level),
    }
}

fn verify_thinking(
    values: Option<&Vec<Value>>,
    effort: &OllamaReasoningEffort,
) -> Result<(), Diagnostic> {
    if values.is_some_and(|values| values.contains(&thinking_value(effort))) {
        Ok(())
    } else {
        Err(Diagnostic::CapabilityUnverified)
    }
}

impl Endpoint<'_> {
    fn request(&self, method: reqwest::Method, route: &str) -> RequestBuilder {
        let request = self
            .client
            .request(method, format!("{}/api/{route}", self.base));
        match &self.authorization {
            Some(value) => request.header(AUTHORIZATION, value.clone()),
            None => request,
        }
    }

    fn post(&self, route: &str, body: String) -> RequestBuilder {
        self.request(reqwest::Method::POST, route)
            .header(CONTENT_TYPE, "application/json")
            .body(body)
    }

    async fn probe_model(&self, model: &str) -> ModelProbe {
        let mut probe = ModelProbe::default();
        let Ok(mut response) = self
            .post("show", json!({"model":model}).to_string())
            .send()
            .await
        else {
            return probe;
        };
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => probe.auth_failed = true,
            StatusCode::OK => {
                if let Ok(body) = http_json(&mut response, self.wire_limit).await
                    && body.is_object()
                    && body.get("error").is_none()
                {
                    probe.status = StageStatus::Passed;
                    probe.vision = reports_vision(&body);
                    probe.thinking = thinking_values(&body).cloned();
                }
            }
            StatusCode::NOT_FOUND if has_model_error(&mut response, self.wire_limit).await => {
                probe.status = StageStatus::Failed;
            }
            _ => {}
        }
        probe
    }

    async fn version(&self) -> Result<String, Diagnostic> {
        let mut response = self
            .request(reqwest::Method::GET, "version")
            .send()
            .await
            .map_err(|_| Diagnostic::TransportFailed)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(Diagnostic::AuthenticationFailed)
            }
            StatusCode::TOO_MANY_REQUESTS => Err(Diagnostic::RateLimited),
            StatusCode::OK => http_json(&mut response, self.wire_limit)
                .await
                .ok()
                .filter(|body| body.get("error").is_none())
                .and_then(|body| {
                    body.get("version")?
                        .as_str()
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned)
                })
                .ok_or(Diagnostic::TransportFailed),
            _ => Err(Diagnostic::TransportFailed),
        }
    }
}

fn image_input(request: &crate::Request) -> Result<Option<&[u8]>, Diagnostic> {
    let images = request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, Part::Image { .. }));
    if !images {
        return Ok(None);
    }
    // Native chat groups images by message and has no interleaved part representation.
    let [message] = request.messages.as_slice() else {
        return Err(Diagnostic::CapabilityUnverified);
    };
    if let Some((Part::Image { media_type, bytes }, prefix)) = message.parts.split_last()
        && message.role == Role::User
        && !prefix.is_empty()
        && prefix.iter().all(|part| matches!(part, Part::Text(_)))
        && (crate::media::is_png(media_type, bytes) || crate::media::is_webp(media_type, bytes))
    {
        Ok(Some(bytes))
    } else {
        Err(Diagnostic::CapabilityUnverified)
    }
}

pub(super) fn validate_chat_request(request: &crate::Request) -> Result<(), Error> {
    image_input(request)
        .map(|_| ())
        .map_err(|_| Error::InvalidRequest)
}

pub(super) fn restriction(shape: &TurnShape) -> Option<UnsupportedReason> {
    (shape.in_session() || shape.schema).then_some(UnsupportedReason::NoConnectorPath)
}

pub(super) fn local_restriction(shape: &TurnShape) -> Option<UnsupportedReason> {
    shape
        .in_session()
        .then_some(UnsupportedReason::NoConnectorPath)
}

impl Connector for Ollama {
    fn id(&self) -> ConnectorId {
        ConnectorId::OllamaChat
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            if matches!(
                turn.profile.profile.config,
                ConnectorConfig::OllamaLocal { .. }
            ) {
                return local::open(self.local_client.as_ref(), turn).await;
            }
            let image = image_input(&turn.request)?;
            let body = chat_body(&turn, image)?;
            let endpoint = self.endpoint(&turn.profile).await?;
            let version = endpoint.version().await?;
            let limits = &turn.profile.profile.limits;
            let has_image = image.is_some();
            if has_image
                && !turn.profile.allow_unqualified_one_shot
                && !self.reference_profile(&turn.profile, &version, &turn.model)
            {
                return Err(Diagnostic::CapabilityUnverified);
            }
            let effort = match &turn.request.options {
                ProviderOptions::Ollama(options) => options.reasoning_effort.as_ref(),
                _ => None,
            };
            if has_image || effort.is_some() {
                let probe = endpoint.probe_model(&turn.model).await;
                if has_image && probe.vision != Some(true) {
                    return Err(Diagnostic::CapabilityUnverified);
                }
                if let Some(effort) = effort {
                    verify_thinking(probe.thinking.as_ref(), effort)?;
                }
            }
            Ok(Box::new(OllamaExchange {
                state: ChatState::Ready(endpoint.post("chat", body)),
                required_model: has_image.then_some(turn.model),
                reported_model: None,
                model_unverified: false,
                operation_id: turn.operation_id,
                error_body_limit: limits.record_bytes.min(limits.wire_bytes),
                decoder: WireRecordDecoder::new(limits.record_bytes, limits.wire_bytes),
                pending_bytes: Vec::new(),
                offset: 0,
                records: VecDeque::new(),
                terminal: false,
                stopping: false,
            }) as Box<dyn Exchange>)
        })
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async move { self.observe(profile, Duration::MAX).await.checked })
    }

    fn inspect<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, Inspection> {
        // Stop before the caller's deadline so completed stages are kept.
        Box::pin(self.observe(profile, profile.profile.limits.startup * 3 / 4))
    }

    fn session(&self, _: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }

    // Local-only profiles take no model override, so they don't list.
    fn models<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(async move {
            if !matches!(profile.profile.config, ConnectorConfig::Ollama(_)) {
                return Err(Error::ModelListUnavailable);
            }
            let endpoint = self
                .endpoint(profile)
                .await
                .map_err(|_| Error::ModelListUnavailable)?;
            let mut response = endpoint
                .request(reqwest::Method::GET, "tags")
                .send()
                .await
                .map_err(|_| Error::ModelListUnavailable)?;
            if response.status() != StatusCode::OK {
                return Err(Error::ModelListUnavailable);
            }
            let tags = http_json(&mut response, endpoint.wire_limit)
                .await
                .map_err(|_| Error::ModelListUnavailable)?;
            let entries = tags["models"]
                .as_array()
                .ok_or(Error::ModelListUnavailable)?;
            Ok(entries
                .iter()
                .filter_map(|entry| entry["model"].as_str().or_else(|| entry["name"].as_str()))
                .filter(|model| !model.is_empty())
                .map(|model| ModelInfo {
                    model: model.to_owned(),
                    display_name: None,
                    reasoning: ModelReasoning::Unreported,
                })
                .collect())
        })
    }
}

async fn has_model_error(response: &mut Response, limit: usize) -> bool {
    http_json(response, limit)
        .await
        .is_ok_and(|body| body.get("error").is_some_and(Value::is_string))
}

fn chat_body(turn: &Turn, image: Option<&[u8]>) -> Result<String, Diagnostic> {
    if restriction(&turn.shape).is_some() {
        return Err(Diagnostic::TransportFailed);
    }
    let mut messages = Vec::with_capacity(turn.request.messages.len());
    for message in &turn.request.messages {
        let mut content = String::new();
        for part in &message.parts {
            match part {
                Part::Text(text) => content.push_str(text),
                Part::Image { .. } => {} // Validated by image_input before encoding.
            }
        }
        let role = match message.role {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        messages.push(json!({ "role": role, "content": content }));
    }
    let mut body = json!({ "model": turn.model, "messages": messages, "stream": true });
    if let ProviderOptions::Ollama(OllamaOptions {
        think,
        prediction_limit,
        reasoning_effort,
        ..
    }) = &turn.request.options
    {
        if let Some(effort) = reasoning_effort {
            body["think"] = thinking_value(effort);
        } else if let Some(think) = think {
            body["think"] = json!(think);
        }
        if let Some(limit) = prediction_limit {
            body["options"] = json!({ "num_predict": limit });
        }
    }
    if let Some(bytes) = image {
        body["messages"][0]["images"] = json!([crate::media::base64(bytes)]);
    }
    let body = body.to_string();
    if body.len() > turn.profile.profile.limits.request_bytes {
        return Err(Diagnostic::RequestLimit);
    }
    Ok(body)
}

enum ChatState {
    Ready(RequestBuilder),
    Sending(Task<'static, reqwest::Result<Response>>),
    Streaming(Response),
    NotFound(Task<'static, bool>),
    Closed,
}

struct OllamaExchange {
    state: ChatState,
    required_model: Option<String>,
    reported_model: Option<String>,
    model_unverified: bool,
    operation_id: u64,
    error_body_limit: usize,
    decoder: WireRecordDecoder,
    pending_bytes: Vec<u8>,
    offset: usize,
    records: VecDeque<Result<ConnectorEvent, Diagnostic>>,
    terminal: bool,
    stopping: bool,
}

impl OllamaExchange {
    fn terminal(
        &self,
        status: FinalStatus,
        diagnostic: Option<Diagnostic>,
        model: Option<String>,
    ) -> ConnectorEventKind {
        ConnectorEventKind::Terminal {
            operation_id: self.operation_id,
            status,
            effective_model: model,
            diagnostic,
        }
    }

    fn response(&mut self, mut response: Response) -> Option<ConnectorEventKind> {
        let (status, diagnostic) = match response.status() {
            StatusCode::OK => {
                self.state = ChatState::Streaming(response);
                return Some(ConnectorEventKind::Accepted);
            }
            StatusCode::NOT_FOUND => {
                let limit = self.error_body_limit;
                self.state = ChatState::NotFound(Box::pin(async move {
                    has_model_error(&mut response, limit).await
                }));
                return None;
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => (
                FinalStatus::Rejected,
                Some(Diagnostic::AuthenticationFailed),
            ),
            StatusCode::TOO_MANY_REQUESTS => (FinalStatus::Failed, Some(Diagnostic::RateLimited)),
            _ => (FinalStatus::Failed, None),
        };
        self.state = ChatState::Closed;
        Some(self.terminal(status, diagnostic, None))
    }

    fn decode(&mut self, bytes: &[u8]) -> Result<(), Diagnostic> {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        let frame: Value =
            serde_json::from_slice(bytes).map_err(|_| Diagnostic::InvalidTerminal)?;
        frame.as_object().ok_or(Diagnostic::InvalidTerminal)?;
        let mut records = Vec::new();
        if present(&frame["error"]).is_some() {
            records.push(self.terminal(
                FinalStatus::Failed,
                None,
                frame["model"].as_str().map(str::to_owned),
            ));
        } else {
            let message = &frame["message"];
            validate_reply_message(message)?;
            let model = field(&frame["model"], Value::as_str)?;
            let reason = field(&frame["done_reason"], Value::as_str)?;
            let done = field(&frame["done"], Value::as_bool)?.unwrap_or(false);
            // The terminal record carries the model of a final frame.
            if !done
                && let Some(observed) =
                    model.filter(|id| self.reported_model.as_deref() != Some(*id))
            {
                self.reported_model = Some(observed.to_owned());
                records.push(ConnectorEventKind::Model(observed.to_owned()));
            }
            if let Some(expected) = self.required_model.as_deref() {
                self.model_unverified |= (done || model.is_some()) && model != Some(expected);
            }
            let thinking = field(&message["thinking"], Value::as_str)?;
            let text = field(&message["content"], Value::as_str)?;
            let input_tokens = field(&frame["prompt_eval_count"], Value::as_u64)?;
            let output_tokens = field(&frame["eval_count"], Value::as_u64)?;
            if thinking.is_some_and(|thinking| !thinking.is_empty()) {
                records.push(ConnectorEventKind::Progress);
            }
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                records.push(ConnectorEventKind::Text(text.to_owned()));
            }
            if input_tokens.is_some() || output_tokens.is_some() {
                records.push(ConnectorEventKind::Usage(Usage {
                    input_tokens,
                    output_tokens,
                }));
            }
            if done {
                let status = match reason {
                    Some("stop") => FinalStatus::Completed,
                    Some("length") => FinalStatus::Incomplete,
                    _ => {
                        self.queue(records, bytes.len());
                        self.records.push_back(Err(Diagnostic::InvalidTerminal));
                        return Ok(());
                    }
                };
                let diagnostic = self
                    .model_unverified
                    .then_some(Diagnostic::ModelUnavailable);
                let duration = |name| frame[name].as_u64().map(Duration::from_nanos);
                let timings = ProviderTimings {
                    total: duration("total_duration"),
                    model_load: duration("load_duration"),
                    prompt_evaluation: duration("prompt_eval_duration"),
                    generation: duration("eval_duration"),
                };
                if timings != ProviderTimings::default() {
                    records.push(ConnectorEventKind::ProviderTimings(timings));
                }
                records.push(self.terminal(status, diagnostic, model.map(str::to_owned)));
            }
            if records.is_empty() {
                records.push(ConnectorEventKind::Other);
            }
        }
        self.queue(records, bytes.len());
        Ok(())
    }

    fn queue(&mut self, records: Vec<ConnectorEventKind>, mut bytes: usize) {
        for kind in records {
            self.terminal |= matches!(kind, ConnectorEventKind::Terminal { .. });
            self.records.push_back(Ok(ConnectorEvent {
                bytes: std::mem::take(&mut bytes),
                kind,
            }));
        }
    }

    async fn read(&mut self) -> Result<Option<ConnectorEvent>, Diagnostic> {
        loop {
            if let Some(record) = self.records.pop_front() {
                return record.map(Some);
            }
            if self.offset < self.pending_bytes.len() {
                let (used, record) = self.decoder.feed(&self.pending_bytes[self.offset..])?;
                self.offset += used;
                if let Some(record) = record {
                    self.decode(&record)?;
                }
                tokio::task::consume_budget().await;
                continue;
            }
            if self.stopping && !self.terminal && !matches!(self.state, ChatState::NotFound(_)) {
                self.state = ChatState::Closed;
            }
            let kind = match &mut self.state {
                ChatState::Ready(_) => {
                    let ChatState::Ready(request) =
                        std::mem::replace(&mut self.state, ChatState::Closed)
                    else {
                        unreachable!()
                    };
                    self.state = ChatState::Sending(Box::pin(request.send()));
                    continue;
                }
                ChatState::Sending(send) => {
                    let response = send.await.map_err(|_| Diagnostic::TransportFailed)?;
                    let Some(kind) = self.response(response) else {
                        continue;
                    };
                    kind
                }
                ChatState::NotFound(lookup) => {
                    let diagnostic = if !self.stopping && lookup.await {
                        Some(Diagnostic::ModelUnavailable)
                    } else {
                        None
                    };
                    self.state = ChatState::Closed;
                    self.terminal(FinalStatus::Rejected, diagnostic, None)
                }
                ChatState::Streaming(response) => {
                    match response
                        .chunk()
                        .await
                        .map_err(|_| Diagnostic::TransportFailed)?
                    {
                        Some(chunk) => {
                            self.pending_bytes.clear();
                            self.pending_bytes.extend_from_slice(&chunk);
                            self.offset = 0;
                            continue;
                        }
                        None => {
                            self.state = ChatState::Closed;
                            return self.decoder.end().map(|()| None);
                        }
                    }
                }
                ChatState::Closed => return Ok(None),
            };
            return Ok(Some(ConnectorEvent { bytes: 0, kind }));
        }
    }
}

/// Neither chat route supplies tools or can fulfill a tool call.
fn validate_reply_message(message: &Value) -> Result<(), Diagnostic> {
    if present(message).is_some_and(|value| !value.is_object()) {
        return Err(Diagnostic::InvalidTerminal);
    }
    match &message["tool_calls"] {
        Value::Null => Ok(()),
        Value::Array(calls) if calls.is_empty() => Ok(()),
        Value::Array(_) => Err(Diagnostic::ToolViolation),
        _ => Err(Diagnostic::InvalidTerminal),
    }
}

fn present(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}

fn field<'a, T>(
    value: &'a Value,
    parse: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<Option<T>, Diagnostic> {
    present(value)
        .map(|value| parse(value).ok_or(Diagnostic::InvalidTerminal))
        .transpose()
}

impl Exchange for OllamaExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            let result = self.read().await;
            if result.is_err() {
                self.state = ChatState::Closed;
                self.pending_bytes.clear();
                self.offset = 0;
                self.records.clear();
            }
            result
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async { self.stopping = true })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async {
            self.state = ChatState::Closed;
            self.pending_bytes.clear();
            self.offset = 0;
            self.records.clear();
            true
        })
    }
}

#[cfg(test)]
mod tests;

pub(super) fn resolve_endpoint(config: &mut OllamaConfig) -> Result<(), Error> {
    let (scheme, rest) = config
        .endpoint
        .split_once("://")
        .ok_or(Error::InvalidProfile)?;
    let authority = rest.split('/').next().unwrap_or_default();
    if !scheme.eq_ignore_ascii_case("http")
        || authority.is_empty()
        || authority.contains('@')
        || config.endpoint.contains(['?', '#', '\\'])
        || config
            .endpoint
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(Error::InvalidProfile);
    }
    let url = reqwest::Url::parse(&config.endpoint).map_err(|_| Error::InvalidProfile)?;
    if config.credential.is_some() {
        let host = url.host_str().ok_or(Error::InvalidProfile)?;
        let ip = host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .map_err(|_| Error::InvalidProfile)?;
        if !ip.is_loopback() {
            return Err(Error::InvalidProfile);
        }
    }
    config.endpoint = url.as_str().trim_end_matches('/').to_owned();
    Ok(())
}

pub(super) fn endpoint_origin(endpoint: &str) -> Option<String> {
    reqwest::Url::parse(endpoint)
        .ok()
        .map(|url| url.origin().ascii_serialization())
}
