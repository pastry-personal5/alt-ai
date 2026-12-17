use crate::{
    api::*,
    connector::{ConnectorEvent, ConnectorEventKind as Kind, Exchange, Task},
    transport::WireRecordDecoder,
};
use reqwest::{RequestBuilder, Response, StatusCode, header::CONTENT_TYPE};
use serde_json::Value;
use std::collections::VecDeque;

enum State {
    Ready(RequestBuilder),
    Sending(Task<'static, reqwest::Result<Response>>),
    Reading(Response),
    Closed,
}

pub(super) struct Chat {
    state: State,
    lines: WireRecordDecoder,
    record_limit: usize,
    event_size: usize,
    data: Vec<u8>,
    has_data: bool,
    pending: Vec<u8>,
    offset: usize,
    records: VecDeque<Kind>,
    requested: String,
    response_id: Option<String>,
    operation: u64,
    finish: Option<FinalStatus>,
    usage_seen: bool,
    done: bool,
    /// Reply text kept for parsing, only when the request carries a schema.
    schema_text: Option<String>,
}

impl Chat {
    pub(super) fn new(
        request: RequestBuilder,
        requested: String,
        operation: u64,
        limits: &Limits,
        schema: bool,
    ) -> Self {
        Self {
            state: State::Ready(request),
            lines: WireRecordDecoder::new(limits.record_bytes, limits.wire_bytes),
            record_limit: limits.record_bytes,
            event_size: 0,
            data: Vec::new(),
            has_data: false,
            pending: Vec::new(),
            offset: 0,
            records: VecDeque::new(),
            requested,
            response_id: None,
            operation,
            finish: None,
            usage_seen: false,
            done: false,
            schema_text: schema.then(String::new),
        }
    }

    fn terminal(
        &self,
        status: FinalStatus,
        diagnostic: Option<Diagnostic>,
        effective_model: Option<String>,
    ) -> Kind {
        Kind::Terminal {
            operation_id: self.operation,
            status,
            diagnostic,
            effective_model,
        }
    }

