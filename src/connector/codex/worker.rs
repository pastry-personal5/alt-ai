use super::catalog::Catalog;
use crate::{Diagnostic, Limits, connector::cli::Version, transport::CliPipe};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};

pub(super) enum Message {
    Response {
        id: u64,
        result: Result<Value, i64>,
        bytes: usize,
    },
    Notification {
        method: String,
        params: Value,
        bytes: usize,
    },
    Request {
        id: Value,
        bytes: usize,
    },
}

pub(super) struct Worker {
    pipe: CliPipe,
    /// Request ID to the write checkpoint required for its response.
    pending: HashMap<u64, usize>,
    next_id: u64,
    pub(super) deferred: VecDeque<Message>,
    pub(super) version: Option<(String, Version)>,
    disabled: bool,
    remote_violation: bool,
    threads: HashSet<String>,
    pub(super) turns: u32,
    catalog: Option<Catalog>,
}

impl Worker {
    pub(super) fn new(pipe: CliPipe, catalog: Option<Catalog>) -> Self {
        Self {
            pipe,
            pending: HashMap::new(),
            next_id: 0,
            deferred: VecDeque::new(),
            version: None,
            disabled: false,
            remote_violation: false,
            threads: HashSet::new(),
            turns: 0,
            catalog,
        }
    }

    pub(super) async fn initialize(&mut self) -> Result<(), Diagnostic> {
        let reply = self
            .call(
                "initialize",
                json!({"clientInfo":{"name":"alt-ai","version":env!("CARGO_PKG_VERSION")}}),
            )
            .await?
            .map_err(|_| Diagnostic::TransportFailed)?;
        let agent = reply["userAgent"]
            .as_str()
            .ok_or(Diagnostic::InvalidTerminal)?;
        self.version = agent
            .split_ascii_whitespace()
            .next()
            .and_then(|prefix| prefix.strip_prefix("alt-ai/"))
            .and_then(|value| Version::parse(value).map(|version| (value.to_owned(), version)));
        if self
            .version
            .as_ref()
            .is_some_and(|(_, version)| *version < Version(0, 172, 0))
        {
            return Err(Diagnostic::TransportFailed);
        }
        self.pipe
            .queue_control(encode(json!({"method":"initialized"})), false)
    }

    pub(super) fn remote_control_disabled(&self) -> bool {
        self.disabled && !self.remote_violation
    }

    pub(super) fn catalog_path(&self) -> Option<&str> {
        self.catalog.as_ref().and_then(Catalog::path)
    }

    pub(super) fn remember_thread(&mut self, id: &str) -> bool {
        self.threads.insert(id.to_owned())
    }

    pub(super) fn knows_thread(&self, id: &str) -> bool {
        self.threads.contains(id)
    }

    pub(super) fn begin(&mut self, limits: &Limits) -> Result<(), Diagnostic> {
        self.pipe.reset_limits(limits)
    }

    pub(super) fn input_open(&self) -> bool {
        self.pipe.input_open()
    }

    pub(super) fn check_prompt_size(
        &self,
        method: &str,
        params: &Value,
        limit: usize,
    ) -> Result<(), Diagnostic> {
        let id = self
            .next_id
            .checked_add(1)
            .ok_or(Diagnostic::TransportFailed)?;
        let frame = encode(json!({"id":id,"method":method,"params":params}));
        if frame.len() > limit {
            return Err(Diagnostic::RequestLimit);
        }
        Ok(())
    }

    pub(super) fn request(&mut self, method: &str, params: Value) -> Result<u64, Diagnostic> {
        if !self.input_open() {
            return Err(Diagnostic::TransportFailed);
        }
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(Diagnostic::TransportFailed)?;
        let id = self.next_id;
        let frame = encode(json!({"id":id,"method":method,"params":params}));
        if matches!(method, "turn/start" | "thread/compact/start") {
            self.pipe.queue_prompt(frame);
            self.turns += 1;
        } else {
            self.pipe.queue_control(frame, method == "turn/interrupt")?;
        }
        self.pending.insert(id, self.pipe.write_checkpoint());
        Ok(id)
    }

