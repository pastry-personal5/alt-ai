use crate::{
    Capability, CapabilityStatus, CheckReport, CredentialResolver, Diagnostic, Error, FinalStatus,
    OutputMode, Part, ProfileConfig, ProviderOptions, Role, StageStatus, Transport, Usage,
    profile::ResolvedProfile,
    runtime::{
        Adapter, AdapterCheck, Evidence, Exchange, Record, RecordKind, SessionWork, Task, Work,
    },
    transport::{RecordDecoder, http_json},
};
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue},
};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::time::Instant;

pub(crate) struct Ollama {
    client: Option<Client>,
    resolver: Option<Arc<dyn CredentialResolver>>,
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
            resolver,
        }
    }

    async fn endpoint<'a>(
        &'a self,
        profile: &'a ResolvedProfile,
    ) -> Result<Endpoint<'a>, Diagnostic> {
        let ProfileConfig::Ollama(config) = &profile.profile.config else {
            unreachable!("runtime selected the Ollama adapter");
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
}

struct Endpoint<'a> {
    client: &'a Client,
    base: &'a str,
    authorization: Option<HeaderValue>,
    wire_limit: usize,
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

    fn post(&self, route: &str, body: Value) -> RequestBuilder {
        self.request(reqwest::Method::POST, route)
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string())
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

impl Adapter for Ollama {
    fn transport(&self) -> Transport {
        Transport::OllamaChat
    }

    fn open(&self, work: Work) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let body = chat_body(&work)?;
            let endpoint = self.endpoint(&work.profile).await?;
            endpoint.version().await?;
            let limits = &work.profile.profile.limits;
            Ok(Box::new(Chat {
                state: ChatState::Ready(endpoint.post("chat", body)),
                operation_id: work.operation_id,
                error_body_limit: limits.record_bytes.min(limits.wire_bytes),
                decoder: RecordDecoder::new(limits.record_bytes, limits.wire_bytes),
                pending_bytes: Vec::new(),
                offset: 0,
                records: VecDeque::new(),
                terminal: false,
                stopping: false,
            }) as Box<dyn Exchange>)
        })
    }

    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, AdapterCheck> {
        Box::pin(async move {
            let ProfileConfig::Ollama(config) = &profile.profile.config else {
                unreachable!("runtime selected the Ollama adapter");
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
            let result = async {
                let endpoint = self.endpoint(profile).await?;
                let version = endpoint.version().await?;
                Ok((endpoint, version))
            }
            .await;
            let (endpoint, version) = match result {
                Ok(result) => result,
                Err(diagnostic) => {
                    match diagnostic {
                        Diagnostic::CredentialUnavailable | Diagnostic::AuthenticationFailed => {
                            report.authentication = StageStatus::Failed;
                        }
                        Diagnostic::RateLimited => {}
                        _ => report.transport = StageStatus::Failed,
                    }
                    return AdapterCheck {
                        report,
                        ..AdapterCheck::default()
                    };
                }
            };
            report.transport = StageStatus::Passed;
            if let Ok(mut response) = endpoint
                .post("show", json!({"model": profile.profile.model}))
                .send()
                .await
            {
                match response.status() {
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                        report.authentication = StageStatus::Failed;
                    }
                    StatusCode::OK => {
                        if http_json(&mut response, endpoint.wire_limit)
                            .await
                            .is_ok_and(|body| body.is_object())
                        {
                            report.model = StageStatus::Passed;
                        }
                    }
                    StatusCode::NOT_FOUND
                        if has_model_error(&mut response, endpoint.wire_limit).await =>
                    {
                        report.model = StageStatus::Failed;
                    }
                    _ => {}
                }
            }
            let expires = Instant::now() + Duration::from_secs(60);
            let evidence = [Capability::NativeSession, Capability::Compaction]
                .into_iter()
                .map(|capability| Evidence {
                    capability,
                    status: CapabilityStatus::Unsupported,
                    model: profile.profile.model.clone(),
                    provider_version: version.clone(),
                    scope: profile.scope.clone(),
                    expires,
                })
                .collect();
            report.provider_version = Some(version);
            AdapterCheck { report, evidence }
        })
    }

    fn session(&self, _: SessionWork) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