    fn response(&mut self, response: Response) -> Result<Kind, Diagnostic> {
        use FinalStatus::{Failed, Rejected};
        let status = response.status();
        if status != StatusCode::OK {
            let (outcome, diagnostic) = match status {
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    (Rejected, Diagnostic::AuthenticationFailed)
                }
                StatusCode::TOO_MANY_REQUESTS => (Failed, Diagnostic::RateLimited),
                _ if status.is_client_error() => {
                    (Rejected, Diagnostic::HttpStatus(status.as_u16()))
                }
                _ => (Failed, Diagnostic::HttpStatus(status.as_u16())),
            };
            self.state = State::Closed;
            return Ok(self.terminal(outcome, Some(diagnostic), None));
        }
        let headers = response.headers();
        let content_type = headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok());
        if !content_type.is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"))
        }) {
            return Err(Diagnostic::InvalidProtocol);
        }
        let mut attribution = headers.get_all("x-omlx-serving-model").iter();
        if let Some(value) = attribution.next() {
            let model = value
                .to_str()
                .ok()
                .filter(|model| valid_model_id(model))
                .ok_or(Diagnostic::InvalidTerminal)?;
            if attribution.next().is_some() {
                return Err(Diagnostic::InvalidTerminal);
            }
            if model != self.requested {
                self.state = State::Closed;
                return Ok(self.terminal(
                    Failed,
                    Some(Diagnostic::ModelMismatch),
                    Some(model.into()),
                ));
            }
        }
        self.state = State::Reading(response);
        Ok(Kind::Accepted)
    }

    fn line(&mut self, line: &[u8]) -> Result<(), Diagnostic> {
        if line.is_empty() {
            self.event_size = 0;
            if std::mem::take(&mut self.has_data) {
                let data = std::mem::take(&mut self.data);
                self.event(&data)?;
            }
            return Ok(());
        }
        self.event_size = self.event_size.saturating_add(self.lines.last_record_bytes);
        if self.event_size > self.record_limit {
            return Err(Diagnostic::RecordLimit);
        }
        if let Some(data) = line.strip_prefix(b"data:") {
            if self.has_data {
                self.data.push(b'\n');
            }
            self.has_data = true;
            self.data
                .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
        }
        Ok(())
    }

    fn event(&mut self, data: &[u8]) -> Result<(), Diagnostic> {
        use Diagnostic::InvalidTerminal;
        if data.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        if self.done {
            return Err(InvalidTerminal);
        }
        if data == b"[DONE]" {
            self.finish.ok_or(InvalidTerminal)?;
            self.done = true;
            return Ok(());
        }
        let frame: Value = serde_json::from_slice(data).map_err(|_| InvalidTerminal)?;
        if !frame["error"].is_null() {
            self.terminate(self.terminal(
                FinalStatus::Failed,
                Some(Diagnostic::ProviderReplyError),
                None,
            ));
            return Ok(());
        }
        let id = frame["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or(InvalidTerminal)?;
        let model = frame["model"]
            .as_str()
            .filter(|model| valid_model_id(model))
            .ok_or(InvalidTerminal)?;
        if frame["object"] != "chat.completion.chunk"
            || self.response_id.as_deref().is_some_and(|seen| seen != id)
        {
            return Err(InvalidTerminal);
        }
        if model != self.requested {
            self.terminate(self.terminal(
                FinalStatus::Failed,
                Some(Diagnostic::ModelMismatch),
                Some(model.into()),
            ));
            return Ok(());
        }
        if self.response_id.is_none() {
            self.response_id = Some(id.into());
            self.records.push_back(Kind::Model(model.into()));
        }
        let choices = frame["choices"].as_array().ok_or(InvalidTerminal)?;
        if let Some(usage) = frame["usage"].as_object() {
            if self.finish.is_none() || !choices.is_empty() || self.usage_seen {
                return Err(InvalidTerminal);
            }
            let input_tokens = optional_u64(usage.get("prompt_tokens"))?;
            let output_tokens = optional_u64(usage.get("completion_tokens"))?;
            self.usage_seen = true;
            self.records.push_back(Kind::UsageSnapshot(Usage {
                input_tokens,
                output_tokens,
            }));
            return Ok(());
        }
        if !frame["usage"].is_null() {
            return Err(InvalidTerminal);
        }
        let [choice] = choices.as_slice() else {
            return Err(InvalidTerminal);
        };
        if self.finish.is_some()
            || choice["index"].as_u64() != Some(0)
            || !choice["delta"].is_object()
        {
            return Err(InvalidTerminal);
        }
        let delta = &choice["delta"];
        if !delta["tool_calls"].is_null()
            || !delta["function_call"].is_null()
            || choice["finish_reason"] == "tool_calls"
            || choice["finish_reason"] == "function_call"
        {
            self.terminate(Kind::Violation);
            return Ok(());
        }
        if !delta["role"].is_null() && delta["role"] != "assistant" {
            return Err(InvalidTerminal);
        }
        self.finish = match &choice["finish_reason"] {
            Value::Null => None,
            value if value == "stop" => Some(FinalStatus::Completed),
            value if value == "length" => Some(FinalStatus::Incomplete),
            _ => return Err(InvalidTerminal),
        };
        if optional_text(&delta["reasoning_content"])?.is_some() {
            self.records.push_back(Kind::Progress);
        }
        if let Some(text) = optional_text(&delta["content"])? {
            if let Some(buffer) = &mut self.schema_text {
                buffer.push_str(text);
            }
            self.records.push_back(Kind::Text(text.to_owned()));
        }
        Ok(())
    }

    fn terminate(&mut self, record: Kind) {
        self.state = State::Closed;
        self.pending.clear();
        self.offset = 0;
        self.records.push_back(record);
    }

    async fn read(&mut self) -> Result<Option<Kind>, Diagnostic> {
        loop {
            if let Some(kind) = self.records.pop_front() {
                return Ok(Some(kind));
            }
            if self.offset < self.pending.len() {
                let (used, line) = self.lines.feed(&self.pending[self.offset..])?;
                self.offset += used;
                if let Some(line) = line {
                    self.line(&line)?;
                }
                tokio::task::consume_budget().await;
                continue;
            }
            match &mut self.state {
                State::Ready(_) => {
                    let State::Ready(request) = std::mem::replace(&mut self.state, State::Closed)
                    else {
                        unreachable!()
                    };
                    self.state = State::Sending(Box::pin(request.send()));
                }
                State::Sending(send) => {
                    let reply = send.await.map_err(|_| Diagnostic::TransportFailed)?;
                    return self.response(reply).map(Some);
                }
                State::Reading(reply) => {
                    let chunk = reply
                        .chunk()
                        .await
                        .map_err(|_| Diagnostic::TransportFailed)?;
                    if let Some(chunk) = chunk {
                        self.pending.clear();
                        self.pending.extend_from_slice(&chunk);
                        self.offset = 0;
                    } else {
                        self.state = State::Closed;
                        self.lines.end()?;
                        if !self.done || self.has_data {
                            return Err(Diagnostic::InvalidTerminal);
                        }
                        // The HTTP body can still fail or carry extra data after [DONE].
                        let finish = self.finish.ok_or(Diagnostic::InvalidTerminal)?;
                        let terminal = self.terminal(finish, None, Some(self.requested.clone()));
                        // An unparsable reply sends no value, so the runtime reports SchemaInvalid.
                        if finish == FinalStatus::Completed
                            && let Some(value) = self
                                .schema_text
                                .take()
                                .and_then(|text| serde_json::from_str(&text).ok())
                        {
                            self.records.push_back(terminal);
                            return Ok(Some(Kind::Structured(value)));
                        }
                        return Ok(Some(terminal));
                    }
                }
                State::Closed => return Ok(None),
            }
        }
    }

    fn close(&mut self) {
        self.state = State::Closed;
        self.data.clear();
        self.records.clear();
        self.pending.clear();
        self.offset = 0;
    }
}

fn optional_u64(value: Option<&Value>) -> Result<Option<u64>, Diagnostic> {
    match value {
        Some(value) if !value.is_null() => {
            value.as_u64().map(Some).ok_or(Diagnostic::InvalidTerminal)
        }
        _ => Ok(None),
    }
}

fn optional_text(value: &Value) -> Result<Option<&str>, Diagnostic> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok((!text.is_empty()).then_some(text)),
        _ => Err(Diagnostic::InvalidTerminal),
    }
}

impl Exchange for Chat {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            let result = self.read().await;
            if result.is_err() {
                self.close();
            }
            // The decoder accounts for all wire bytes, including non-data SSE fields.
            result.map(|kind| kind.map(|kind| ConnectorEvent { bytes: 0, kind }))
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async { self.close() })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async {
            self.close();
            true
        })
    }
}
