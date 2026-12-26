use crate::{
    api::*,
    connector::{ConnectorEvent, ConnectorEventKind as Kind, Exchange, Task, Turn},
    live::LiveAudio,
};
use futures_util::{Sink, Stream};
use reqwest::StatusCode;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    future::poll_fn,
    io::Read,
    net::SocketAddr,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::{io::AsyncWriteExt, net::TcpStream, sync::mpsc};
use tokio_tungstenite::{
    WebSocketStream, client_async_with_config,
    tungstenite::{
        self, Message,
        protocol::{
            WebSocketConfig,
            frame::{
                Frame,
                coding::{Data, OpCode},
            },
        },
    },
};

type Socket = WebSocketStream<TcpStream>;

enum Connected {
    Open(Box<Socket>),
    Refused(StatusCode),
}

enum State {
    Connecting(Task<'static, Result<Connected, Diagnostic>>),
    Open(Box<Socket>),
    Closed,
}

/// One live transcription over oMLX's realtime WebSocket route.
pub(super) struct Live {
    state: State,
    audio: mpsc::Receiver<Vec<i16>>,
    operation: u64,
    ready: bool,
    /// The recording ended, so the only message left to send is `stop`.
    finishing: bool,
    outgoing: Option<Message>,
    flushing: bool,
    /// Joined deltas, which the final transcript must repeat.
    text: String,
    records: VecDeque<ConnectorEvent>,
}

impl Live {
    pub(super) fn new(
        endpoint: &str,
        secret: Option<Secret>,
        turn: &Turn,
        live: LiveAudio,
    ) -> Result<Self, Diagnostic> {
        let address = reqwest::Url::parse(endpoint)
            .ok()
            .and_then(|url| url.socket_addrs(|| None).ok()?.into_iter().next())
            .ok_or(Diagnostic::TransportFailed)?;
        let mut start = json!({"type": "start", "model": turn.model});
        if let Some(secret) = secret {
            // The server strips padding from the header, but not from this field.
            start["api_key"] = secret.0.trim().into();
        }
        if let Some(language) = live.language {
            start["language"] = language.into();
        }
        let start = start_frame(&start, turn.profile.profile.limits.request_bytes)?;
        let limit = turn.profile.profile.limits.record_bytes;
        Ok(Self {
            state: State::Connecting(Box::pin(connect(address, start, limit))),
            audio: live.samples,
            operation: turn.operation_id,
            ready: false,
            finishing: false,
            outgoing: None,
            flushing: false,
            text: String::new(),
            records: VecDeque::new(),
        })
    }

    fn terminate(&mut self, bytes: usize, status: FinalStatus, diagnostic: Option<Diagnostic>) {
        // Waiting for the close handshake could only spoil a known result.
        self.state = State::Closed;
        self.records.push_back(ConnectorEvent {
            bytes,
            kind: Kind::Terminal {
                operation_id: self.operation,
                status,
                diagnostic,
                effective_model: None,
            },
        });
    }

    fn message(&mut self, message: &Message) -> Result<(), Diagnostic> {
        use Diagnostic::InvalidTerminal;
        let text = match message {
            Message::Text(text) => text.as_str(),
            // Charge the payload without counting a heartbeat as speech progress.
            // The library answers pings on the next read.
            Message::Ping(data) | Message::Pong(data) => {
                self.records.push_back(ConnectorEvent {
                    bytes: data.len(),
                    kind: Kind::Other,
                });
                return Ok(());
            }
            Message::Close(_) => return Err(Diagnostic::TransportFailed),
            _ => return Err(InvalidTerminal),
        };
        let bytes = text.len();
        let body: Value = serde_json::from_str(text).map_err(|_| InvalidTerminal)?;
        match body["type"].as_str() {
            Some("ready") if !self.ready => {
                self.ready = true;
                for (bytes, kind) in [(bytes, Kind::Accepted), (0, Kind::Progress)] {
                    self.records.push_back(ConnectorEvent { bytes, kind });
                }
            }
            Some("transcript.delta") if self.ready => {
                let delta = body["delta"].as_str().ok_or(InvalidTerminal)?;
                self.text.push_str(delta);
                self.records.push_back(ConnectorEvent {
                    bytes,
                    kind: Kind::Text(delta.into()),
                });
            }
            Some("transcript.done")
                if self.finishing
                    && self.outgoing.is_none()
                    && body["text"].as_str() == Some(&self.text) =>
            {
                self.terminate(bytes, FinalStatus::Completed, None);
            }
            // The detail can hold internal server text, so it isn't reported.
            Some("error") => {
                let status = if self.ready {
                    FinalStatus::Failed
                } else {
                    FinalStatus::Rejected
                };
                self.terminate(bytes, status, Some(Diagnostic::ProviderReplyError));
            }
            _ => return Err(InvalidTerminal),
        }
        Ok(())
    }