async fn has_model_error(response: &mut Response, limit: usize) -> bool {
    http_json(response, limit)
        .await
        .is_ok_and(|body| body.get("error").is_some_and(Value::is_string))
}

fn chat_body(work: &Work) -> Result<Value, Diagnostic> {
    if work.request.output != OutputMode::Text {
        return Err(Diagnostic::TransportFailed);
    }
    let mut messages = Vec::with_capacity(work.request.messages.len());
    for message in &work.request.messages {
        let mut content = String::new();
        for part in &message.parts {
            match part {
                Part::Text(text) => content.push_str(text),
                Part::Image { .. } => return Err(Diagnostic::TransportFailed),
            }
        }
        let role = match message.role {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        messages.push(json!({ "role": role, "content": content }));
    }
    let mut body = json!({ "model": work.model, "messages": messages, "stream": true });
    if let ProviderOptions::Ollama {
        think,
        prediction_limit,
        ..
    } = work.request.options
    {
        if let Some(think) = think {
            body["think"] = json!(think);
        }
        if let Some(limit) = prediction_limit {
            body["options"] = json!({ "num_predict": limit });
        }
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

struct Chat {
    state: ChatState,
    operation_id: u64,
    error_body_limit: usize,
    decoder: RecordDecoder,
    pending_bytes: Vec<u8>,
    offset: usize,
    records: VecDeque<Result<Record, Diagnostic>>,
    terminal: bool,
    stopping: bool,
}

impl Chat {
    fn terminal(
        &self,
        status: FinalStatus,
        diagnostic: Option<Diagnostic>,
        model: Option<String>,
    ) -> RecordKind {
        RecordKind::Terminal {
            operation_id: self.operation_id,
            status,
            effective_model: model,
            diagnostic,
        }
    }

    fn response(&mut self, mut response: Response) -> Option<RecordKind> {
        let (status, diagnostic) = match response.status() {
            StatusCode::OK => {
                self.state = ChatState::Streaming(response);
                return Some(RecordKind::Accepted);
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
            if present(message).is_some_and(|value| !value.is_object()) {
                return Err(Diagnostic::InvalidTerminal);
            }
            let model = field(&frame["model"], Value::as_str)?;
            let reason = field(&frame["done_reason"], Value::as_str)?;
            let done = field(&frame["done"], Value::as_bool)?.unwrap_or(false);
            let thinking = field(&message["thinking"], Value::as_str)?;
            let text = field(&message["content"], Value::as_str)?;
            let input_tokens = field(&frame["prompt_eval_count"], Value::as_u64)?;
            let output_tokens = field(&frame["eval_count"], Value::as_u64)?;
            if thinking.is_some_and(|thinking| !thinking.is_empty()) {
                records.push(RecordKind::Progress);
            }
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                records.push(RecordKind::Text(text.to_owned()));
            }
            if input_tokens.is_some() || output_tokens.is_some() {
                records.push(RecordKind::Usage(Usage {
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
                records.push(self.terminal(status, None, model.map(str::to_owned)));
            }
            if records.is_empty() {
                records.push(RecordKind::Other);
            }
        }
        self.queue(records, bytes.len());
        Ok(())
    }

    fn queue(&mut self, records: Vec<RecordKind>, mut bytes: usize) {
        for kind in records {
            self.terminal |= matches!(kind, RecordKind::Terminal { .. });
            self.records.push_back(Ok(Record {
                bytes: std::mem::take(&mut bytes),
                kind,
            }));
        }
    }

    async fn read(&mut self) -> Result<Option<Record>, Diagnostic> {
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
            return Ok(Some(Record { bytes: 0, kind }));
        }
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

impl Exchange for Chat {
    fn next(&mut self) -> Task<'_, Result<Option<Record>, Diagnostic>> {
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