    pub(super) fn deny(&mut self, id: Value) -> Result<(), Diagnostic> {
        if !self.input_open() {
            return Err(Diagnostic::TransportFailed);
        }
        self.pipe.queue_control(
            encode(json!({"id":id,"error":{"code":-32601,"message":"Method not found"}})),
            false,
        )
    }

    pub(super) async fn recv(&mut self) -> Result<Option<Message>, Diagnostic> {
        let record = self.pipe.next().await?;
        record.map(|record| self.decode(&record)).transpose()
    }

    pub(super) fn buffered(&mut self) -> Result<Option<Message>, Diagnostic> {
        let record = self.pipe.buffered()?;
        record.map(|record| self.decode(&record)).transpose()
    }

    fn decode(&mut self, record: &[u8]) -> Result<Message, Diagnostic> {
        let mut frame: Value =
            serde_json::from_slice(record).map_err(|_| Diagnostic::InvalidTerminal)?;
        let frame = frame.as_object_mut().ok_or(Diagnostic::InvalidTerminal)?;
        if frame.get("jsonrpc").is_some_and(|value| value != "2.0") {
            return Err(Diagnostic::InvalidTerminal);
        }
        let bytes = self.pipe.last_record_bytes();
        let id = frame.remove("id");
        if let Some(method) = frame.remove("method") {
            let method = method.as_str().ok_or(Diagnostic::InvalidTerminal)?;
            if method.is_empty() || frame.contains_key("result") || frame.contains_key("error") {
                return Err(Diagnostic::InvalidTerminal);
            }
            if let Some(id) = id {
                if !(id.is_string() || id.is_i64() || id.is_u64()) {
                    return Err(Diagnostic::InvalidTerminal);
                }
                return Ok(Message::Request { id, bytes });
            }
            let params = frame.remove("params").unwrap_or(Value::Null);
            if method == "remoteControl/status/changed" {
                self.disabled = params["status"] == "disabled";
                self.remote_violation |= !self.disabled;
            }
            return Ok(Message::Notification {
                method: method.to_owned(),
                params,
                bytes,
            });
        }
        let id = id
            .and_then(|id| id.as_u64())
            .ok_or(Diagnostic::InvalidTerminal)?;
        let sent = self
            .pending
            .remove(&id)
            .ok_or(Diagnostic::InvalidTerminal)?;
        if self.pipe.last_record_checkpoint() < sent {
            return Err(Diagnostic::InvalidTerminal);
        }
        let result = match (frame.remove("result"), frame.remove("error")) {
            (Some(result), None) => Ok(result),
            (None, Some(error)) => {
                Err(error["code"].as_i64().ok_or(Diagnostic::InvalidTerminal)?)
            }
            _ => return Err(Diagnostic::InvalidTerminal),
        };
        Ok(Message::Response { id, result, bytes })
    }

    pub(super) async fn call(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<Result<Value, i64>, Diagnostic> {
        let id = self.request(method, params)?;
        loop {
            match self.recv().await? {
                Some(Message::Response {
                    id: reply, result, ..
                }) if reply == id => return Ok(result),
                Some(message @ Message::Notification { .. }) => {
                    self.deferred.push_back(message);
                    if self.remote_violation {
                        return Err(Diagnostic::ToolUnavailable);
                    }
                }
                Some(Message::Request { .. }) => return Err(Diagnostic::ToolUnavailable),
                Some(Message::Response { .. }) => return Err(Diagnostic::InvalidTerminal),
                None => return Err(Diagnostic::TransportFailed),
            }
        }
    }

    pub(super) async fn shutdown(&mut self, budget: Duration) -> bool {
        self.pipe.shutdown(budget).await
    }
}

fn encode(value: Value) -> Vec<u8> {
    let mut bytes = value.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}
