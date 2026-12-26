use super::*;
use crate::{
    Client, CredentialError, CredentialRef, Limits, Message, OllamaConfig, OllamaLocalOptions,
    OllamaWarmupOptions, Profile, Request, Secret,
};
use std::{
    future::{Future, poll_fn},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    task::Poll,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(5);
const VERSION: &str = r#"{"version":"fixture"}"#;
const DONE: &str = "{\"done\":true,\"done_reason\":\"stop\",\"model\":\"effective\"}\n";

#[derive(Debug)]
struct Call {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Call {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value.as_str()))
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

struct Socket(BufReader<TcpStream>);

impl Socket {
    async fn call(&mut self) -> Option<Call> {
        let mut line = String::new();
        if self.0.read_line(&mut line).await.unwrap() == 0 {
            return None;
        }
        let mut headers = Vec::new();
        loop {
            let mut header = String::new();
            assert_ne!(self.0.read_line(&mut header).await.unwrap(), 0);
            if header == "\r\n" {
                break;
            }
            let (name, value) = header.split_once(':').unwrap();
            headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
        }
        let mut call = Call {
            line: line.trim_end().into(),
            headers,
            body: Vec::new(),
        };
        call.body.resize(
            call.header("content-length")
                .map_or(0, |len| len.parse().unwrap()),
            0,
        );
        self.0.read_exact(&mut call.body).await.unwrap();
        Some(call)
    }

    async fn write(&mut self, bytes: impl AsRef<[u8]>) {
        self.0.get_mut().write_all(bytes.as_ref()).await.unwrap();
    }

    async fn reply(&mut self, status: u16, body: &str) {
        self.write(format!(
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ))
        .await;
    }

    async fn stream(&mut self) {
        self.write("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .await;
    }

    async fn chunk(&mut self, data: impl AsRef<[u8]>) {
        let data = data.as_ref();
        let mut chunk = format!("{:x}\r\n", data.len()).into_bytes();
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(b"\r\n");
        self.write(chunk).await;
    }

    async fn end(&mut self) {
        self.write("0\r\n\r\n").await;
    }

    async fn closed(&mut self) {
        let mut byte = [0];
        assert!(matches!(self.0.read(&mut byte).await, Ok(0)));
    }
}

async fn pending(future: impl Future) -> bool {
    let mut future = std::pin::pin!(future);
    poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx).is_pending())).await
}

async fn accept(listener: &TcpListener) -> Socket {
    Socket(BufReader::new(listener.accept().await.unwrap().0))
}

async fn peer() -> (TcpListener, Profile) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let profile = Profile {
        id: "offline-ollama".into(),
        revision: 1,
        model: "default".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: format!("http://{}/proxy///", listener.local_addr().unwrap()),
            credential: None,
        }),
        limits: Limits {
            startup: TEST_TIMEOUT,
            no_progress: TEST_TIMEOUT,
            ..Limits::default()
        },
    };
    (listener, profile)
}

async fn chat(listener: &TcpListener) -> (Socket, Call) {
    let mut socket = accept(listener).await;
    let version = socket.call().await.unwrap();
    assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
    assert_eq!(version.header("authorization"), None);
    socket.reply(200, VERSION).await;
    let call = socket.call().await.unwrap();
    assert_eq!(call.line, "POST /proxy/api/chat HTTP/1.1");
    (socket, call)
}