    /// Reads before writing, so pings are answered in every state. All progress
    /// is kept in `self`, so the caller can drop the future between polls.
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Result<Option<ConnectorEvent>, Diagnostic>> {
        loop {
            if let Some(record) = self.records.pop_front() {
                return Poll::Ready(Ok(Some(record)));
            }
            let socket = match &mut self.state {
                State::Closed => return Poll::Ready(Ok(None)),
                State::Connecting(connecting) => {
                    match std::task::ready!(connecting.as_mut().poll(cx))? {
                        Connected::Open(socket) => self.state = State::Open(socket),
                        Connected::Refused(code) => {
                            // This request carries no key, so 403 isn't a rejected key.
                            let status = if code.is_client_error() {
                                FinalStatus::Rejected
                            } else {
                                FinalStatus::Failed
                            };
                            let diagnostic = Diagnostic::HttpStatus(code.as_u16());
                            self.terminate(0, status, Some(diagnostic));
                        }
                    }
                    continue;
                }
                State::Open(socket) => socket,
            };
            let mut socket = Pin::new(socket.as_mut());
            match socket.as_mut().poll_next(cx) {
                Poll::Ready(Some(Ok(message))) => {
                    self.message(&message)?;
                    continue;
                }
                Poll::Ready(Some(Err(error))) => return Poll::Ready(Err(failure(&error))),
                Poll::Ready(None) => return Poll::Ready(Err(Diagnostic::TransportFailed)),
                Poll::Pending => {}
            }
            if !self.ready {
                return Poll::Pending;
            }
            if self.flushing {
                std::task::ready!(socket.poll_flush(cx)).map_err(|error| failure(&error))?;
                self.flushing = false;
                if !self.finishing {
                    return Poll::Ready(Ok(Some(ConnectorEvent {
                        bytes: 0,
                        kind: Kind::AudioSent,
                    })));
                }
                continue;
            }
            if self.outgoing.is_none() {
                if self.finishing {
                    return Poll::Pending;
                }
                self.outgoing = Some(match std::task::ready!(self.audio.poll_recv(cx)) {
                    Some(samples) => {
                        let bytes: Vec<u8> = samples
                            .iter()
                            .flat_map(|sample| sample.to_le_bytes())
                            .collect();
                        Message::Binary(bytes.into())
                    }
                    None => {
                        self.finishing = true;
                        Message::Text(r#"{"type":"stop"}"#.into())
                    }
                });
            }
            std::task::ready!(socket.as_mut().poll_ready(cx)).map_err(|error| failure(&error))?;
            if let Some(message) = self.outgoing.take() {
                socket
                    .start_send(message)
                    .map_err(|error| failure(&error))?;
                // The library otherwise holds back seconds of audio.
                self.flushing = true;
            }
        }
    }

    fn close(&mut self) {
        self.state = State::Closed;
        self.audio.close();
        self.outgoing = None;
        self.records.clear();
    }
}

/// Encodes the message that carries the key. The library logs every message
/// sent through its own API at trace level, including the content.
fn start_frame(start: &Value, limit: usize) -> Result<Vec<u8>, Diagnostic> {
    let payload = start.to_string().into_bytes();
    if payload.len() > limit {
        return Err(Diagnostic::RequestLimit);
    }
    let mut frame = Frame::message(payload, OpCode::Data(Data::Text), true);
    // The raw write bypasses the WebSocket client's automatic masking.
    let mut mask = [0; 4];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut mask))
        .map_err(|_| Diagnostic::TransportFailed)?;
    frame.header_mut().mask = Some(mask);
    let mut bytes = Vec::new();
    frame
        .format(&mut bytes)
        .map_err(|_| Diagnostic::TransportFailed)?;
    Ok(bytes)
}

#[test]
fn start_frames_use_fresh_masks() {
    let start = json!({"type":"start"});
    let frames = [(); 4].map(|_| start_frame(&start, 128).unwrap());
    assert!(frames.iter().all(|frame| frame[1] & 0x80 != 0));
    assert!(frames.windows(2).any(|pair| pair[0][2..6] != pair[1][2..6]));
}

async fn connect(
    address: SocketAddr,
    start: Vec<u8>,
    limit: usize,
) -> Result<Connected, Diagnostic> {
    let stream = TcpStream::connect(address)
        .await
        .map_err(|_| Diagnostic::ConnectionFailed)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit));
    let url = format!("ws://{address}/v1/audio/transcriptions/realtime");
    let mut socket = match client_async_with_config(url, stream, Some(config)).await {
        Ok((socket, _)) => socket,
        Err(tungstenite::Error::Http(reply)) => {
            return StatusCode::from_u16(reply.status().as_u16())
                .map(Connected::Refused)
                .map_err(|_| Diagnostic::InvalidProtocol);
        }
        Err(tungstenite::Error::Io(_)) => return Err(Diagnostic::TransportFailed),
        Err(_) => return Err(Diagnostic::InvalidProtocol),
    };
    // Nothing else has been written yet, so the raw frame can't split another.
    socket
        .get_mut()
        .write_all(&start)
        .await
        .map_err(|_| Diagnostic::TransportFailed)?;
    Ok(Connected::Open(Box::new(socket)))
}

fn failure(error: &tungstenite::Error) -> Diagnostic {
    use tungstenite::Error::{Capacity, Protocol, Utf8};
    match error {
        Capacity(_) => Diagnostic::RecordLimit,
        Protocol(tungstenite::error::ProtocolError::ResetWithoutClosingHandshake) => {
            Diagnostic::TransportFailed
        }
        Protocol(_) | Utf8(_) => Diagnostic::InvalidTerminal,
        _ => Diagnostic::TransportFailed,
    }
}

impl Exchange for Live {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            let result = poll_fn(|cx| self.poll(cx)).await;
            if result.is_err() {
                self.close();
            }
            result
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