#[tokio::test]
async fn sends_history_options_and_streams_with_or_without_a_reader() {
    for read in [true, false] {
        let (listener, profile) = peer().await;
        let server = async {
            let (mut socket, call) = chat(&listener).await;
            assert_eq!(call.header("content-type"), Some("application/json"));
            assert_eq!(call.header("authorization"), None);
            let mut expected = json!({
                "model": "default",
                "messages": [
                    {"role":"system","content":"system"},
                    {"role":"user","content":"firstsecond"},
                    {"role":"assistant","content":"previous"},
                    {"role":"user","content":"last"}
                ],
                "stream": true
            });
            if read {
                expected["model"] = json!("override");
                expected["think"] = json!(false);
                expected["options"] = json!({"num_predict": 8});
            }
            assert_eq!(call.json(), expected);
            socket.stream().await;
            let thinking = "{\"message\":{\"thinking\":\"PRIVATE_THINKING\"}}\n".repeat(180);
            socket.chunk(thinking).await;
            socket.chunk(b"{\"message\":{\"content\":\"caf\xc3").await;
            socket.chunk(b"\xa9\"},\"prompt_eval_count\":12}\r\n").await;
            socket.chunk("{\"eval_count\":2}\n").await;
            socket.chunk(DONE).await;
            socket.end().await;
        };
        let caller = async {
            let message = |role, texts: &[&str]| Message {
                role,
                parts: texts
                    .iter()
                    .map(|text| Part::Text((*text).into()))
                    .collect(),
            };
            let request = Request {
                messages: vec![
                    message(Role::System, &["system"]),
                    message(Role::User, &["first", "second"]),
                    message(Role::Assistant, &["previous"]),
                    message(Role::User, &["last"]),
                ],
                model: read.then(|| "override".into()),
                options: if read {
                    ProviderOptions::Ollama(OllamaOptions {
                        think: Some(false),
                        reasoning_effort: None,
                        prediction_limit: Some(8),
                    })
                } else {
                    ProviderOptions::Default
                },
                ..Request::default()
            };
            let operation = Client::new().run(profile, request).await.unwrap();
            let outcome = operation.result().await;
            if read {
                let mut events = operation.events().unwrap();
                assert_eq!(events.recv().await, Some(crate::Event::Progress));
                assert_eq!(events.recv().await, Some(crate::Event::Text("café".into())));
                assert_eq!(events.recv().await, None);
            }
            assert_eq!(outcome.status, FinalStatus::Completed);
            assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
            assert_eq!(outcome.text, "café");
            assert_eq!(
                outcome.requested_model,
                if read { "override" } else { "default" }
            );
            assert_eq!(outcome.effective_model.as_deref(), Some("effective"));
            assert_eq!(
                outcome.usage,
                Usage {
                    input_tokens: Some(12),
                    output_tokens: Some(2)
                }
            );
            assert!(outcome.diagnostics.is_empty());
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

const LENGTH: &str = "{\"done\":true,\"done_reason\":\"length\"}\n";
const FAILED: &str = "{\"error\":\"PRIVATE_ERROR\"}\n";
const TEXT: &str = "{\"message\":{\"content\":\"answer\"}}\n";

async fn use_peer<T>(profile: Profile, server: impl Future<Output = T>) -> (T, crate::Outcome) {
    let caller = async {
        Client::new()
            .run(profile, Request::text("PRIVATE_PROMPT"))
            .await
            .unwrap()
            .result()
            .await
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap()
}

#[tokio::test]
async fn overflow_detaches_events_and_metadata_has_a_separate_wire_budget() {
    let (listener, mut profile) = peer().await;
    let frames = format!("{{\"message\":{{\"thinking\":\"hidden\"}}}}\n{TEXT}{DONE}");
    profile.limits.event_count = 1;
    profile.limits.wire_bytes = frames.len();
    let (_, outcome) = use_peer(profile, async {
        let (mut socket, _) = chat(&listener).await;
        socket.reply(200, &frames).await;
    })
    .await;
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.text, "answer");
    assert_eq!(outcome.diagnostics, [Diagnostic::EventOverflow]);
}

async fn stream_result(frames: &str) -> crate::Outcome {
    let (listener, profile) = peer().await;
    use_peer(profile, async {
        let (mut socket, _) = chat(&listener).await;
        socket.stream().await;
        if !frames.is_empty() {
            socket.chunk(frames).await;
        }
        socket.end().await;
    })
    .await
    .1
}

#[tokio::test]
async fn interrupted_text_turn_keeps_the_reported_model() {
    let frame = "{\"model\":\"effective\",\"message\":{\"content\":\"partial\"}}\n";
    let outcome = stream_result(frame).await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.provider_status, None);
    assert_eq!(outcome.text, "partial");
    assert_eq!(outcome.effective_model.as_deref(), Some("effective"));
}

#[tokio::test]
async fn handles_all_ollama_frame_types_without_partial_malformed_records() {
    let combined = concat!(
        "\r\n \t\n",
        "{\"unknown\":{},\"model\":null,\"done\":null,\"done_reason\":null,",
        "\"message\":null,\"prompt_eval_count\":null,\"eval_count\":null}\n",
        "{\"error\":null,\"message\":{\"content\":null,\"thinking\":null},\"done\":false}\n",
        "{\"message\":{\"thinking\":\"hidden\",\"content\":\"public\"},\"prompt_eval_count\":4,",
        "\"eval_count\":2,\"done\":true,\"done_reason\":\"length\",\"model\":\"effective\",",
        "\"total_duration\":2300,\"load_duration\":400,\"prompt_eval_duration\":500,\"eval_duration\":600}\n"
    );
    let outcome = stream_result(combined).await;
    assert_eq!(outcome.status, FinalStatus::Incomplete);
    assert_eq!(outcome.provider_status, Some(FinalStatus::Incomplete));
    assert_eq!(outcome.effective_model.as_deref(), Some("effective"));
    assert_eq!(outcome.text, "public");
    assert_eq!(
        outcome.provider_timings,
        Some(ProviderTimings {
            total: Some(Duration::from_nanos(2300)),
            model_load: Some(Duration::from_nanos(400)),
            prompt_evaluation: Some(Duration::from_nanos(500)),
            generation: Some(Duration::from_nanos(600)),
        })
    );
    assert_eq!(
        outcome.usage,
        Usage {
            input_tokens: Some(4),
            output_tokens: Some(2)
        }
    );

    for frame in [
        r#"{"error":false,"message":42,"done":2,"model":"effective"}"#,
        r#"{"error":{"detail":"PRIVATE_ERROR"},"message":{"content":"ignore"},"model":"effective"}"#,
    ] {
        let outcome = stream_result(&format!("{frame}\n")).await;
        assert_eq!(outcome.status, FinalStatus::Failed);
        assert_eq!(outcome.provider_status, Some(FinalStatus::Failed));
        assert_eq!(outcome.effective_model.as_deref(), Some("effective"));
        assert!(outcome.text.is_empty());
        assert_eq!(outcome.usage, Usage::default());
        assert_eq!(outcome.provider_timings, None);
        assert!(outcome.diagnostics.is_empty());
    }

    for tail in ["", r#","done_reason":"unknown""#, r#","done_reason":null"#] {
        let frame = format!(
            "{{\"done\":true,\"message\":{{\"content\":\"before error\"}},\"eval_count\":3{tail}}}\n"
        );
        let outcome = stream_result(&frame).await;
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert_eq!(outcome.provider_status, None);
        assert_eq!(outcome.text, "before error");
        assert_eq!(outcome.usage.output_tokens, Some(3));
        assert_eq!(outcome.diagnostics, [Diagnostic::InvalidTerminal]);
    }
    for frame in [
        "{",
        "null",
        "[]",
        r#"{"message":42}"#,
        r#"{"done":1,"message":{"content":"discard","thinking":"discard"}}"#,
        r#"{"model":1,"message":{"content":"discard"}}"#,
        r#"{"done_reason":false,"message":{"content":"discard"}}"#,
        r#"{"message":{"content":false,"thinking":"discard"}}"#,
        r#"{"message":{"content":"discard","thinking":[]}}"#,
        r#"{"message":{"content":"discard"},"prompt_eval_count":-1}"#,
        r#"{"message":{"content":"discard"},"eval_count":"2"}"#,
        r#"{"message":{"content":"discard"},"eval_count":2.5}"#,
    ] {
        let (listener, profile) = peer().await;
        let caller = async {
            let operation = Client::new()
                .run(profile, Request::text("fixture"))
                .await
                .unwrap();
            let mut events = operation.events().unwrap();
            let outcome = operation.result().await;
            assert_eq!(events.recv().await, None, "{frame}");
            assert!(outcome.text.is_empty(), "{frame}");
            assert_eq!(outcome.usage, Usage::default(), "{frame}");
            assert_eq!(outcome.status, FinalStatus::Uncertain, "{frame}");
            assert_eq!(outcome.provider_status, None, "{frame}");
            assert_eq!(
                outcome.diagnostics,
                [Diagnostic::InvalidTerminal],
                "{frame}"
            );
        };
        let server = async {
            let (mut socket, _) = chat(&listener).await;
            socket.stream().await;
            socket.chunk(format!("{frame}\n")).await;
            socket.end().await;
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn maps_chat_status_without_exposing_or_waiting_for_unneeded_error_bodies() {
    for (code, body, status, diagnostic) in [
        (
            401,
            "",
            FinalStatus::Rejected,
            Some(Diagnostic::AuthenticationFailed),
        ),
        (
            403,
            "",
            FinalStatus::Rejected,
            Some(Diagnostic::AuthenticationFailed),
        ),
        (
            404,
            r#"{"error":"PRIVATE_ERROR"}"#,
            FinalStatus::Rejected,
            Some(Diagnostic::ModelUnavailable),
        ),
        (404, r#"{"error":null}"#, FinalStatus::Rejected, None),
        (404, "PRIVATE_ERROR", FinalStatus::Rejected, None),
        (404, r#"["PRIVATE_ERROR"]"#, FinalStatus::Rejected, None),
        (429, "", FinalStatus::Failed, Some(Diagnostic::RateLimited)),
        (302, "", FinalStatus::Failed, None),
        (400, "", FinalStatus::Failed, None),
        (503, "", FinalStatus::Failed, None),
        (201, "", FinalStatus::Failed, None),
    ] {
        let (listener, profile) = peer().await;
        let (_, outcome) = use_peer(profile, async {
            let (mut socket, _) = chat(&listener).await;
            if code == 404 {
                socket.reply(code, body).await;
            } else {
                socket.write(format!(
                    "HTTP/1.1 {code} Fixture\r\nLocation: http://{}/redirect\r\nRetry-After: 3600\r\nContent-Length: 100000\r\n\r\nPRIVATE_ERROR",
                    listener.local_addr().unwrap()
                )).await;
                socket.closed().await;
                assert!(pending(listener.accept()).await);
            }
        }).await;
        assert_eq!(outcome.status, status, "{code}");
        assert_eq!(outcome.provider_status, Some(status), "{code}");
        assert_eq!(
            outcome.diagnostics,
            diagnostic.into_iter().collect::<Vec<_>>(),
            "{code}"
        );
        assert!(outcome.text.is_empty());
    }
}

#[tokio::test]
async fn keeps_chat_rejection_when_the_404_body_stalls() {
    let (listener, mut profile) = peer().await;
    profile.limits.no_progress = Duration::from_millis(300);
    let (_, outcome) = use_peer(profile, async {
        let (mut socket, _) = chat(&listener).await;
        socket
            .write("HTTP/1.1 404 Fixture\r\nContent-Length: 64\r\n\r\n")
            .await;
        socket.closed().await;
    })
    .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.provider_status, Some(FinalStatus::Rejected));
    assert_eq!(outcome.diagnostics, [Diagnostic::NoProgressDeadline]);
}

#[tokio::test]
async fn bounds_chat_404_bodies_by_the_wire_limit() {
    let (listener, mut profile) = peer().await;
    let body = r#"{"error":"synthetic missing model"}"#;
    profile.limits.wire_bytes = body.len() - 1;
    let (_, outcome) = use_peer(profile, async {
        let (mut socket, _) = chat(&listener).await;
        socket.reply(404, body).await;
    })
    .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.provider_status, Some(FinalStatus::Rejected));
    assert!(outcome.diagnostics.is_empty());
}

#[tokio::test]
async fn distinguishes_unreachable_interrupted_and_terminal_free_chat() {
    let (listener, profile) = peer().await;
    drop(listener);
    let (_, outcome) = use_peer(profile, async {}).await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.provider_status, None);
    assert_eq!(outcome.diagnostics, [Diagnostic::TransportFailed]);

    for (headers, data, diagnostic) in [
        (None, "", Diagnostic::TransportFailed),
        (
            Some("Transfer-Encoding: chunked\r\n"),
            "23\r\n",
            Diagnostic::TransportFailed,
        ),
        (Some(""), TEXT, Diagnostic::InvalidTerminal),
        (
            Some("Content-Length: 0\r\n"),
            "",
            Diagnostic::InvalidTerminal,
        ),
    ] {
        let (listener, profile) = peer().await;
        let (_, outcome) = use_peer(profile, async {
            // chat() requires the POST to arrive on the existing version connection.
            let (mut socket, _) = chat(&listener).await;
            if let Some(headers) = headers {
                socket
                    .write(format!("HTTP/1.1 200 OK\r\n{headers}\r\n{data}"))
                    .await;
            }
            drop(socket);
            // Keep the listener alive until the outcome is published so a retry
            // would be detected even if it opened a fresh connection.
        })
        .await;
        assert!(pending(listener.accept()).await);
        assert_eq!(outcome.status, FinalStatus::Uncertain);
        assert_eq!(outcome.provider_status, None);
        assert_eq!(outcome.diagnostics, [diagnostic]);
    }
}

#[tokio::test]
async fn treats_connection_refused_after_version_as_post_dispatch_uncertainty() {
    let (listener, profile) = peer().await;
    let (_, outcome) = use_peer(profile, async move {
        let mut socket = accept(&listener).await;
        assert_eq!(
            socket.call().await.unwrap().line,
            "GET /proxy/api/version HTTP/1.1"
        );
        drop(listener);
        socket
            .write(format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{VERSION}",
                VERSION.len(),
            ))
            .await;
    })
    .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.provider_status, None);
    assert_eq!(outcome.diagnostics, [Diagnostic::TransportFailed]);
}

#[tokio::test]
async fn verifies_post_terminal_contract_for_all_terminal_statuses() {
    for (terminal, provider_status) in [
        (DONE, FinalStatus::Completed),
        (LENGTH, FinalStatus::Incomplete),
        (FAILED, FinalStatus::Failed),
    ] {
        for (tail, end, diagnostic, invalidates) in [
            ("", true, None, false),
            ("", false, Some(Diagnostic::TransportFailed), false),
            ("{\n", true, Some(Diagnostic::InvalidTerminal), false),
            ("{}", true, Some(Diagnostic::InvalidTerminal), false),
            (TEXT, true, Some(Diagnostic::InvalidTerminal), true),
            (
                "{\"message\":{\"thinking\":\"hidden\"}}\n",
                true,
                Some(Diagnostic::InvalidTerminal),
                true,
            ),
            (DONE, true, Some(Diagnostic::InvalidTerminal), true),
        ] {
            let (listener, profile) = peer().await;
            let (_, outcome) = use_peer(profile, async {
                let (mut socket, _) = chat(&listener).await;
                socket.stream().await;
                socket.chunk(format!("{terminal}{tail}")).await;
                if end {
                    socket.end().await;
                }
            })
            .await;
            let status = match (provider_status, diagnostic, invalidates) {
                (_, _, true) | (FinalStatus::Completed, Some(Diagnostic::InvalidTerminal), _) => {
                    FinalStatus::Uncertain
                }
                (FinalStatus::Completed, Some(Diagnostic::TransportFailed), _) => {
                    FinalStatus::Failed
                }
                _ => provider_status,
            };
            assert_eq!(outcome.status, status, "{terminal} {tail}");
            assert_eq!(outcome.provider_status, Some(provider_status));
            assert_eq!(
                outcome.diagnostics,
                diagnostic.into_iter().collect::<Vec<_>>()
            );
        }
    }
}

#[tokio::test]
async fn enforces_wire_record_and_result_budgets_without_an_event_reader() {
    for terminal in ["", DONE, LENGTH, FAILED] {
        for diagnostic in [
            Diagnostic::RecordLimit,
            Diagnostic::WireLimit,
            Diagnostic::ResultLimit,
        ] {
            if !terminal.is_empty() && diagnostic == Diagnostic::ResultLimit {
                continue;
            }
            let (listener, mut profile) = peer().await;
            let body = match diagnostic {
                Diagnostic::RecordLimit => {
                    profile.limits.record_bytes = 60;
                    format!("{terminal}{}\n", " ".repeat(61))
                }
                Diagnostic::WireLimit => {
                    profile.limits.wire_bytes = 64;
                    format!("{terminal}{}", "\n".repeat(65 - terminal.len()))
                }
                Diagnostic::ResultLimit => {
                    profile.limits.result_bytes = 5;
                    TEXT.to_owned()
                }
                _ => unreachable!(),
            };
            let (_, outcome) = use_peer(profile, async {
                let (mut socket, _) = chat(&listener).await;
                socket.stream().await;
                socket.chunk(body).await;
                socket.end().await;
            })
            .await;
            let status = match terminal {
                DONE | FAILED => FinalStatus::Failed,
                LENGTH => FinalStatus::Incomplete,
                _ => FinalStatus::Uncertain,
            };
            assert_eq!(outcome.status, status, "{terminal}");
            assert_eq!(outcome.diagnostics, [diagnostic], "{terminal}");
        }
    }

    for chunked in [true, false] {
        let (listener, mut profile) = peer().await;
        profile.limits.record_bytes = 24;
        let (_, outcome) = use_peer(profile, async {
            let (mut socket, _) = chat(&listener).await;
            if chunked {
                socket
                    .write("HTTP/1.1 404 Fixture\r\nTransfer-Encoding: chunked\r\n\r\n")
                    .await;
                socket.chunk("{\"error\":").await;
            } else {
                socket
                    .reply(404, r#"{"error":"over this record limit"}"#)
                    .await;
            }
        })
        .await;
        assert_eq!(outcome.status, FinalStatus::Rejected);
        assert_eq!(outcome.provider_status, Some(FinalStatus::Rejected));
        assert!(outcome.diagnostics.is_empty());
    }
}

#[tokio::test]
async fn preserves_the_text_prefix_during_result_limit_reconciliation() {
    let (listener, mut profile) = peer().await;
    profile.limits.result_bytes = 5;
    let frames = format!(
        "{{\"message\":{{\"content\":\"ab\"}}}}\n{TEXT}{{\"message\":{{\"content\":\"cd\"}}}}\n{DONE}"
    );
    let (_, outcome) = use_peer(profile, async {
        let (mut socket, _) = chat(&listener).await;
        socket.reply(200, &frames).await;
    })
    .await;
    assert_eq!(outcome.text, "ab");
    assert_eq!(outcome.status, FinalStatus::Failed);
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    assert_eq!(outcome.diagnostics, [Diagnostic::ResultLimit]);
}

#[tokio::test]
async fn bounds_http_json_even_when_data_arrives_in_chunks() {
    let body = r#"{"message":{"content":"one shot"},"done":true}"#;
    for limit in [body.len(), body.len() - 1] {
        let (listener, _) = peer().await;
        let server = async {
            let mut socket = accept(&listener).await;
            socket.call().await.unwrap();
            socket.stream().await;
            let (start, rest) = body.split_at(7);
            socket.chunk(start).await;
            socket.chunk(rest).await;
            socket.end().await;
        };
        let caller = async {
            let url = format!("http://{}", listener.local_addr().unwrap());
            let mut response = reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(url)
                .send()
                .await
                .unwrap();
            let result = http_json(&mut response, limit).await;
            if limit == body.len() {
                assert_eq!(result.unwrap()["done"], true);
            } else {
                assert_eq!(result, Err(Diagnostic::WireLimit));
            }
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn waiting_for_chat_headers_uses_wall_and_progress_deadlines() {
    let startup = Duration::from_millis(100);
    let longer = startup * 3;
    for deadline in [
        None,
        Some(Diagnostic::WallDeadline),
        Some(Diagnostic::NoProgressDeadline),
    ] {
        let (listener, mut profile) = peer().await;
        profile.limits.startup = startup;
        match deadline {
            Some(Diagnostic::WallDeadline) => profile.limits.wall_time.default = longer,
            Some(Diagnostic::NoProgressDeadline) => profile.limits.no_progress = longer,
            _ => {}
        }
        let (_, outcome) = use_peer(profile, async {
            let (mut socket, _) = chat(&listener).await;
            assert!(timeout(startup, socket.closed()).await.is_err());
            if deadline.is_some() {
                socket.closed().await;
            } else {
                socket.reply(200, DONE).await;
            }
        })
        .await;
        if let Some(deadline) = deadline {
            assert_eq!(outcome.status, FinalStatus::Uncertain);
            assert_eq!(outcome.provider_status, None);
            assert_eq!(outcome.diagnostics, [deadline]);
        } else {
            assert_eq!(outcome.status, FinalStatus::Completed);
            assert!(outcome.diagnostics.is_empty());
        }
    }
}

#[tokio::test]
async fn cancels_before_headers_and_mid_body_and_keeps_other_stream_live() {
    for before_headers in [true, false] {
        let (listener, profile) = peer().await;
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let server = async {
            let (mut first, first_call) = chat(&listener).await;
            assert_eq!(first_call.json()["messages"][0]["content"], "first");
            if !before_headers {
                first.stream().await;
                first.chunk(TEXT).await;
            }
            ready_tx.send(()).unwrap();
            let (mut second, second_call) = chat(&listener).await;
            assert_eq!(second_call.json()["messages"][0]["content"], "second");
            second.stream().await;
            second.chunk(TEXT).await;
            first.closed().await;
            second.chunk(DONE).await;
            second.end().await;
        };
        let caller = async {
            let client = Client::new();
            let first = client
                .run(profile.clone(), Request::text("first"))
                .await
                .unwrap();
            ready_rx.await.unwrap();
            if !before_headers {
                assert_eq!(
                    first.events().unwrap().recv().await,
                    Some(crate::Event::Text("answer".into()))
                );
            }
            let second = client.run(profile, Request::text("second")).await.unwrap();
            // Wait until the second chat has been sent while the first is still open.
            assert_eq!(
                second.events().unwrap().recv().await,
                Some(crate::Event::Text("answer".into()))
            );
            let (cancelled, completed) = tokio::join!(first.cancel(), second.result());
            assert_eq!(cancelled.status, FinalStatus::Uncertain);
            assert_eq!(first.result().await.provider_status, None);
            assert_eq!(completed.status, FinalStatus::Completed);
            assert_eq!(completed.text, "answer");
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn terminal_before_stop_needs_clean_eof_for_completion() {
    let no_progress = Duration::from_millis(100);
    for (terminal, provider_status) in [
        (DONE, FinalStatus::Completed),
        (LENGTH, FinalStatus::Incomplete),
        (FAILED, FinalStatus::Failed),
    ] {
        for clean in [true, false] {
            let (listener, mut profile) = peer().await;
            profile.limits.no_progress = no_progress;
            profile.limits.stop_wait.default = no_progress * 4;
            let (_, outcome) = use_peer(profile, async {
                let (mut socket, _) = chat(&listener).await;
                socket.stream().await;
                socket.chunk(terminal).await;
                if clean {
                    assert!(timeout(no_progress * 2, socket.closed()).await.is_err());
                    socket.end().await;
                } else {
                    socket.closed().await;
                }
            })
            .await;
            assert_eq!(outcome.provider_status, Some(provider_status));
            let mut diagnostics = vec![Diagnostic::NoProgressDeadline];
            let mut status = provider_status;
            if !clean && provider_status == FinalStatus::Completed {
                diagnostics.push(Diagnostic::InvalidTerminal);
                status = FinalStatus::Uncertain;
            }
            assert_eq!(outcome.diagnostics, diagnostics);
            assert_eq!(outcome.status, status);
        }
    }
}

#[tokio::test]
async fn unpolled_and_dropped_reads_resume_the_same_http_exchange() {
    let (listener, profile) = peer().await;
    let (ready, ready_rx) = tokio::sync::oneshot::channel();
    let (headers, headers_rx) = tokio::sync::oneshot::channel();
    let (dispatched, dispatched_rx) = tokio::sync::oneshot::channel();
    let (body, body_rx) = tokio::sync::oneshot::channel();
    let (terminal, terminal_rx) = tokio::sync::oneshot::channel();
    let (replied, replied_rx) = tokio::sync::oneshot::channel();
    let server = async {
        let mut socket = accept(&listener).await;
        assert_eq!(
            socket.call().await.unwrap().line,
            "GET /proxy/api/version HTTP/1.1"
        );
        socket.reply(200, VERSION).await;
        ready_rx.await.unwrap();
        assert!(pending(socket.call()).await);
        assert!(pending(listener.accept()).await);
        headers.send(()).unwrap();
        assert_eq!(
            socket.call().await.unwrap().line,
            "POST /proxy/api/chat HTTP/1.1"
        );
        dispatched.send(()).unwrap();
        body_rx.await.unwrap();
        socket.stream().await;
        terminal_rx.await.unwrap();
        socket.chunk(TEXT).await;
        socket.chunk(DONE).await;
        replied_rx.await.unwrap();
        socket.end().await;
        socket.closed().await;
        assert!(pending(listener.accept()).await);
    };
    let caller = async {
        let connector = Ollama::new(None);
        let work = Turn {
            profile: ResolvedProfile::resolve(&profile).unwrap(),
            shape: crate::runtime::TurnShape::new(
                &Request::text("fixture"),
                crate::runtime::Mode::OneShot,
                false,
            ),
            request: Request::text("fixture"),
            model: profile.model,
            operation_id: 37,
            native_session: None,
            compact: false,
            audio: None,
        };
        let mut exchange = connector.open(work).await.unwrap();
        drop(exchange.next());
        ready.send(()).unwrap();
        headers_rx.await.unwrap();
        tokio::select! {
            biased;
            received = dispatched_rx => received.unwrap(),
            _ = exchange.next() => panic!("chat headers arrived before the peer sent them"),
        }
        body.send(()).unwrap();
        let accepted = exchange.next().await.unwrap().unwrap();
        assert!(matches!(accepted.kind, ConnectorEventKind::Accepted));
        assert!(pending(exchange.next()).await);
        terminal.send(()).unwrap();
        let text = exchange.next().await.unwrap().unwrap();
        assert!(matches!(text.kind, ConnectorEventKind::Text(text) if text == "answer"));
        let done = exchange.next().await.unwrap().unwrap();
        assert!(matches!(
            done.kind,
            ConnectorEventKind::Terminal {
                operation_id: 37,
                status: FinalStatus::Completed,
                ..
            }
        ));
        exchange.stop().await;
        assert!(pending(exchange.next()).await);
        replied.send(()).unwrap();
        assert!(exchange.next().await.unwrap().is_none());
        assert!(exchange.cleanup().await);
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();
}

fn credential(profile: &mut Profile) -> &mut OllamaConfig {
    let ConnectorConfig::Ollama(config) = &mut profile.config else {
        unreachable!()
    };
    config.credential = Some(CredentialRef("fixture-reference".into()));
    config
}

struct Secrets {
    remaining: Mutex<VecDeque<Result<Secret, CredentialError>>>,
    lookups: AtomicUsize,
}

impl Secrets {
    fn new(secrets: impl IntoIterator<Item = Result<Secret, CredentialError>>) -> Arc<Self> {
        Arc::new(Self {
            remaining: Mutex::new(secrets.into_iter().collect()),
            lookups: AtomicUsize::new(0),
        })
    }
}

impl CredentialResolver for Secrets {
    fn resolve<'a>(
        &'a self,
        reference: &'a CredentialRef,
    ) -> Task<'a, Result<Secret, CredentialError>> {
        Box::pin(async move {
            assert_eq!(reference.0, "fixture-reference");
            self.lookups.fetch_add(1, Ordering::Relaxed);
            self.remaining
                .lock()
                .unwrap()
                .pop_front()
                .expect("unscripted lookup")
        })
    }
}

#[tokio::test]
async fn resolves_a_fresh_sensitive_credential_per_operation_or_check() {
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    let secrets = Secrets::new(["one", "two", "three"].map(|value| Ok(Secret::new(value))));
    let server = async {
        let mut socket = accept(&listener).await;
        for (path, bearer) in [
            ("chat", "Bearer one"),
            ("chat", "Bearer two"),
            ("show", "Bearer three"),
        ] {
            let version = socket.call().await.unwrap();
            assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
            assert_eq!(version.header("authorization"), Some(bearer));
            socket.reply(200, VERSION).await;
            let call = socket.call().await.unwrap();
            assert_eq!(call.line, format!("POST /proxy/api/{path} HTTP/1.1"));
            assert_eq!(call.header("authorization"), Some(bearer));
            if path == "show" {
                assert_eq!(call.json(), json!({"model":"default"}));
                socket.reply(200, "{}").await;
            } else {
                socket.reply(200, DONE).await;
            }
        }
    };
    let caller = async {
        let client = Client::with_credentials(secrets.clone());
        for client in [client.clone(), client.clone()] {
            let outcome = client
                .run(profile.clone(), Request::text("fixture"))
                .await
                .unwrap()
                .result()
                .await;
            assert_eq!(outcome.status, FinalStatus::Completed);
        }
        let report = client.check(&profile).await;
        assert_eq!(report.authentication, StageStatus::Unknown);
        assert_eq!(report.model, StageStatus::Passed);
        assert_eq!(report.tools, StageStatus::Inapplicable);
        assert_eq!(secrets.lookups.load(Ordering::Relaxed), 3);
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();

    let secrets = Secrets::new([Ok(Secret::new("sensitive"))]);
    let connector = Ollama::new(Some(secrets));
    let profile = ResolvedProfile::resolve(&profile).unwrap();
    let endpoint = connector.endpoint(&profile).await.unwrap();
    let request = endpoint.post("chat", "{}".into()).build().unwrap();
    assert!(request.headers()[AUTHORIZATION].is_sensitive());
}

#[tokio::test]
async fn fails_missing_or_invalid_credentials_before_using_the_network() {
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    for bad_secret in [
        None,
        Some(Err(CredentialError)),
        Some(Ok(Secret::new(""))),
        Some(Ok(Secret::new(" \t "))),
        Some(Ok(Secret::new("a\nb"))),
        Some(Ok(Secret::new("a\0b"))),
    ] {
        let client = if let Some(result) = bad_secret {
            let again = match &result {
                Ok(secret) => Ok(Secret::new(&secret.0)),
                Err(error) => Err(*error),
            };
            Client::with_credentials(Secrets::new([result, again]))
        } else {
            Client::new()
        };
        let outcome = client
            .run(profile.clone(), Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Rejected);
        assert_eq!(outcome.provider_status, None);
        assert_eq!(outcome.diagnostics, [Diagnostic::CredentialUnavailable]);
        let report = client.check(&profile).await;
        assert_eq!(report.configuration, StageStatus::Passed);
        assert_eq!(report.authentication, StageStatus::Failed);
        assert_eq!(report.transport, StageStatus::Unknown);
    }
    assert!(pending(listener.accept()).await);
}

#[tokio::test]
async fn checks_loopback_before_resolution_and_skips_lookup_without_a_reference() {
    let secrets = Secrets::new([]);
    let client = Client::with_credentials(secrets.clone());
    for host in ["localhost", "local.test", "192.0.2.1", "[::ffff:127.0.0.1]"] {
        let (_, mut profile) = peer().await;
        credential(&mut profile).endpoint = format!("http://{host}");
        assert!(matches!(
            client.run(profile.clone(), Request::text("fixture")).await,
            Err(Error::InvalidProfile)
        ));
        assert_eq!(
            client.check(&profile).await.configuration,
            StageStatus::Failed
        );
    }
    let (listener, profile) = peer().await;
    let server = async {
        let (mut socket, call) = chat(&listener).await;
        assert_eq!(call.header("authorization"), None);
        socket.reply(200, DONE).await;
    };
    let caller = async {
        let outcome = client
            .run(profile, Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed);
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();
    assert_eq!(secrets.lookups.load(Ordering::Relaxed), 0);
}

struct StalledResolver {
    started: tokio::sync::Notify,
    dropped: AtomicUsize,
}

#[tokio::test]
async fn reports_401_and_403_with_a_resolved_credential() {
    for code in [401, 403] {
        let (listener, mut profile) = peer().await;
        credential(&mut profile);
        let secrets = Secrets::new((0..2).map(|_| Ok(Secret::new("fixture-token"))));
        let client = Client::with_credentials(secrets.clone());
        let server = async {
            let mut socket = accept(&listener).await;
            for route in ["chat", "show"] {
                let version = socket.call().await.unwrap();
                assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
                assert_eq!(
                    version.header("authorization"),
                    Some("Bearer fixture-token")
                );
                socket.reply(200, VERSION).await;
                let rejected = socket.call().await.unwrap();
                assert_eq!(rejected.line, format!("POST /proxy/api/{route} HTTP/1.1"));
                assert_eq!(
                    rejected.header("authorization"),
                    Some("Bearer fixture-token")
                );
                socket.reply(code, "").await;
            }
        };
        let caller = async {
            let outcome = client
                .run(profile.clone(), Request::text("fixture"))
                .await
                .unwrap()
                .result()
                .await;
            assert_eq!(outcome.status, FinalStatus::Rejected);
            assert_eq!(outcome.provider_status, Some(FinalStatus::Rejected));
            assert_eq!(outcome.diagnostics, [Diagnostic::AuthenticationFailed]);
            let report = client.check(&profile).await;
            assert_eq!(report.transport, StageStatus::Passed);
            assert_eq!(report.authentication, StageStatus::Failed);
            assert_eq!(report.model, StageStatus::Unknown);
            assert_eq!(secrets.lookups.load(Ordering::Relaxed), 2);
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

impl CredentialResolver for StalledResolver {
    fn resolve<'a>(&'a self, _: &'a CredentialRef) -> Task<'a, Result<Secret, CredentialError>> {
        struct Lookup<'a>(&'a AtomicUsize);
        impl Drop for Lookup<'_> {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
        Box::pin(async {
            let _lookup = Lookup(&self.dropped);
            self.started.notify_one();
            std::future::pending().await
        })
    }
}

#[tokio::test]
async fn drops_inflight_credential_lookups_on_cancel_and_timeout() {
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    let resolver = Arc::new(StalledResolver {
        started: tokio::sync::Notify::new(),
        dropped: AtomicUsize::new(0),
    });
    let client = Client::with_credentials(resolver.clone());
    let operation = client
        .run(profile.clone(), Request::text("fixture"))
        .await
        .unwrap();
    timeout(TEST_TIMEOUT, resolver.started.notified())
        .await
        .unwrap();
    assert_eq!(operation.cancel().await.status, FinalStatus::Cancelled);
    assert_eq!(operation.result().await.provider_status, None);
    assert_eq!(resolver.dropped.load(Ordering::Relaxed), 1);

    profile.limits.startup = Duration::from_millis(50);
    let outcome = client
        .run(profile.clone(), Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Rejected);
    assert_eq!(outcome.provider_status, None);
    assert_eq!(outcome.diagnostics, [Diagnostic::StartupDeadline]);
    assert_eq!(resolver.dropped.load(Ordering::Relaxed), 2);

    let report = client.check(&profile).await;
    assert_eq!(report.configuration, StageStatus::Passed);
    assert_eq!(report.authentication, StageStatus::Unknown);
    assert_eq!(report.transport, StageStatus::Unknown);
    assert_eq!(report.model, StageStatus::Unknown);
    assert_eq!(report.inference, StageStatus::Unknown);
    assert_eq!(resolver.dropped.load(Ordering::Relaxed), 3);
    assert!(pending(listener.accept()).await);
}

#[test]
fn ignores_environment_proxies() {
    let trap = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("http://{}", trap.local_addr().unwrap());
    crate::testing::run_isolated_test(
        "connector::ollama::tests::uses_peer_with_proxy_environment",
        &[
            ("HTTP_PROXY", &proxy),
            ("http_proxy", &proxy),
            ("ALL_PROXY", &proxy),
            ("all_proxy", &proxy),
            ("NO_PROXY", ""),
            ("no_proxy", ""),
        ],
    );
    trap.set_nonblocking(true).unwrap();
    assert!(matches!(trap.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock));
}

#[tokio::test]
#[ignore = "run in isolation by ignores_environment_proxies"]
async fn uses_peer_with_proxy_environment() {
    assert!(!std::env::var("HTTP_PROXY").unwrap().is_empty());
    assert_eq!(stream_result(DONE).await.status, FinalStatus::Completed);
}

#[test]
fn redacts_ollama_secrets_inputs_and_outputs() {
    crate::testing::run_isolated_test("connector::ollama::tests::capture_ollama_logs", &[]);
}

#[tokio::test]
#[ignore = "run in isolation by redacts_ollama_secrets_inputs_and_outputs"]
async fn capture_ollama_logs() {
    const PROMPT: &str = "PRIVATE_OLLAMA_PROMPT";
    const OUTPUT: &str = "PRIVATE_OLLAMA_RESULT";
    const TOKEN: &str = "PRIVATE_OLLAMA_TOKEN";
    const ERROR: &str = "PRIVATE_OLLAMA_SERVER_ERROR";
    const THINKING: &str = "PRIVATE_OLLAMA_THINKING";
    let logs = crate::testing::capture_logs();
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    let server = async {
        let mut socket = accept(&listener).await;
        for missing in [false, true] {
            let version = socket.call().await.unwrap();
            assert_eq!(
                version.header("authorization"),
                Some(format!("Bearer {TOKEN}").as_str())
            );
            socket.reply(200, VERSION).await;
            let chat = socket.call().await.unwrap();
            assert_eq!(
                chat.header("authorization"),
                Some(format!("Bearer {TOKEN}").as_str())
            );
            assert_eq!(chat.json()["messages"][0]["content"], PROMPT);
            if missing {
                socket.reply(404, &json!({"error":ERROR}).to_string()).await;
            } else {
                socket.reply(200, &format!("{{\"message\":{{\"content\":\"{OUTPUT}\",\"thinking\":\"{THINKING}\"}}}}\n{DONE}")).await;
            }
        }
    };
    let caller = async {
        let sentinels = [PROMPT, OUTPUT, TOKEN, ERROR, THINKING];
        let check_formatted = |formatted: String| {
            for sentinel in sentinels {
                assert!(!formatted.contains(sentinel));
            }
        };
        let secret = Secret::new(TOKEN);
        check_formatted(format!("{secret:?} {CredentialError:?} {CredentialError}"));
        let client = Client::with_credentials(Secrets::new([Ok(secret), Ok(Secret::new(TOKEN))]));
        for missing in [false, true] {
            let request = Request::text(PROMPT);
            check_formatted(format!("{request:?}"));
            let operation = client.run(profile.clone(), request).await.unwrap();
            let mut events = operation.events().unwrap();
            if !missing {
                assert_eq!(events.recv().await, Some(crate::Event::Progress));
                let event = events.recv().await.unwrap();
                assert_eq!(event, crate::Event::Text(OUTPUT.into()));
                check_formatted(format!("{event:?}"));
            }
            let outcome = operation.result().await;
            if missing {
                assert_eq!(outcome.diagnostics, [Diagnostic::ModelUnavailable]);
                assert_eq!(outcome.status, FinalStatus::Rejected);
                assert!(outcome.text.is_empty());
            } else {
                assert_eq!(outcome.status, FinalStatus::Completed);
                assert_eq!(outcome.text, OUTPUT);
            }
            check_formatted(format!("{outcome:#?}"));
        }
        let logs = logs.lock().unwrap();
        assert!(logs.contains("connector operation finalized"));
        assert!(logs.contains("Completed"));
        assert!(logs.contains("ModelUnavailable"));
        check_formatted(logs.clone());
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();
}

#[tokio::test]
async fn version_failure_short_circuits_chat_and_readiness() {
    for (code, body, diagnostic, transport, authentication) in [
        (
            401,
            "",
            Diagnostic::AuthenticationFailed,
            StageStatus::Unknown,
            StageStatus::Failed,
        ),
        (
            403,
            "",
            Diagnostic::AuthenticationFailed,
            StageStatus::Unknown,
            StageStatus::Failed,
        ),
        (
            429,
            "",
            Diagnostic::RateLimited,
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (
            302,
            "",
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            503,
            "",
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            "not JSON",
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            r#"{"version":"1","error":"bad"}"#,
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            r#"{"version":""}"#,
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            r#"{"version":123}"#,
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            "[]",
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            200,
            r#"{"version":"over the fixture version size limit"}"#,
            Diagnostic::TransportFailed,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
    ] {
        let (listener, mut profile) = peer().await;
        profile.limits.wire_bytes = 32;
        let server = async {
            for _ in 0..2 {
                let mut socket = accept(&listener).await;
                assert_eq!(
                    socket.call().await.unwrap().line,
                    "GET /proxy/api/version HTTP/1.1"
                );
                socket.reply(code, body).await;
                socket.closed().await;
            }
        };
        let caller = async {
            let report = Client::new().check(&profile).await;
            assert_eq!(report.configuration, StageStatus::Passed);
            assert_eq!(report.transport, transport, "{code} {body}");
            assert_eq!(report.authentication, authentication);
            assert_eq!(report.model, StageStatus::Unknown);
            assert_eq!(report.inference, StageStatus::Unknown);
            assert_eq!(report.provider_version, None);
            assert_eq!(report.capabilities.len(), 5);
            assert!(
                report
                    .capabilities
                    .iter()
                    .all(|(_, status)| *status == CapabilityStatus::Unknown)
            );
            let outcome = Client::new()
                .run(profile, Request::text("fixture"))
                .await
                .unwrap()
                .result()
                .await;
            assert_eq!(outcome.status, FinalStatus::Rejected, "{code} {body}");
            assert_eq!(outcome.provider_status, None);
            assert_eq!(outcome.diagnostics, [diagnostic]);
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
    let (listener, profile) = peer().await;
    drop(listener);
    let report = Client::new().check(&profile).await;
    assert_eq!(report.configuration, StageStatus::Passed);
    assert_eq!(report.transport, StageStatus::Failed);
    assert_eq!(report.authentication, StageStatus::Inapplicable);
    assert_eq!(report.model, StageStatus::Unknown);
}

#[tokio::test]
async fn reports_model_readiness_without_chat_with_bounded_metadata() {
    for (code, body, model, auth) in [
        (200, "{}", StageStatus::Passed, StageStatus::Inapplicable),
        (
            200,
            r#"{"error":"bad"}"#,
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (200, "[{}]", StageStatus::Unknown, StageStatus::Inapplicable),
        (
            200,
            "invalid JSON",
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (
            200,
            r#"{"metadata":"too large for the wire limit"}"#,
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (
            404,
            r#"{"error":"missing"}"#,
            StageStatus::Failed,
            StageStatus::Inapplicable,
        ),
        (
            404,
            r#"{"error":"too large for the wire limit"}"#,
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (
            404,
            r#"{"error":123}"#,
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (
            404,
            "generic error",
            StageStatus::Unknown,
            StageStatus::Inapplicable,
        ),
        (401, "", StageStatus::Unknown, StageStatus::Failed),
        (403, "", StageStatus::Unknown, StageStatus::Failed),
        (429, "", StageStatus::Unknown, StageStatus::Inapplicable),
        (503, "", StageStatus::Unknown, StageStatus::Inapplicable),
    ] {
        let (listener, mut profile) = peer().await;
        profile.limits.wire_bytes = 24;
        let server = async {
            let mut socket = accept(&listener).await;
            let request = socket.call().await.unwrap();
            assert_eq!(request.line, "GET /proxy/api/version HTTP/1.1");
            assert!(request.header("authorization").is_none());
            socket.reply(200, VERSION).await;
            let show = socket.call().await.unwrap();
            assert_eq!(show.line, "POST /proxy/api/show HTTP/1.1");
            assert!(show.header("authorization").is_none());
            assert_eq!(show.json(), json!({"model":"default"}));
            socket.reply(code, body).await;
            socket.closed().await;
            assert!(pending(listener.accept()).await);
        };
        let caller = async {
            let report = Client::new().check(&profile).await;
            assert_eq!(report.configuration, StageStatus::Passed);
            assert_eq!(report.transport, StageStatus::Passed);
            assert_eq!(report.authentication, auth);
            assert_eq!(report.model, model, "{code} {body}");
            assert_eq!(report.inference, StageStatus::Unknown);
            assert_eq!(report.provider_version.as_deref(), Some("fixture"));
            assert_eq!(
                report.capabilities,
                [
                    (Capability::StructuredOutput, CapabilityStatus::Unknown),
                    (Capability::ImageInput, CapabilityStatus::Unknown),
                    (Capability::NativeSession, CapabilityStatus::Unsupported),
                    (Capability::Compaction, CapabilityStatus::Unsupported),
                    (Capability::Cancellation, CapabilityStatus::Unknown),
                ]
            );
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn rejects_optional_capabilities_and_native_sessions_without_chat() {
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    let server = async {
        let mut socket = accept(&listener).await;
        for _ in 0..3 {
            let version = socket.call().await.unwrap();
            assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
            assert_eq!(version.header("authorization"), Some("Bearer test"));
            socket.reply(200, VERSION).await;
            let show = socket.call().await.unwrap();
            assert_eq!(show.line, "POST /proxy/api/show HTTP/1.1");
            assert_eq!(show.header("authorization"), Some("Bearer test"));
            assert_eq!(show.json(), json!({"model":"default"}));
            socket.reply(200, "{}").await;
        }
        socket.closed().await;
        assert!(pending(listener.accept()).await);
    };
    let caller = async {
        let secrets = Secrets::new((0..3).map(|_| Ok(Secret::new("test"))));
        let client = Client::with_credentials(secrets.clone());
        let requests = [
            (
                Request {
                    output: OutputMode::JsonSchema(json!({"type":"object"})),
                    ..Request::text("fixture")
                },
                Capability::StructuredOutput,
            ),
            (
                Request {
                    messages: vec![Message {
                        role: Role::User,
                        parts: vec![
                            Part::Text("fixture".into()),
                            Part::Image {
                                media_type: "image/png".into(),
                                bytes: crate::media::RED_PNG.to_vec(),
                            },
                        ],
                    }],
                    ..Request::default()
                },
                Capability::ImageInput,
            ),
        ];
        for (request, capability) in requests {
            assert!(matches!(client.run(profile.clone(), request).await,
                Err(Error::CapabilityUnavailable(actual)) if actual == capability));
        }
        assert!(matches!(
            client
                .start_session(profile.clone(), crate::SessionOptions::default())
                .await,
            Err(Error::CapabilityUnavailable(Capability::NativeSession))
        ));
        assert!(matches!(
            client
                .start_session(
                    profile.clone(),
                    crate::SessionOptions {
                        persistent: true,
                        ..Default::default()
                    }
                )
                .await,
            Err(Error::SessionUnavailable)
        ));
        let handle = crate::SessionHandle {
            owner: client.test_handle_owner(),
            scope: ResolvedProfile::resolve(&profile).unwrap().scope,
            profile_default: profile.model.clone(),
            model: None,
            identity: crate::session::SessionIdentity::Loaded("fixture".into()),
        };
        let mut changed = profile.clone();
        changed.revision += 1;
        assert!(matches!(
            client.resume_session(changed, handle.clone()).await,
            Err(Error::SessionScopeMismatch)
        ));
        assert!(matches!(
            client.resume_session(profile, handle).await,
            Err(Error::SessionUnavailable)
        ));
        assert_eq!(secrets.lookups.load(Ordering::Relaxed), 3);
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();
}

#[tokio::test]
async fn handles_client_construction_failure_without_dispatch() {
    let (listener, profile) = peer().await;
    let profile = ResolvedProfile::resolve(&profile).unwrap();
    let connector = Ollama {
        local_client: None,
        client: None,
        resolver: None,
        reference_endpoint: None,
    };
    let report = connector.check(&profile).await.report;
    assert_eq!(report.transport, StageStatus::Failed);
    assert_eq!(report.authentication, StageStatus::Inapplicable);
    let work = Turn {
        model: profile.profile.model.clone(),
        profile,
        shape: crate::runtime::TurnShape::new(
            &Request::text("fixture"),
            crate::runtime::Mode::OneShot,
            false,
        ),
        request: Request::text("fixture"),
        operation_id: 0,
        native_session: None,
        compact: false,
        audio: None,
    };
    assert!(matches!(
        connector.open(work).await,
        Err(Diagnostic::TransportFailed)
    ));
    assert!(pending(listener.accept()).await);
}

#[tokio::test]
async fn qualifies_selected_png_model_and_rechecks_the_endpoint() {
    const MODEL: &str = "qwen3.6:35b-a3b";
    const QUALIFIED: &str = r#"{"version":"0.40.3"}"#;
    const VISION: &str = r#"{"capabilities":["completion","vision"]}"#;
    for (startup_version, startup_show) in [
        (QUALIFIED, VISION),
        (VERSION, VISION),
        (QUALIFIED, "{}"),
        (QUALIFIED, r#"{"capabilities":["completion"]}"#),
        (
            QUALIFIED,
            r#"{"error":"missing","capabilities":["vision"]}"#,
        ),
    ] {
        let (listener, mut profile) = peer().await;
        let resolved = ResolvedProfile::resolve(&profile).unwrap();
        let ConnectorConfig::Ollama(config) = resolved.profile.config else {
            unreachable!()
        };
        let mut connector = Ollama::new(None);
        connector.reference_endpoint = Some(config.endpoint);
        let client = crate::Client::test_connector(connector);
        let server = async {
            let mut socket = accept(&listener).await;
            for (model, show_body) in [("unqualified", VISION), (MODEL, "{}"), (MODEL, VISION)] {
                let version = socket.call().await.unwrap();
                assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
                socket.reply(200, QUALIFIED).await;
                let show = socket.call().await.unwrap();
                assert_eq!(show.line, "POST /proxy/api/show HTTP/1.1");
                assert_eq!(show.json(), json!({"model":model}));
                socket.reply(200, show_body).await;
            }
            let version = socket.call().await.unwrap();
            assert_eq!(version.line, "GET /proxy/api/version HTTP/1.1");
            socket.reply(200, startup_version).await;
            if startup_version == QUALIFIED {
                let show = socket.call().await.unwrap();
                assert_eq!(show.line, "POST /proxy/api/show HTTP/1.1");
                assert_eq!(show.json(), json!({"model":MODEL}));
                socket.reply(200, startup_show).await;
            }
            if startup_version == QUALIFIED && startup_show == VISION {
                let chat = socket.call().await.unwrap();
                assert_eq!(chat.line, "POST /proxy/api/chat HTTP/1.1");
                assert_eq!(chat.json()["model"], MODEL);
                assert_eq!(chat.json()["messages"][0]["content"], "synthetic");
                assert_eq!(
                    chat.json()["messages"][0]["images"][0],
                    crate::media::base64(crate::media::RED_PNG)
                );
                socket.stream().await;
                socket
                    .chunk(format!(
                        "{{\"done\":true,\"done_reason\":\"stop\",\"model\":\"{MODEL}\"}}\n"
                    ))
                    .await;
                socket.end().await;
            } else {
                socket.closed().await;
                assert!(pending(listener.accept()).await);
            }
        };
        let caller = async move {
            profile.model = MODEL.into();
            let mut request = Request::text("synthetic");
            request.messages[0]
                .parts
                .push(Part::png(crate::media::RED_PNG).unwrap());
            request.model = Some("unqualified".into());
            assert_eq!(
                client.run(profile.clone(), request.clone()).await.err(),
                Some(Error::CapabilityUnavailable(Capability::ImageInput))
            );
            profile.model = "unqualified".into();
            request.model = Some(MODEL.into());
            assert_eq!(
                client.run(profile.clone(), request.clone()).await.err(),
                Some(Error::CapabilityUnavailable(Capability::ImageInput))
            );
            let result = client.run(profile, request).await.unwrap().result().await;
            if startup_version == QUALIFIED && startup_show == VISION {
                assert_eq!(result.status, FinalStatus::Completed, "{result:?}");
                assert_eq!(result.effective_model.as_deref(), Some(MODEL));
            } else {
                assert_eq!(result.status, FinalStatus::Rejected);
                assert_eq!(result.diagnostics, [Diagnostic::CapabilityUnverified]);
            }
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[test]
fn validates_ollama_image_layout_and_encoded_body() {
    let profile = Profile {
        id: "image-fixture".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: "http://127.0.0.1:8186".into(),
            credential: None,
        }),
        limits: Limits::default(),
    };
    let mut request = Request::text("fixture");
    request.messages[0].parts.push(Part::Image {
        media_type: "image/png".into(),
        bytes: crate::media::RED_PNG.to_vec(),
    });
    let mut work = Turn {
        profile: ResolvedProfile::resolve(&profile).unwrap(),
        shape: crate::runtime::TurnShape::new(&request, crate::runtime::Mode::OneShot, false),
        request,
        model: profile.model,
        operation_id: 1,
        native_session: None,
        compact: false,
        audio: None,
    };
    let image = image_input(&work.request).unwrap().unwrap();
    let body = chat_body(&work, Some(image)).unwrap();
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        json["messages"][0]["images"],
        json!([crate::media::base64(image)])
    );
    work.profile.profile.limits.request_bytes = body.len() - 1;
    assert_eq!(
        chat_body(&work, image_input(&work.request).unwrap()),
        Err(Diagnostic::RequestLimit)
    );
    let parts = &mut work.request.messages[0].parts;
    parts.swap(0, 1);
    assert_eq!(
        image_input(&work.request),
        Err(Diagnostic::CapabilityUnverified)
    );
    let parts = &mut work.request.messages[0].parts;
    parts.swap(0, 1);
    let Part::Image { bytes, .. } = &mut parts[1] else {
        unreachable!()
    };
    bytes.truncate(8);
    assert_eq!(
        image_input(&work.request),
        Err(Diagnostic::CapabilityUnverified)
    );
    work.request.messages[0].parts[1] = Part::webp(LOCAL_WEBP).unwrap();
    assert_eq!(image_input(&work.request), Ok(Some(LOCAL_WEBP)));
}

#[test]
fn ollama_image_output_requires_a_consistent_reported_model() {
    let mut chat = OllamaExchange {
        state: ChatState::Closed,
        required_model: Some("qualified".into()),
        reported_model: None,
        model_unverified: false,
        operation_id: 1,
        error_body_limit: 1024,
        decoder: WireRecordDecoder::new(1024, 1024),
        pending_bytes: Vec::new(),
        offset: 0,
        records: VecDeque::new(),
        terminal: false,
        stopping: false,
    };
    chat.decode(br#"{"model":"unqualified","message":{"content":"text"}}"#)
        .unwrap();
    assert!(matches!(
        chat.records.pop_front().unwrap().unwrap().kind,
        ConnectorEventKind::Model(model) if model == "unqualified"
    ));
    chat.decode(br#"{"model":"qualified","done":true,"done_reason":"stop"}"#)
        .unwrap();
    let terminal = chat.records.pop_back().unwrap().unwrap();
    assert!(matches!(
        terminal.kind,
        ConnectorEventKind::Terminal {
            status: FinalStatus::Completed,
            diagnostic: Some(Diagnostic::ModelUnavailable),
            ..
        }
    ));
}

const LOCAL_MODEL: &str = "qwen3.6:35b-a3b";
const LOCAL_JPEG: &[u8] = include_bytes!("../../../tests/fixtures/ollama/red-circle.jpg");
const LOCAL_WEBP: &[u8] = include_bytes!("../../../tests/fixtures/ollama/red-circle.webp");

async fn local_peer() -> (TcpListener, Profile) {
    let (listener, mut profile) = peer().await;
    profile.model = LOCAL_MODEL.to_owned();
    profile.config = ConnectorConfig::OllamaLocal {
        endpoint: format!("http://{}", listener.local_addr().unwrap()),
    };
    (listener, profile)
}

fn local_request() -> Request {
    let mut request = Request::text("synthetic");
    request.options = ProviderOptions::OllamaLocal(OllamaLocalOptions {
        num_ctx: 8192,
        keep_alive: -1,
        think: false,
        reasoning_effort: None,
        prediction_limit: 300,
        temperature: 0.2,
    });
    request
}

fn local_caption(bytes: &[u8], media_type: &str) -> Request {
    let mut request = local_request();
    request.messages[0].parts.push(Part::Image {
        media_type: media_type.into(),
        bytes: bytes.to_vec(),
    });
    request
}

async fn local_version(socket: &mut Socket, version: &str) {
    let call = socket.call().await.unwrap();
    assert_eq!(call.line, "GET /api/version HTTP/1.1");
    assert_eq!(call.header("authorization"), None);
    socket
        .reply(200, &json!({"version":version}).to_string())
        .await;
}

async fn local_show(socket: &mut Socket, model: &str) {
    let call = socket.call().await.unwrap();
    assert_eq!(call.line, "POST /api/show HTTP/1.1");
    assert_eq!(call.json(), json!({"model": format!("{model}:local")}));
    socket.reply(200, r#"{"capabilities":["vision"]}"#).await;
}

async fn local_tags(socket: &mut Socket, digest: &str) {
    assert_eq!(socket.call().await.unwrap().line, "GET /api/tags HTTP/1.1");
    let tags = json!({"models":[{"model":LOCAL_MODEL,"digest":digest}]});
    socket.reply(200, &tags.to_string()).await;
}

async fn local_outcome(profile: Profile, request: Request) -> crate::Outcome {
    Client::new()
        .run(profile, request)
        .await
        .unwrap()
        .result()
        .await
}

#[tokio::test]
async fn explicit_thinking_uses_the_selected_models_advertised_controls() {
    for local in [false, true] {
        for (effort, values, expected) in [
            (
                OllamaReasoningEffort::Off,
                json!([true, false]),
                Some(json!(false)),
            ),
            (
                OllamaReasoningEffort::Level("medium".into()),
                json!(["low", "medium", "high"]),
                Some(json!("medium")),
            ),
            (
                OllamaReasoningEffort::Off,
                json!(["low", "medium", "high"]),
                None,
            ),
        ] {
            let (listener, profile) = if local {
                local_peer().await
            } else {
                peer().await
            };
            let model = if local {
                format!("{LOCAL_MODEL}:local")
            } else {
                profile.model.clone()
            };
            let prefix = if local { "" } else { "/proxy" };
            let server = async {
                let mut socket = accept(&listener).await;
                assert_eq!(
                    socket.call().await.unwrap().line,
                    format!("GET {prefix}/api/version HTTP/1.1")
                );
                socket.reply(200, VERSION).await;
                let show = socket.call().await.unwrap();
                assert_eq!(show.line, format!("POST {prefix}/api/show HTTP/1.1"));
                assert_eq!(show.json()["model"], model);
                socket
                    .reply(200, &json!({"thinking":{"values":values}}).to_string())
                    .await;
                if let Some(expected) = &expected {
                    let chat = socket.call().await.unwrap();
                    assert_eq!(chat.line, format!("POST {prefix}/api/chat HTTP/1.1"));
                    assert_eq!(&chat.json()["think"], expected);
                    let reply = json!({"done":true,"done_reason":"stop","model":model,
                        "message":{"role":"assistant","content":"orchid"}});
                    socket.reply(200, &format!("{reply}\n")).await;
                }
            };
            let mut request = local_request();
            let ProviderOptions::OllamaLocal(options) = &mut request.options else {
                unreachable!()
            };
            if local {
                options.reasoning_effort = Some(effort);
            } else {
                request.options = ProviderOptions::Ollama(OllamaOptions {
                    reasoning_effort: Some(effort),
                    ..OllamaOptions::default()
                });
            }
            let (_, outcome) = timeout(TEST_TIMEOUT, async {
                tokio::join!(server, local_outcome(profile, request))
            })
            .await
            .unwrap();
            if expected.is_some() {
                assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            } else {
                assert!(
                    outcome
                        .diagnostics
                        .contains(&Diagnostic::CapabilityUnverified)
                );
            }
        }
    }
}

#[test]
fn local_endpoint_requires_literal_http_loopback() {
    for endpoint in [
        "http://127.0.0.1:11434",
        "http://127.9.8.7:18186",
        "http://[::1]:8186",
    ] {
        resolve_local_endpoint(&mut endpoint.to_owned()).unwrap();
    }
    for endpoint in [
        "http://localhost:11434",
        "http://127.1:8186",
        "http://127.0.0.1:0",
        "http://0.0.0.0",
        "http://[::]",
        "https://127.0.0.1",
        "http://127.0.0.1/path",
        "http://127.0.0.1:80@192.0.2.1",
        "http://127.0.0.1:8186?x=y",
    ] {
        assert_eq!(
            resolve_local_endpoint(&mut endpoint.to_owned()),
            Err(Error::InvalidProfile),
            "{endpoint}"
        );
    }
}

#[tokio::test]
async fn local_warmup_and_jpeg_are_non_streaming_and_preserve_settings() {
    let (listener, profile) = local_peer().await;
    let server = async {
        let mut socket = accept(&listener).await;
        // A later release within the qualified major version.
        local_version(&mut socket, "0.41.0").await;
        local_show(&mut socket, LOCAL_MODEL).await;
        let call = socket.call().await.unwrap();
        assert_eq!(call.line, "POST /api/chat HTTP/1.1");
        assert_eq!(
            call.json(),
            json!({
                "model": format!("{LOCAL_MODEL}:local"), "messages": [], "stream": false,
                "keep_alive": 0, "options": {"num_ctx": 8192},
            })
        );
        socket.reply(200, &json!({"model": format!("{LOCAL_MODEL}:local"), "done": true, "done_reason": "load"}).to_string()).await;
        local_version(&mut socket, "0.41.0").await;
        local_show(&mut socket, LOCAL_MODEL).await;
        local_tags(&mut socket, local::JPEG_MODEL_DIGEST).await;
        let call = socket.call().await.unwrap();
        assert_eq!(call.line, "POST /api/chat HTTP/1.1");
        assert_eq!(
            call.json(),
            json!({
                "model": format!("{LOCAL_MODEL}:local"),
                "messages": [{"role": "user", "content": "synthetic", "images": [crate::media::base64(LOCAL_JPEG)]}],
                "stream": false, "keep_alive": -1, "think": false,
                "options": {"num_ctx": 8192, "num_predict": 300, "temperature": 0.2},
            })
        );
        socket
            .reply(
                200,
                &json!({
                    "model": LOCAL_MODEL, "message": {"content": "A red circle."},
                    "done": true, "done_reason": "stop", "prompt_eval_count": 10, "eval_count": 4,
                })
                .to_string(),
            )
            .await;
    };
    let consumer = async {
        let client = Client::new();
        let warmup = Request {
            options: ProviderOptions::OllamaWarmup(OllamaWarmupOptions {
                num_ctx: 8192,
                keep_alive: 0,
            }),
            ..Request::default()
        };
        let result = client
            .run(profile.clone(), warmup)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(result.status, FinalStatus::Completed);
        assert!(result.text.is_empty());
        let result = client
            .run(profile, local_caption(LOCAL_JPEG, "image/jpeg"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(result.status, FinalStatus::Completed);
        assert_eq!(result.text, "A red circle.");
        assert_eq!(result.usage.output_tokens, Some(4));
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, consumer) })
        .await
        .unwrap();
}

#[tokio::test]
async fn local_jpeg_rechecks_version_model_and_digest_before_dispatch() {
    for (version, model, digest) in [
        ("0.40.2", LOCAL_MODEL, None),
        ("1.0.0", LOCAL_MODEL, None),
        ("0.40.3", "other:1b", None),
        ("0.40.3", LOCAL_MODEL, Some("different")),
    ] {
        let (listener, mut profile) = local_peer().await;
        profile.model = model.to_string();
        let server = async {
            let mut socket = accept(&listener).await;
            local_version(&mut socket, version).await;
            local_show(&mut socket, model).await;
            if let Some(digest) = digest {
                local_tags(&mut socket, digest).await;
            }
            assert!(!matches!(
                timeout(Duration::from_millis(50), socket.call()).await,
                Ok(Some(_))
            ));
        };
        let consumer = async {
            let outcome = local_outcome(profile, local_caption(LOCAL_JPEG, "image/jpeg")).await;
            assert_eq!(outcome.diagnostics, [Diagnostic::CapabilityUnverified]);
            assert!(outcome.text.is_empty());
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, consumer) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn local_jpeg_rejects_contradictory_model_probes() {
    let qualified = json!({"model":LOCAL_MODEL,"digest":local::JPEG_MODEL_DIGEST});
    for (tags, diagnostic) in [
        (
            json!({"models":[qualified, {"model":LOCAL_MODEL,"digest":"other"}]}),
            Diagnostic::CapabilityUnverified,
        ),
        (
            json!({"models":[qualified],"error":"incomplete"}),
            Diagnostic::ProviderReplyError,
        ),
    ] {
        let (listener, profile) = local_peer().await;
        let server = async {
            let mut socket = accept(&listener).await;
            local_version(&mut socket, "0.40.3").await;
            local_show(&mut socket, LOCAL_MODEL).await;
            assert_eq!(socket.call().await.unwrap().line, "GET /api/tags HTTP/1.1");
            socket.reply(200, &tags.to_string()).await;
            socket.closed().await;
            assert!(pending(listener.accept()).await);
        };
        let caller = async {
            let outcome = local_outcome(profile, local_caption(LOCAL_JPEG, "image/jpeg")).await;
            assert_eq!(outcome.status, FinalStatus::Rejected);
            assert_eq!(outcome.diagnostics, [diagnostic]);
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn local_jpeg_rejects_wrong_media_truncation_and_oversized_encoded_request() {
    let (listener, mut profile) = local_peer().await;
    let client = Client::new();
    for (bytes, media_type) in [
        (LOCAL_JPEG, "image/png"),
        (&LOCAL_JPEG[..LOCAL_JPEG.len() - 1], "image/jpeg"),
        (LOCAL_WEBP, "image/png"),
        (&LOCAL_WEBP[..LOCAL_WEBP.len() - 1], "image/webp"),
        (LOCAL_WEBP, "image/heic"),
    ] {
        assert!(matches!(
            client
                .run(profile.clone(), local_caption(bytes, media_type))
                .await,
            Err(Error::InvalidRequest)
        ));
    }
    let request = local_caption(LOCAL_JPEG, "image/jpeg");
    let turn = Turn {
        profile: ResolvedProfile::resolve(&profile).unwrap(),
        shape: crate::runtime::TurnShape::new(&request, crate::runtime::Mode::OneShot, false),
        request: request.clone(),
        model: LOCAL_MODEL.into(),
        operation_id: 1,
        native_session: None,
        compact: false,
        audio: None,
    };
    let exact = local::local_body(&turn, LOCAL_MODEL, Some(LOCAL_JPEG)).len();
    profile.limits.request_bytes = exact - 1;
    let outcome = client
        .run(profile.clone(), request.clone())
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.diagnostics, [Diagnostic::RequestLimit]);
    assert!(
        timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );

    profile.limits.request_bytes = exact;
    let server = async {
        let mut socket = accept(&listener).await;
        local_version(&mut socket, "0.40.3").await;
        local_show(&mut socket, LOCAL_MODEL).await;
        local_tags(&mut socket, local::JPEG_MODEL_DIGEST).await;
        assert_eq!(socket.call().await.unwrap().body.len(), exact);
        socket
            .reply(
                200,
                &json!({"model":LOCAL_MODEL,"done":true,"message":{"content":"ok"}}).to_string(),
            )
            .await;
    };
    let consumer = async {
        assert_eq!(
            local_outcome(profile, request).await.status,
            FinalStatus::Completed
        );
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, consumer) })
        .await
        .unwrap();
}

async fn local_chat_reply(status: u16, body: &str, record_limit: Option<usize>) -> crate::Outcome {
    let (listener, mut profile) = local_peer().await;
    if let Some(limit) = record_limit {
        profile.limits.record_bytes = limit;
    }
    let server = async {
        let mut socket = accept(&listener).await;
        local_version(&mut socket, "fixture").await;
        assert_eq!(socket.call().await.unwrap().line, "POST /api/chat HTTP/1.1");
        socket.reply(status, body).await;
    };
    let ((), result) = timeout(TEST_TIMEOUT, async {
        tokio::join!(server, local_outcome(profile, local_request()))
    })
    .await
    .unwrap();
    result
}

#[tokio::test]
async fn ollama_rejects_unrequested_tool_calls() {
    for (calls, expected) in [
        (json!([]), None),
        (
            json!([{"function":{"name":"fixture"}}]),
            Some(Diagnostic::ToolViolation),
        ),
        (json!("bad"), Some(Diagnostic::InvalidTerminal)),
    ] {
        let frame = json!({
            "model": LOCAL_MODEL, "done": true, "done_reason": "stop",
            "message":{"role":"assistant","content":"answer","tool_calls":calls}
        })
        .to_string();
        let streaming = stream_result(&format!("{frame}\n")).await;
        let local = local_chat_reply(200, &frame, None).await;
        for result in [streaming, local] {
            if let Some(diagnostic) = expected {
                assert_ne!(result.status, FinalStatus::Completed, "{result:?}");
                assert!(result.diagnostics.contains(&diagnostic));
                assert!(result.text.is_empty());
            } else {
                assert_eq!(result.status, FinalStatus::Completed);
                assert_eq!(result.text, "answer");
            }
        }
    }
}

#[tokio::test]
async fn local_http_and_terminal_diagnostics_are_typed() {
    let cases = [
        (
            404,
            r#"{"error":"model 'qwen3.6:35b-a3b:local' not found"}"#,
            Diagnostic::ModelUnavailable,
        ),
        (
            404,
            r#"{"error":"model 'other' not found"}"#,
            Diagnostic::HttpStatus(404),
        ),
        (404, r#"{"error":"not found"}"#, Diagnostic::HttpStatus(404)),
        (413, "{}", Diagnostic::HttpStatus(413)),
        (415, "{}", Diagnostic::HttpStatus(415)),
        (307, "{}", Diagnostic::HttpStatus(307)),
        (
            200,
            r#"{"model":"qwen3.6:35b-a3b","done":false,"message":{"content":"private"}}"#,
            Diagnostic::InvalidTerminal,
        ),
        (
            200,
            r#"{"model":"other","done":true,"message":{"content":"private"}}"#,
            Diagnostic::ModelMismatch,
        ),
        (
            200,
            r#"{"model":"qwen3.6:35b-a3b","done":true,"remote_model":"other","message":{"content":"private"}}"#,
            Diagnostic::RemoteModel,
        ),
        (
            200,
            r#"{"model":"qwen3.6:35b-a3b","done":true,"remote_host":{},"message":{"content":"private"}}"#,
            Diagnostic::RemoteModel,
        ),
    ];
    for (status, body, diagnostic) in cases {
        let result = local_chat_reply(status, body, None).await;
        assert!(result.diagnostics.contains(&diagnostic), "{result:?}");
        assert!(result.text.is_empty());
    }
}

#[tokio::test]
async fn local_length_stop_keeps_partial_text_and_usage() {
    let reply = json!({"model":LOCAL_MODEL, "done":true, "done_reason":"length",
        "message":{"content":"partial"}, "eval_count":7});
    let result = local_chat_reply(200, &reply.to_string(), None).await;
    assert_eq!(result.status, FinalStatus::Incomplete);
    assert_eq!(result.provider_status, Some(FinalStatus::Incomplete));
    assert_eq!(result.usage.output_tokens, Some(7));
    assert_eq!(result.text, "partial");
}

#[tokio::test]
async fn local_reply_reports_the_tighter_record_limit() {
    let body = json!({"model":LOCAL_MODEL,"done":true,"message":{"content":"ok"}}).to_string();
    for excess in [false, true] {
        let limit = body.len() - usize::from(excess);
        let result = local_chat_reply(200, &body, Some(limit)).await;
        if excess {
            assert_eq!(result.diagnostics, [Diagnostic::RecordLimit]);
            assert!(result.text.is_empty());
        } else {
            assert_eq!(result.status, FinalStatus::Completed);
        }
    }
}

#[tokio::test]
async fn local_reply_ceiling_counts_every_chunk() {
    for (limit, excess) in [
        (16 * 1024, false),
        (16 * 1024, true),
        (64 * 1024, false),
        (64 * 1024, true),
    ] {
        let (listener, mut profile) = local_peer().await;
        profile.limits.record_bytes = limit;
        profile.limits.wire_bytes = limit;
        let server = async {
            let mut socket = accept(&listener).await;
            local_version(&mut socket, "fixture").await;
            assert_eq!(socket.call().await.unwrap().line, "POST /api/chat HTTP/1.1");
            socket.stream().await;
            let response =
                json!({"model":LOCAL_MODEL,"done":true,"message":{"content":"ok"}}).to_string();
            socket.chunk(&response).await;
            socket
                .chunk(" ".repeat(limit - response.len() + usize::from(excess)))
                .await;
            socket.end().await;
        };
        let consumer = async {
            let result = local_outcome(profile, local_request()).await;
            if excess {
                assert!(
                    result.diagnostics.contains(&Diagnostic::WireLimit),
                    "{result:?}"
                );
                assert!(result.text.is_empty());
            } else {
                assert_eq!(result.status, FinalStatus::Completed, "{result:?}");
            }
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, consumer) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn lists_tagged_models_without_reasoning_levels() {
    let (listener, profile) = peer().await;
    let server = async {
        let mut socket = accept(&listener).await;
        let call = socket.call().await.unwrap();
        assert_eq!(call.line, "GET /proxy/api/tags HTTP/1.1");
        socket
            .reply(
                200,
                r#"{"models":[{"model":"first:latest","name":"first:latest"},{"name":"second"},{"model":""}]}"#,
            )
            .await;
    };
    let client = Client::new();
    let (_, models) = tokio::join!(server, client.list_models(&profile));
    assert_eq!(
        models
            .unwrap()
            .into_iter()
            .map(|model| (model.model, model.reasoning))
            .collect::<Vec<_>>(),
        [
            ("first:latest".to_owned(), ModelReasoning::Unreported),
            ("second".to_owned(), ModelReasoning::Unreported),
        ]
    );
}

#[tokio::test]
async fn model_list_fails_on_an_error_status() {
    let (listener, profile) = peer().await;
    let server = async {
        let mut socket = accept(&listener).await;
        socket.call().await.unwrap();
        socket.reply(500, "{}").await;
    };
    let client = Client::new();
    let (_, models) = tokio::join!(server, client.list_models(&profile));
    assert_eq!(models, Err(Error::ModelListUnavailable));
}

fn image_shape(media_type: &str) -> crate::RequestShape {
    crate::RequestShape::new(
        crate::OperationShape::OneShot,
        vec![crate::MessageShape::new(
            Role::User,
            vec![
                crate::PartShape::Text,
                crate::PartShape::Image {
                    media_type: media_type.into(),
                },
            ],
        )],
    )
}

#[tokio::test]
async fn opt_in_allows_a_changed_local_vision_digest() {
    let (listener, profile) = local_peer().await;
    let client = Client::new().allow_unqualified_one_shot();
    let server = async {
        let mut socket = accept(&listener).await;
        local_version(&mut socket, "0.40.3").await;
        local_show(&mut socket, LOCAL_MODEL).await;
        local_tags(&mut socket, "other").await;
        local_version(&mut socket, "0.40.3").await;
        local_show(&mut socket, LOCAL_MODEL).await;
        local_tags(&mut socket, "other").await;
        let call = socket.call().await.unwrap();
        assert_eq!(call.line, "POST /api/chat HTTP/1.1");
        socket.reply(200, &json!({"model": LOCAL_MODEL, "message": {"content": "A shape."}, "done": true, "done_reason": "stop"}).to_string()).await;
    };
    let caller = async {
        let request = local_caption(crate::media::RED_PNG, "image/png");
        let mut shape = image_shape("image/png");
        shape.options = request.options.clone();
        let report = client.capabilities(&profile, None).await.unwrap();
        assert_eq!(
            report.support(&shape),
            Ok(crate::Support::AllowedUnqualified)
        );
        let outcome = client.run(profile, request).await.unwrap().result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    };
    timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
        .await
        .unwrap();
}

#[tokio::test]
async fn local_image_support_follows_the_observed_digest() {
    use crate::{Support, UnknownReason};
    let images = [
        ("image/jpeg", LOCAL_JPEG),
        ("image/png", crate::media::RED_PNG),
        ("image/webp", LOCAL_WEBP),
    ];
    for (digest, supported) in [
        (local::JPEG_MODEL_DIGEST, [true, true, true]),
        (local::JPEG_MODEL_REFRESHED_DIGEST, [true, true, true]),
        ("other", [false, false, false]),
    ] {
        let (listener, profile) = local_peer().await;
        let client = Client::new();
        let server = async {
            let mut socket = accept(&listener).await;
            local_version(&mut socket, "0.40.3").await;
            local_show(&mut socket, LOCAL_MODEL).await;
            local_tags(&mut socket, digest).await;
            for ((_, bytes), allowed) in images.into_iter().zip(supported) {
                let mut socket = accept(&listener).await;
                local_version(&mut socket, "0.40.3").await;
                local_show(&mut socket, LOCAL_MODEL).await;
                local_tags(&mut socket, digest).await;
                if allowed {
                    let call = socket.call().await.unwrap();
                    assert_eq!(call.line, "POST /api/chat HTTP/1.1");
                    assert_eq!(
                        call.json()["messages"][0]["images"],
                        json!([crate::media::base64(bytes)])
                    );
                    socket
                        .reply(
                            200,
                            &json!({
                                "model": LOCAL_MODEL, "message": {"content": "A shape."},
                                "done": true, "done_reason": "stop",
                            })
                            .to_string(),
                        )
                        .await;
                } else {
                    socket.closed().await;
                }
            }
        };
        let caller = async {
            let report = client.capabilities(&profile, None).await.unwrap();
            assert!(report.image_input.as_ref().unwrap().supported);
            for ((media_type, bytes), allowed) in images.into_iter().zip(supported) {
                let request = local_caption(bytes, media_type);
                let mut shape = image_shape(media_type);
                shape.options = request.options.clone();
                let support = report.support(&shape).unwrap();
                let outcome = local_outcome(profile.clone(), request).await;
                if allowed {
                    assert_eq!(support, Support::Verified);
                    assert_eq!(outcome.status, FinalStatus::Completed);
                } else {
                    assert!(
                        matches!(support, Support::Unknown(UnknownReason::Unqualified(_))),
                        "{support:?}"
                    );
                    assert_eq!(outcome.diagnostics, [Diagnostic::CapabilityUnverified]);
                }
            }
        };
        timeout(TEST_TIMEOUT, async { tokio::join!(server, caller) })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn inspection_keeps_the_version_when_model_metadata_fails() {
    use crate::{Support, UnknownReason};
    for local_only in [false, true] {
        for reply in [None, Some("{"), Some("[]")] {
            let (listener, mut profile) = if local_only {
                local_peer().await
            } else {
                peer().await
            };
            profile.limits.startup = Duration::from_millis(800);
            let server = async {
                let mut socket = accept(&listener).await;
                assert!(socket.call().await.unwrap().line.contains("/api/version"));
                socket.reply(200, VERSION).await;
                assert!(socket.call().await.unwrap().line.contains("/api/show"));
                match reply {
                    Some(body) => socket.reply(200, body).await,
                    None => socket.closed().await,
                }
                socket
            };
            let client = Client::new();
            let (_, report) = timeout(TEST_TIMEOUT, async {
                tokio::join!(server, client.capabilities(&profile, None))
            })
            .await
            .unwrap();
            let report = report.unwrap();
            assert_eq!(report.check.transport, StageStatus::Passed);
            assert_eq!(report.check.provider_version.as_deref(), Some("fixture"));
            assert_eq!(report.check.model, StageStatus::Unknown);
            assert_eq!(report.image_input, None);
            let mut shape = image_shape(if local_only {
                "image/jpeg"
            } else {
                "image/png"
            });
            if local_only {
                shape.options = local_request().options;
            }
            assert_eq!(
                report.support(&shape),
                Ok(Support::Unknown(UnknownReason::ObservationFailed))
            );
        }
    }
}

#[tokio::test]
async fn credentialed_inspection_resolves_once_and_reports_rejection() {
    let (listener, mut profile) = peer().await;
    credential(&mut profile);
    let secrets = Secrets::new([Ok(Secret::new("fixture-secret"))]);
    let client = Client::with_credentials(secrets);
    let server = async {
        let mut socket = accept(&listener).await;
        let call = socket.call().await.unwrap();
        assert_eq!(call.header("authorization"), Some("Bearer fixture-secret"));
        socket.reply(401, "{}").await;
    };
    let (_, report) = tokio::join!(server, client.capabilities(&profile, None));
    let report = report.unwrap();
    assert_eq!(report.check.authentication, StageStatus::Failed);
    assert_eq!(report.check.transport, StageStatus::Unknown);
    assert!(!format!("{report:?}").contains("fixture-secret"));
}
