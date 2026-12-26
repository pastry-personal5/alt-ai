use super::*;
use serde_json::json;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

mod live;

const CATALOG: &str = r#"{"object":"list","data":[{"id":"vision:alias","model_type":"vlm"},{"id":"embed","model_type":"embedding"},{"id":"audio","model_type":"audio_stt"}]}"#;
const VERSION: &str = r#"{"info":{"title":"oMLX API","version":"0.8.5"}}"#;
const DONE: &str = "data: [DONE]\r\n\r\n";
const MODEL: &str = "vision:alias";
const TOKEN: &str = "fixture-private-token";

struct Key(AtomicUsize);

impl CredentialResolver for Key {
    fn resolve<'a>(
        &'a self,
        credential: &'a CredentialRef,
    ) -> Task<'a, Result<Secret, CredentialError>> {
        Box::pin(async move {
            assert_eq!(credential.0, "fixture-reference");
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(Secret::new(TOKEN))
        })
    }
}

struct Connection {
    socket: BufReader<TcpStream>,
    headers: String,
    body: Vec<u8>,
}

async fn receive(listener: &TcpListener, line: &str, credentialed: bool) -> Connection {
    let (request, connection) = receive_request(listener).await;
    assert_eq!(request, format!("{line} HTTP/1.1"));
    connection.assert_credential(credentialed);
    connection
}

async fn receive_request(listener: &TcpListener) -> (String, Connection) {
    let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .expect("expected a fixture request")
        .unwrap();
    let mut socket = BufReader::new(socket);
    let mut first = String::new();
    socket.read_line(&mut first).await.unwrap();
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        headers.push_str(&line);
    }
    let mut connection = Connection {
        socket,
        headers,
        body: Vec::new(),
    };
    let length = connection
        .header("content-length")
        .map_or(0, |value| value.parse().unwrap());
    connection.body.resize(length, 0);
    connection
        .socket
        .read_exact(&mut connection.body)
        .await
        .unwrap();
    (first.trim_end().into(), connection)
}

impl Connection {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .lines()
            .filter_map(|header| header.split_once(':'))
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }

    fn assert_credential(&self, credentialed: bool) {
        assert_eq!(
            self.header("authorization"),
            credentialed.then_some("Bearer fixture-private-token")
        );
    }

    async fn respond(mut self, status: u16, headers: &str, body: &str) {
        let response = format!(
            "HTTP/1.1 {status} fixture\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
            body.len()
        );
        self.socket
            .get_mut()
            .write_all(response.as_bytes())
            .await
            .unwrap();
    }

    async fn start_chunks(&mut self) {
        self.socket.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").await.unwrap();
    }

    async fn chunk(&mut self, bytes: &[u8]) {
        let socket = self.socket.get_mut();
        socket
            .write_all(format!("{:x}\r\n", bytes.len()).as_bytes())
            .await
            .unwrap();
        socket.write_all(bytes).await.unwrap();
        socket.write_all(b"\r\n").await.unwrap();
    }
}

async fn fixture(credentialed: bool) -> (TcpListener, Profile) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let profile = Profile {
        id: "omlx-fixture".into(),
        model: MODEL.into(),
        revision: 1,
        config: ConnectorConfig::Omlx(OmlxConfig {
            endpoint: format!("http://{}/", listener.local_addr().unwrap()),
            credential: credentialed.then(|| CredentialRef("fixture-reference".into())),
        }),
        limits: Limits {
            startup: Duration::from_secs(2),
            ..Limits::default()
        },
    };
    (listener, profile)
}

/// Closes the listener and waits until its port refuses connections. A child
/// process that another test is starting holds a copy of it until `exec`.
async fn refuse(listener: TcpListener) {
    let address = listener.local_addr().unwrap();
    drop(listener);
    while TcpStream::connect(address).await.is_ok() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn catalog(listener: &TcpListener, credentialed: bool, body: &str) {
    receive(listener, "GET /v1/models", credentialed)
        .await
        .respond(200, "", body)
        .await;
}

async fn version(listener: &TcpListener, body: &str) {
    receive(listener, "GET /openapi.json", false)
        .await
        .respond(200, "", body)
        .await;
}

async fn inspection(
    listener: &TcpListener,
    health: Option<(u16, &str)>,
    catalog: Option<(u16, &str)>,
    version: &str,
    credentialed: bool,
) {
    let mut expected = vec!["GET /health HTTP/1.1", "GET /openapi.json HTTP/1.1"];
    if catalog.is_some() {
        expected.push("GET /v1/models HTTP/1.1");
    }
    let mut stalled_health = None;
    while !expected.is_empty() {
        let (request, connection) = receive_request(listener).await;
        let index = expected.iter().position(|path| *path == request).unwrap();
        expected.swap_remove(index);
        connection.assert_credential(credentialed && request.starts_with("GET /v1/models "));
        match request.as_str() {
            "GET /health HTTP/1.1" => {
                if let Some((status, body)) = health {
                    connection.respond(status, "", body).await;
                } else {
                    stalled_health = Some(connection);
                }
            }
            "GET /openapi.json HTTP/1.1" => connection.respond(200, "", version).await,
            "GET /v1/models HTTP/1.1" => {
                let (status, body) = catalog.unwrap();
                let location = format!(
                    "Location: http://{}/elsewhere\r\n",
                    listener.local_addr().unwrap()
                );
                connection.respond(status, &location, body).await;
            }
            _ => unreachable!(),
        }
    }
    if let Some(mut connection) = stalled_health {
        let mut byte = [0];
        assert_eq!(connection.socket.read(&mut byte).await.unwrap(), 0);
    }
}

async fn chat(listener: &TcpListener, credentialed: bool) -> Connection {
    catalog(listener, credentialed, CATALOG).await;
    version(listener, VERSION).await;
    receive(listener, "POST /v1/chat/completions", credentialed).await
}

fn frame(delta: Value, finish: Value) -> String {
    format!(
        "data: {}\r\n\r\n",
        json!({
            "id":"completion","object":"chat.completion.chunk","model":MODEL,
            "choices":[{"index":0,"delta":delta,"finish_reason":finish}]
        })
    )
}

fn finish() -> String {
    frame(json!({}), json!("stop"))
}

#[test]
fn resolves_loopback_origins_and_rejects_other_urls() {
    let mut config = OmlxConfig::default();
    assert_eq!(config.endpoint, "http://127.0.0.1:8196");
    for (input, expected) in [
        ("HTTP://127.0.0.1:8196/", "http://127.0.0.1:8196"),
        ("http://[0:0:0:0:0:0:0:1]:8197", "http://[::1]:8197"),
        ("http://127.0.0.2:80", "http://127.0.0.2"),
    ] {
        config.endpoint = input.into();
        resolve_endpoint(&mut config).unwrap();
        assert_eq!(config.endpoint, expected);
    }
    for input in [
        "http://localhost",
        "http://10.0.0.1",
        "http://[::]",
        "http://127.1",
        "http://2130706433",
        "http://[::ffff:127.0.0.1]",
        "https://127.0.0.1",
        "http://secret@127.0.0.1",
        "http://127.0.0.1/v1",
        "http://127.0.0.1/.",
        "http://127.0.0.1?",
        "http://127.0.0.1#",
        "http://127.0.0.1:",
        "http://127.0.0.1:0",
    ] {
        config.endpoint = input.into();
        assert_eq!(
            resolve_endpoint(&mut config),
            Err(Error::InvalidProfile),
            "{input}"
        );
    }
}

#[tokio::test]
async fn public_inspection_is_prompt_free() {
    let (listener, profile) = fixture(true).await;
    let peer = tokio::spawn(async move {
        catalog(&listener, true, CATALOG).await;
        for status in [503, 200] {
            let health = if status == 503 {
                r#"{"status":"loading"}"#
            } else {
                r#"{"status":"healthy"}"#
            };
            inspection(
                &listener,
                Some((status, health)),
                Some((200, CATALOG)),
                VERSION,
                true,
            )
            .await;
        }
    });
    let key = Arc::new(Key(AtomicUsize::new(0)));
    let client = crate::Client::with_credentials(key.clone());
    let access = profile.access().unwrap();
    assert_eq!(access.connector, ConnectorId::OmlxChat);
    assert_eq!(access.inference, InferenceDestination::Endpoint);
    assert_eq!(
        access.history.caller_roles,
        vec![Role::System, Role::User, Role::Assistant]
    );
    let models = client.list_models(&profile).await.unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].model, MODEL);
    let check = client.check(&profile).await;
    assert_eq!(check.transport, StageStatus::Passed);
    assert_eq!(check.authentication, StageStatus::Passed);
    assert_eq!(check.inference, StageStatus::Unknown);
    let report = client.capabilities(&profile, Some("embed")).await.unwrap();
    assert_eq!(report.check.model, StageStatus::Failed);
    let shape = RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(Role::User, vec![PartShape::Text])],
    );
    assert_eq!(
        report.support(&shape),
        Ok(Support::Unsupported(UnsupportedReason::ModelUnavailable))
    );
    assert_eq!(key.0.load(Ordering::Relaxed), 3);
    assert!(!format!("{report:?}").contains(TOKEN));
    peer.await.unwrap();
}

#[tokio::test]
async fn malformed_and_unauthorized_catalogs_are_distinct_and_no_redirect_is_followed() {
    for (status, body, authentication) in [
        (401, TOKEN, StageStatus::Failed),
        (302, "", StageStatus::Unknown),
        (
            200,
            r#"{"object":"list","data":[{"id":"same"},{"id":"same"}]}"#,
            StageStatus::Unknown,
        ),
    ] {
        let (listener, profile) = fixture(true).await;
        let peer = tokio::spawn(async move {
            inspection(
                &listener,
                Some((200, r#"{"status":"healthy"}"#)),
                Some((status, body)),
                VERSION,
                true,
            )
            .await;
        });
        let client = crate::Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
        let report = client.check(&profile).await;
        assert_eq!(report.authentication, authentication);
        assert_eq!(report.model, StageStatus::Unknown);
        assert!(!format!("{report:?}").contains(TOKEN));
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn readiness_preserves_catalog_when_health_stalls() {
    let (listener, profile) = fixture(true).await;
    let peer = tokio::spawn(async move {
        inspection(&listener, None, Some((200, CATALOG)), VERSION, true).await;
    });
    let client = crate::Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
    let report = client.capabilities(&profile, None).await.unwrap();
    assert_eq!(report.check.transport, StageStatus::Passed);
    assert_eq!(report.check.authentication, StageStatus::Passed);
    assert_eq!(report.check.model, StageStatus::Passed);
    assert_eq!(report.check.provider_version.as_deref(), Some("0.8.5"));
    assert_eq!(report.image_input.unwrap().source, DeclarationSource::Model);
    peer.await.unwrap();
}

#[tokio::test]
async fn readiness_observes_version_without_an_inference_credential() {
    let (listener, profile) = fixture(true).await;
    let peer = tokio::spawn(async move {
        for version in [VERSION, r#"{"info":{"title":"oMLX API","version":""}}"#] {
            inspection(
                &listener,
                Some((200, r#"{"status":"healthy"}"#)),
                None,
                version,
                false,
            )
            .await;
        }
    });
    let client = crate::Client::new();
    for version in [Some("0.8.5"), None] {
        let report = client.check(&profile).await;
        assert_eq!(report.authentication, StageStatus::Failed);
        assert_eq!(report.model, StageStatus::Unknown);
        assert_eq!(report.provider_version.as_deref(), version);
        assert_eq!(
            report.tools,
            if version.is_some() {
                StageStatus::Passed
            } else {
                StageStatus::Unknown
            }
        );
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn stream_preserves_history_text_and_usage() {
    let (listener, mut profile) = fixture(true).await;
    profile.model = "missing-default".into();
    let peer = tokio::spawn(async move {
        let mut connection = chat(&listener, true).await;
        assert!(
            connection
                .headers
                .contains("content-type: application/json")
        );
        let request: Value = serde_json::from_slice(&connection.body).unwrap();
        assert_eq!(
            request,
            json!({
                "model": MODEL, "stream": true, "stream_options": {"include_usage": true},
                "tool_choice": "none", "enable_thinking": true,
                "messages": [
                    {"role":"system","content":"instructions"},
                    {"role":"user","content":"history"},
                    {"role":"assistant","content":"answer"},
                    {"role":"user","content":"continue"}
                ]
            })
        );
        let usage = format!(
            "data: {}\r\n\r\n",
            json!({
                "id":"completion","object":"chat.completion.chunk","model":MODEL,"choices":[],
                "usage":{"prompt_tokens":8,"completion_tokens":3}
            })
        );
        let data = format!(
            ": keepalive\r\n\r\n{}{}{}{}{usage}{DONE}",
            frame(json!({"role":"assistant"}), Value::Null),
            frame(
                json!({"reasoning_content":"private reasoning"}),
                Value::Null
            ),
            frame(json!({"content":"café"}), Value::Null),
            finish()
        );
        connection.start_chunks().await;
        for bytes in data.as_bytes().chunks(1) {
            connection.chunk(bytes).await;
        }
        connection
            .socket
            .get_mut()
            .write_all(b"0\r\n\r\n")
            .await
            .unwrap();
    });
    let client = crate::Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
    let operation = client
        .run(
            profile,
            Request {
                model: Some(MODEL.into()),
                messages: [
                    (Role::System, "instructions"),
                    (Role::User, "history"),
                    (Role::Assistant, "answer"),
                    (Role::User, "continue"),
                ]
                .into_iter()
                .map(|(role, text)| Message {
                    role,
                    parts: vec![Part::Text(text.into())],
                })
                .collect(),
                options: ProviderOptions::Omlx(OmlxOptions {
                    enable_thinking: Some(true),
                    ..OmlxOptions::default()
                }),
                ..Request::default()
            },
        )
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    let mut text = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(part) = event {
            text.push_str(&part);
        }
    }
    let outcome = operation.result().await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.effective_model.as_deref(), Some(MODEL));
    assert_eq!(text, "café");
    assert_eq!(outcome.text, text);
    assert_eq!(outcome.usage.input_tokens, Some(8));
    assert_eq!(outcome.usage.output_tokens, Some(3));
    peer.await.unwrap();
}

async fn reply(status: u16, extra: &str, body: String, record_limit: Option<usize>) -> Outcome {
    let (listener, mut profile) = fixture(false).await;
    if let Some(limit) = record_limit {
        profile.limits.record_bytes = limit;
    }
    let headers = format!("Content-Type: text/event-stream\r\n{extra}");
    let peer = tokio::spawn(async move {
        chat(&listener, false)
            .await
            .respond(status, &headers, &body)
            .await;
    });
    let outcome = crate::Client::new()
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    peer.await.unwrap();
    outcome
}

#[tokio::test]
async fn thinking_is_opt_in() {
    let (listener, profile) = fixture(false).await;
    use OmlxReasoningEffort::{ExtraHigh, High, Low, Off};

    let cases = [
        (ProviderOptions::Default, false, None),
        (ProviderOptions::Omlx(OmlxOptions::default()), false, None),
    ]
    .into_iter()
    .chain(
        [
            (None, Some(Low), true, Some("low")),
            (None, Some(Off), false, Some("off")),
            (Some(true), Some(Off), false, Some("off")),
            (Some(false), None, false, None),
            (Some(false), Some(ExtraHigh), false, Some("off")),
            (Some(true), None, true, None),
            (Some(true), Some(Low), true, Some("low")),
            (Some(true), Some(High), true, Some("high")),
            (Some(true), Some(ExtraHigh), true, Some("xhigh")),
        ]
        .map(
            |(enable_thinking, reasoning_effort, enabled, wire_effort)| {
                (
                    ProviderOptions::Omlx(OmlxOptions {
                        enable_thinking,
                        reasoning_effort,
                        ..OmlxOptions::default()
                    }),
                    enabled,
                    wire_effort,
                )
            },
        ),
    )
    .collect::<Vec<_>>();
    let expected: Vec<_> = cases
        .iter()
        .map(|(_, enabled, effort)| (*enabled, *effort))
        .collect();
    let peer = tokio::spawn(async move {
        for (enabled, effort) in expected {
            let connection = chat(&listener, false).await;
            let body: Value = serde_json::from_slice(&connection.body).unwrap();
            assert_eq!(body["enable_thinking"], Value::Bool(enabled));
            assert_eq!(
                body.get("reasoning_effort")
                    .map(|value| value.as_str().unwrap()),
                effort
            );
            connection
                .respond(
                    200,
                    "Content-Type: text/event-stream\r\n",
                    &(finish() + DONE),
                )
                .await;
        }
    });
    let client = crate::Client::new();
    for (options, _, _) in cases {
        let outcome = client
            .run(
                profile.clone(),
                Request {
                    options,
                    ..Request::text("fixture")
                },
            )
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    }
    peer.await.unwrap();

    let mut other = profile;
    other.config = ConnectorConfig::Ollama(OllamaConfig {
        endpoint: "http://127.0.0.1:11434".into(),
        credential: None,
    });
    let result = client
        .run(
            other,
            Request {
                options: ProviderOptions::Omlx(OmlxOptions::default()),
                ..Request::text("fixture")
            },
        )
        .await;
    assert!(matches!(result, Err(Error::InvalidRequest)));
}

#[tokio::test]
async fn streaming_errors_do_not_complete() {
    let content = || frame(json!({"content":"draft"}), Value::Null);
    for (body, diagnostic) in [
        (content() + &finish(), Diagnostic::InvalidTerminal),
        (content() + DONE, Diagnostic::InvalidTerminal),
        (finish() + &content() + DONE, Diagnostic::InvalidTerminal),
        (finish() + DONE + &content(), Diagnostic::InvalidTerminal),
        (content() + "data: {bad}\n\n", Diagnostic::InvalidTerminal),
        (
            content() + "data: {\"error\":{\"message\":\"fixture-private-token\"}}\n\n",
            Diagnostic::ProviderReplyError,
        ),
        (
            frame(json!({"tool_calls":[{"index":0}]}), Value::Null),
            Diagnostic::ToolViolation,
        ),
        (
            content() + &finish().replace("completion\",", "wrong\",") + DONE,
            Diagnostic::InvalidTerminal,
        ),
    ] {
        let outcome = reply(200, "", body, None).await;
        assert_ne!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(outcome.diagnostics.contains(&diagnostic), "{outcome:?}");
        assert!(!format!("{outcome:?}").contains(TOKEN));
    }
    let outcome = reply(
        200,
        "",
        frame(json!({"content":"partial"}), json!("length")) + DONE,
        None,
    )
    .await;
    assert_eq!(outcome.status, FinalStatus::Incomplete);
    assert_eq!(outcome.text, "partial");
    let outcome = reply(
        200,
        "",
        frame(json!({"content":"partial"}), json!("length")) + DONE + &finish(),
        None,
    )
    .await;
    assert_eq!(outcome.status, FinalStatus::Uncertain);
    assert_eq!(outcome.provider_status, None);
    assert!(outcome.diagnostics.contains(&Diagnostic::InvalidTerminal));
    let outcome = reply(200, "", ":0123456789\n:0123456789\n\n".into(), Some(20)).await;
    assert!(
        outcome.diagnostics.contains(&Diagnostic::RecordLimit),
        "{outcome:?}"
    );
    let outcome = reply(200, "", ":1234\r\n:1234\r\n\r\n".into(), Some(13)).await;
    assert!(outcome.diagnostics.contains(&Diagnostic::RecordLimit));
    let outcome = reply(429, "", String::new(), None).await;
    assert!(
        outcome.diagnostics.contains(&Diagnostic::RateLimited),
        "{outcome:?}"
    );
    let outcome = reply(
        200,
        "x-omlx-serving-model: fallback\r\n",
        String::new(),
        None,
    )
    .await;
    assert_eq!(outcome.status, FinalStatus::Failed);
    assert_eq!(outcome.effective_model.as_deref(), Some("fallback"));
    assert!(outcome.diagnostics.contains(&Diagnostic::ModelMismatch));
}

#[tokio::test]
async fn done_without_a_clean_http_end_does_not_confirm_completion() {
    for (extra, diagnostic) in [
        ("", Diagnostic::NoProgressDeadline),
        (&": keepalive\r\n\r\n".repeat(20), Diagnostic::WireLimit),
    ] {
        let (listener, mut profile) = fixture(false).await;
        profile.limits.no_progress = Duration::from_millis(300);
        profile.limits.wire_bytes = 256;
        let frames = finish() + DONE + extra;
        let peer = tokio::spawn(async move {
            let mut connection = chat(&listener, false).await;
            connection.start_chunks().await;
            connection.chunk(frames.as_bytes()).await;
            // Deliberately leave the chunked response open after [DONE].
            let mut byte = [0];
            assert_eq!(connection.socket.read(&mut byte).await.unwrap(), 0);
        });
        let outcome = crate::Client::new()
            .run(profile, Request::text("fixture"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Uncertain, "{outcome:?}");
        assert_eq!(outcome.provider_status, None);
        assert!(outcome.diagnostics.contains(&diagnostic), "{outcome:?}");
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn generation_is_withheld_for_missing_model_wrong_version_and_unqualified_images() {
    let (listener, profile) = fixture(false).await;
    let peer = tokio::spawn(async move {
        catalog(&listener, false, CATALOG).await;
        catalog(&listener, false, CATALOG).await;
        version(
            &listener,
            r#"{"info":{"title":"oMLX API","version":"1.0.0"}}"#,
        )
        .await;
        inspection(
            &listener,
            Some((200, r#"{"status":"healthy"}"#)),
            Some((200, CATALOG)),
            VERSION,
            false,
        )
        .await;
        assert!(
            timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    });
    let client = crate::Client::new();
    let outcome = client
        .run(
            profile.clone(),
            Request {
                model: Some("missing".into()),
                ..Request::text("private")
            },
        )
        .await
        .unwrap()
        .result()
        .await;
    assert!(outcome.diagnostics.contains(&Diagnostic::ModelUnavailable));
    let outcome = client
        .run(profile.clone(), Request::text("private"))
        .await
        .unwrap()
        .result()
        .await;
    assert!(outcome.diagnostics.contains(&Diagnostic::ToolUnavailable));
    let mut image = Request::text("what is this?");
    image.messages[0]
        .parts
        .push(Part::png(crate::media::RED_PNG.to_vec()).unwrap());
    assert!(matches!(
        client.run(profile, image).await,
        Err(Error::CapabilityUnavailable(Capability::ImageInput))
    ));
    peer.await.unwrap();
}

#[tokio::test]
async fn encoded_limit_rejects_before_network_and_cancel_closes_dispatched_stream() {
    let (listener, mut profile) = fixture(false).await;
    profile.limits.request_bytes = 150;
    let outcome = crate::Client::new()
        .run(profile.clone(), Request::text("\u{0001}".repeat(50)))
        .await
        .unwrap()
        .result()
        .await;
    assert!(outcome.diagnostics.contains(&Diagnostic::RequestLimit));
    assert!(
        timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );

    profile.limits.request_bytes = Limits::default().request_bytes;
    let peer = tokio::spawn(async move {
        let mut connection = chat(&listener, false).await;
        connection.start_chunks().await;
        connection
            .chunk(frame(json!({"content":"partial"}), Value::Null).as_bytes())
            .await;
        let mut bytes = [0];
        assert_eq!(connection.socket.read(&mut bytes).await.unwrap(), 0);
    });
    let operation = crate::Client::new()
        .run(profile, Request::text("cancel"))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    assert_eq!(events.recv().await, Some(Event::Text("partial".into())));
    assert_eq!(operation.cancel().await.status, FinalStatus::Uncertain);
    peer.await.unwrap();
}

#[tokio::test]
async fn large_control_replies_do_not_use_the_stream_limit() {
    let (listener, mut profile) = fixture(false).await;
    profile.limits.wire_bytes = 16 * 1024;
    let peer = tokio::spawn(async move {
        let padding = " ".repeat(180_000);
        catalog(&listener, false, &format!("{CATALOG}{padding}")).await;
        version(&listener, &format!("{VERSION}{padding}")).await;
        receive(&listener, "POST /v1/chat/completions", false)
            .await
            .respond(
                200,
                "Content-Type: text/event-stream\r\n",
                &(finish() + DONE),
            )
            .await;
    });
    let outcome = crate::Client::new()
        .run(profile, Request::text("fixture"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    peer.await.unwrap();
}

#[tokio::test]
async fn oversized_control_replies_report_the_wire_limit() {
    // One byte over lets the fixture finish writing before the client closes.
    let oversized = |body: &str| body.to_owned() + &" ".repeat(1024 * 1024 + 1 - body.len());
    for (catalog_body, version_body) in [
        (oversized(CATALOG), None),
        (CATALOG.to_owned(), Some(oversized(VERSION))),
    ] {
        let (listener, profile) = fixture(false).await;
        let peer = tokio::spawn(async move {
            catalog(&listener, false, &catalog_body).await;
            if let Some(body) = version_body {
                version(&listener, &body).await;
            }
            assert!(
                timeout(Duration::from_millis(100), listener.accept())
                    .await
                    .is_err()
            );
        });
        let outcome = crate::Client::new()
            .run(profile, Request::text("private"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.diagnostics, [Diagnostic::WireLimit], "{outcome:?}");
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn control_failures_report_their_cause_and_send_no_prompt() {
    for (catalog_reply, version_reply, diagnostic) in [
        ("<html></html>", None, Diagnostic::InvalidProtocol),
        (r#"{"object":"other"}"#, None, Diagnostic::InvalidProtocol),
        (
            CATALOG,
            Some((200, r#"{"info":{"title":"Other API","version":"0.8.5"}}"#)),
            Diagnostic::InvalidProtocol,
        ),
        (CATALOG, Some((500, "")), Diagnostic::HttpStatus(500)),
    ] {
        let (listener, profile) = fixture(false).await;
        let peer = tokio::spawn(async move {
            catalog(&listener, false, catalog_reply).await;
            if let Some((status, body)) = version_reply {
                receive(&listener, "GET /openapi.json", false)
                    .await
                    .respond(status, "", body)
                    .await;
            }
            assert!(
                timeout(Duration::from_millis(100), listener.accept())
                    .await
                    .is_err()
            );
        });
        let outcome = crate::Client::new()
            .run(profile, Request::text("private"))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.diagnostics, [diagnostic], "{outcome:?}");
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn refused_connections_are_reported() {
    let (listener, profile) = fixture(false).await;
    refuse(listener).await;
    let client = crate::Client::new();
    assert_eq!(
        client.list_models(&profile).await,
        Err(Error::ModelListFailed(Diagnostic::ConnectionFailed))
    );
    let outcome = client
        .run(profile, Request::text("private"))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.diagnostics, [Diagnostic::ConnectionFailed]);
}

#[tokio::test]
async fn model_listing_reports_the_cause() {
    let oversized = " ".repeat(CONTROL_REPLY_BYTES + 1);
    for (status, body, diagnostic) in [
        (401, String::new(), Diagnostic::AuthenticationFailed),
        (200, "<html></html>".into(), Diagnostic::InvalidProtocol),
        (200, oversized, Diagnostic::WireLimit),
    ] {
        let (listener, profile) = fixture(false).await;
        let peer = tokio::spawn(async move {
            receive(&listener, "GET /v1/models", false)
                .await
                .respond(status, "", &body)
                .await;
        });
        assert_eq!(
            crate::Client::new().list_models(&profile).await,
            Err(Error::ModelListFailed(diagnostic))
        );
        peer.await.unwrap();
    }
    let (_listener, profile) = fixture(true).await;
    assert_eq!(
        crate::Client::new().list_models(&profile).await,
        Err(Error::ModelListFailed(Diagnostic::CredentialUnavailable))
    );
}

#[tokio::test]
async fn generation_settings_are_sent_only_when_set() {
    let all = OmlxOptions {
        temperature: Some(0.0),
        max_tokens: Some(300),
        top_p: Some(1.0),
        top_k: Some(0),
        min_p: Some(0.0),
        repetition_penalty: Some(1.1),
        presence_penalty: Some(-0.5),
        frequency_penalty: Some(0.25),
        seed: Some(u64::MAX),
        thinking_budget: Some(0),
        stop: vec!["END".into(), "\n\n".into()],
        enable_thinking: Some(true),
        ..OmlxOptions::default()
    };
    let thinking_off = OmlxOptions {
        enable_thinking: None,
        ..all.clone()
    };
    let expected = json!({
        "temperature": 0.0,
        "max_tokens": 300,
        "top_p": 1.0,
        "top_k": 0,
        "min_p": 0.0,
        "repetition_penalty": 1.1,
        "presence_penalty": -0.5,
        "frequency_penalty": 0.25,
        "seed": u64::MAX,
        "thinking_budget": 0,
        "stop": ["END", "\n\n"]
    });
    let (listener, profile) = fixture(false).await;
    let peer = tokio::spawn(async move {
        for (set, thinking) in [(false, false), (true, true), (true, false)] {
            let connection = chat(&listener, false).await;
            let body: Value = serde_json::from_slice(&connection.body).unwrap();
            for (key, value) in expected.as_object().unwrap() {
                let sent = set && (thinking || key != "thinking_budget");
                assert_eq!(body.get(key), sent.then_some(value), "{key}");
            }
            connection
                .respond(
                    200,
                    "Content-Type: text/event-stream\r\n",
                    &(finish() + DONE),
                )
                .await;
        }
    });
    for options in [OmlxOptions::default(), all, thinking_off] {
        let request = Request {
            options: ProviderOptions::Omlx(options),
            ..Request::text("fixture")
        };
        let outcome = crate::Client::new()
            .run(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    }
    peer.await.unwrap();
}

#[tokio::test]
async fn invalid_generation_settings_are_rejected_before_network() {
    type Set = fn(&mut OmlxOptions);
    let cases: [Set; 18] = [
        |options| options.temperature = Some(f64::NAN),
        |options| options.temperature = Some(f64::INFINITY),
        |options| options.temperature = Some(-0.1),
        |options| options.max_tokens = Some(0),
        |options| options.top_p = Some(f64::NAN),
        |options| options.top_p = Some(0.0),
        |options| options.top_p = Some(1.1),
        |options| options.min_p = Some(f64::NAN),
        |options| options.min_p = Some(-0.1),
        |options| options.min_p = Some(1.1),
        |options| options.repetition_penalty = Some(f64::NAN),
        |options| options.repetition_penalty = Some(f64::INFINITY),
        |options| options.repetition_penalty = Some(0.0),
        |options| options.presence_penalty = Some(f64::NAN),
        |options| options.presence_penalty = Some(f64::INFINITY),
        |options| options.frequency_penalty = Some(f64::NAN),
        |options| options.frequency_penalty = Some(f64::INFINITY),
        |options| options.stop = vec!["END".into(), String::new()],
    ];
    let (listener, profile) = fixture(false).await;
    for set in cases {
        let mut options = OmlxOptions::default();
        set(&mut options);
        let request = Request {
            options: ProviderOptions::Omlx(options.clone()),
            ..Request::text("private")
        };
        let result = crate::Client::new().run(profile.clone(), request).await;
        assert!(
            matches!(result, Err(Error::InvalidRequest)),
            "accepted {options:?}"
        );
    }
    assert!(
        timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

fn warmup() -> Request {
    Request {
        options: ProviderOptions::OmlxWarmup,
        ..Request::default()
    }
}

/// Answers the prompt-free checks, then waits for the load request.
async fn load(listener: &TcpListener, credentialed: bool) -> Connection {
    catalog(listener, credentialed, CATALOG).await;
    version(listener, VERSION).await;
    receive(listener, "POST /v1/models/vision:alias/load", credentialed).await
}

async fn warm(status: u16, body: &'static str) -> Outcome {
    let (listener, profile) = fixture(true).await;
    let peer = tokio::spawn(async move {
        let connection = load(&listener, true).await;
        assert!(connection.body.is_empty());
        connection.respond(status, "", body).await;
        assert!(
            timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    });
    let client = crate::Client::with_credentials(Arc::new(Key(AtomicUsize::new(0))));
    let outcome = client.run(profile, warmup()).await.unwrap().result().await;
    peer.await.unwrap();
    outcome
}

#[tokio::test]
async fn stop_strings_are_private_and_count_toward_request_bytes() {
    let (_listener, mut profile) = fixture(false).await;
    let request = Request {
        options: ProviderOptions::Omlx(OmlxOptions {
            stop: vec!["private-stop".into(), "é".into()],
            ..Default::default()
        }),
        ..Request::text("x")
    };
    assert!(!format!("{request:?}").contains("private-stop"));
    profile.limits.request_bytes = "xprivate-stopé".len() - 1;
    let client = crate::Client::new();
    assert!(matches!(
        client.run(profile.clone(), request.clone()).await,
        Err(Error::InvalidRequest)
    ));
    profile.limits.request_bytes += 1;
    let outcome = client.run(profile, request).await.unwrap().result().await;
    assert_eq!(outcome.diagnostics, [Diagnostic::RequestLimit]);
}

#[tokio::test]
async fn warmup_rejects_dot_segments_before_contacting_the_server() {
    let (_listener, mut profile) = fixture(false).await;
    let client = crate::Client::new();
    for id in [".", ".."] {
        let mut request = warmup();
        request.model = Some(id.into());
        assert!(matches!(
            client.run(profile.clone(), request).await,
            Err(Error::InvalidRequest)
        ));
        profile.model = id.into();
        assert!(matches!(
            client.run(profile.clone(), warmup()).await,
            Err(Error::InvalidRequest)
        ));
    }
}

#[tokio::test]
async fn warmup_loads_the_model_without_a_prompt() {
    for body in [
        r#"{"status":"ok","model_id":"vision:alias","message":"Loaded vision:alias"}"#,
        r#"{"status":"ok","model_id":"vision:alias","message":"Already loaded: vision:alias"}"#,
    ] {
        let outcome = warm(200, body).await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.effective_model.as_deref(), Some(MODEL));
        assert!(outcome.text.is_empty());
        assert_eq!(outcome.usage, Usage::default());
    }
}

#[tokio::test]
async fn warmup_failures_keep_their_cause() {
    use FinalStatus::{Failed, Rejected};
    for (code, status, diagnostic) in [
        (401, Rejected, Diagnostic::AuthenticationFailed),
        (404, Rejected, Diagnostic::HttpStatus(404)),
        (405, Rejected, Diagnostic::HttpStatus(405)),
        (409, Rejected, Diagnostic::HttpStatus(409)),
        (429, Failed, Diagnostic::RateLimited),
        (507, Failed, Diagnostic::HttpStatus(507)),
    ] {
        let outcome = warm(code, "").await;
        assert_eq!(outcome.status, status, "{outcome:?}");
        assert_eq!(outcome.diagnostics, [diagnostic]);
    }
    for body in [
        r#"{"status":"ok","model_id":"other"}"#,
        r#"{"status":"loading","model_id":"vision:alias"}"#,
        "<html></html>",
    ] {
        let outcome = warm(200, body).await;
        assert_ne!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.diagnostics, [Diagnostic::InvalidProtocol]);
    }
}

#[tokio::test]
async fn warmup_encodes_the_model_as_one_path_segment() {
    let (listener, mut profile) = fixture(false).await;
    profile.model = "a/b?c#d".into();
    let peer = tokio::spawn(async move {
        catalog(
            &listener,
            false,
            r#"{"object":"list","data":[{"id":"a/b?c#d"}]}"#,
        )
        .await;
        version(&listener, VERSION).await;
        receive(&listener, "POST /v1/models/a%2Fb%3Fc%23d/load", false)
            .await
            .respond(200, "", r#"{"status":"ok","model_id":"a/b?c#d"}"#)
            .await;
    });
    let outcome = crate::Client::new()
        .run(profile, warmup())
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    peer.await.unwrap();
}

#[tokio::test]
async fn warmup_can_outlast_startup_and_cancel_leaves_it_uncertain() {
    let (listener, mut profile) = fixture(false).await;
    profile.limits.startup = Duration::from_millis(500);
    let (arrived, waiting) = tokio::sync::oneshot::channel();
    let peer = tokio::spawn(async move {
        let connection = load(&listener, false).await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        connection
            .respond(200, "", r#"{"status":"ok","model_id":"vision:alias"}"#)
            .await;
        let mut connection = load(&listener, false).await;
        arrived.send(()).unwrap();
        let mut byte = [0];
        assert_eq!(connection.socket.read(&mut byte).await.unwrap(), 0);
    });
    let client = crate::Client::new();
    let outcome = client
        .run(profile.clone(), warmup())
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    let operation = client.run(profile, warmup()).await.unwrap();
    waiting.await.unwrap();
    assert_eq!(operation.cancel().await.status, FinalStatus::Uncertain);
    peer.await.unwrap();
}

#[tokio::test]
async fn warmup_accepts_only_an_empty_text_request_on_omlx() {
    let (listener, profile) = fixture(false).await;
    let mut ollama = profile.clone();
    ollama.config = ConnectorConfig::Ollama(OllamaConfig {
        endpoint: "http://127.0.0.1:11434".into(),
        credential: None,
    });
    let with_message = Request {
        options: ProviderOptions::OmlxWarmup,
        ..Request::text("private")
    };
    let with_schema = Request {
        output: OutputMode::JsonSchema(json!({"type":"object"})),
        ..warmup()
    };
    let without_warmup = Request {
        options: ProviderOptions::Omlx(OmlxOptions::default()),
        ..Request::default()
    };
    for (profile, request) in [
        (profile.clone(), with_message),
        (profile.clone(), with_schema),
        (profile, without_warmup),
        (ollama, warmup()),
    ] {
        let result = crate::Client::new().run(profile, request).await;
        assert!(matches!(result, Err(Error::InvalidRequest)));
    }
    assert!(
        timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[test]
fn ignores_environment_proxies() {
    let trap = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("http://{}", trap.local_addr().unwrap());
    crate::testing::run_isolated_test(
        "connector::omlx::tests::peer_with_proxy_environment",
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
#[ignore = "run by ignores_environment_proxies"]
async fn peer_with_proxy_environment() {
    assert_eq!(
        reply(200, "", finish() + DONE, None).await.status,
        FinalStatus::Completed
    );
}

const IMAGE_CATALOG: &str =
    r#"{"object":"list","data":[{"id":"Qwen4-35B-A3B-oQ6e-mtp","model_type":"vlm"}]}"#;

fn image_request(part: Part) -> Request {
    let mut request = Request::text("what is this?");
    request.messages[0].parts.push(part);
    request
}

#[tokio::test]
async fn qualified_image_formats_are_sent_as_data_urls() {
    for (media_type, bytes) in [
        ("image/png", crate::media::RED_PNG),
        ("image/jpeg", crate::media::PLACEHOLDER_JPEG),
        ("image/webp", crate::media::PLACEHOLDER_WEBP),
        ("image/heif", crate::media::PLACEHOLDER_HEIF),
    ] {
        let (listener, mut profile) = fixture(false).await;
        profile.model = QUALIFIED_MODEL.into();
        let peer = tokio::spawn(async move {
            let ok = Some((200, r#"{"status":"healthy"}"#));
            inspection(&listener, ok, Some((200, IMAGE_CATALOG)), VERSION, false).await;
            catalog(&listener, false, IMAGE_CATALOG).await;
            version(&listener, VERSION).await;
            let connection = receive(&listener, "POST /v1/chat/completions", false).await;
            let request: Value = serde_json::from_slice(&connection.body).unwrap();
            assert_eq!(
                request["messages"],
                json!([{"role": "user", "content": [
                    {"type": "text", "text": "what is this?"},
                    {"type": "image_url", "image_url": {
                        "url": format!("data:{media_type};base64,{}", crate::media::base64(bytes))
                    }}
                ]}])
            );
            let body = format!("{}{DONE}", finish()).replace(MODEL, QUALIFIED_MODEL);
            connection
                .respond(200, "Content-Type: text/event-stream\r\n", &body)
                .await;
        });
        let part = Part::Image {
            media_type: media_type.into(),
            bytes: bytes.to_vec(),
        };
        let outcome = crate::Client::new()
            .run(profile, image_request(part))
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(
            outcome.status,
            FinalStatus::Completed,
            "{media_type}: {outcome:?}"
        );
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn images_need_the_qualified_version_type_layout_and_container() {
    let ok = Some((200, r#"{"status":"healthy"}"#));
    let llm = IMAGE_CATALOG.replace("vlm", "llm");
    let older = VERSION.replace("0.8.5", "0.8.4");
    for (catalog, version) in [(llm.as_str(), VERSION), (IMAGE_CATALOG, older.as_str())] {
        let (listener, mut profile) = fixture(false).await;
        profile.model = QUALIFIED_MODEL.into();
        let (catalog, version) = (catalog.to_owned(), version.to_owned());
        let peer = tokio::spawn(async move {
            inspection(&listener, ok, Some((200, &catalog)), &version, false).await;
        });
        let part = Part::png(crate::media::RED_PNG.to_vec()).unwrap();
        assert!(matches!(
            crate::Client::new().run(profile, image_request(part)).await,
            Err(Error::CapabilityUnavailable(Capability::ImageInput))
        ));
        peer.await.unwrap();
    }

    // An image before the text is outside the qualified layout.
    let (listener, mut profile) = fixture(false).await;
    profile.model = QUALIFIED_MODEL.into();
    let peer = tokio::spawn(async move {
        inspection(&listener, ok, Some((200, IMAGE_CATALOG)), VERSION, false).await;
        listener
    });
    let mut request = image_request(Part::png(crate::media::RED_PNG.to_vec()).unwrap());
    request.messages[0].parts.reverse();
    assert!(matches!(
        crate::Client::new().run(profile.clone(), request).await,
        Err(Error::CapabilityUnavailable(Capability::ImageInput))
    ));
    let listener = peer.await.unwrap();

    // Unlisted or mislabeled containers fail before any connection.
    for (media_type, bytes) in [
        ("image/heic", crate::media::PLACEHOLDER_HEIF),
        ("image/avif", crate::media::PLACEHOLDER_HEIF),
        ("image/heif", crate::media::RED_PNG),
        ("image/jpeg", crate::media::PLACEHOLDER_WEBP),
    ] {
        let part = Part::Image {
            media_type: media_type.into(),
            bytes: bytes.to_vec(),
        };
        assert!(matches!(
            crate::Client::new()
                .run(profile.clone(), image_request(part))
                .await,
            Err(Error::InvalidRequest)
        ));
    }
    assert!(
        timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn encoded_image_counts_toward_the_request_limit() {
    let (listener, mut profile) = fixture(false).await;
    profile.model = QUALIFIED_MODEL.into();
    let part = Part::png(crate::media::RED_PNG.to_vec()).unwrap();
    // The raw bytes fit, but base64 and JSON framing do not.
    profile.limits.request_bytes = 300;
    let peer = tokio::spawn(async move {
        let ok = Some((200, r#"{"status":"healthy"}"#));
        inspection(&listener, ok, Some((200, IMAGE_CATALOG)), VERSION, false).await;
        assert!(
            timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    });
    let outcome = crate::Client::new()
        .run(profile, image_request(part))
        .await
        .unwrap()
        .result()
        .await;
    assert!(
        outcome.diagnostics.contains(&Diagnostic::RequestLimit),
        "{outcome:?}"
    );
    peer.await.unwrap();
}

fn fruit_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["fruit"],
        "properties": {"fruit": {"type": "string"}, "color": {"type": "string"}}
    })
}

fn schema_request(prompt: &str) -> Request {
    Request {
        output: OutputMode::JsonSchema(fruit_schema()),
        ..Request::text(prompt)
    }
}

#[tokio::test]
async fn schema_is_sent_as_response_format_and_the_reply_is_validated() {
    // A split valid object, a non-object reply, and JSON that breaks the schema.
    for (content, valid) in [
        (vec![r#"{"fruit":"#, r#" "banana"}"#], true),
        (vec!["banana"], false),
        (vec![r#"{"fruit": 7}"#], false),
    ] {
        let (listener, mut profile) = fixture(false).await;
        profile.model = QUALIFIED_MODEL.into();
        let peer = tokio::spawn(async move {
            let ok = Some((200, r#"{"status":"healthy"}"#));
            inspection(&listener, ok, Some((200, IMAGE_CATALOG)), VERSION, false).await;
            catalog(&listener, false, IMAGE_CATALOG).await;
            version(&listener, VERSION).await;
            let connection = receive(&listener, "POST /v1/chat/completions", false).await;
            let request: Value = serde_json::from_slice(&connection.body).unwrap();
            assert_eq!(request["tool_choice"], "none");
            assert_eq!(
                request["response_format"],
                json!({"type": "json_schema", "json_schema": {
                    "name": "output", "strict": true,
                    "schema": fruit_schema()
                }})
            );
            let frames: String = content
                .iter()
                .map(|text| frame(json!({"content": text}), Value::Null))
                .collect();
            let body = format!("{frames}{}{DONE}", finish()).replace(MODEL, QUALIFIED_MODEL);
            connection
                .respond(200, "Content-Type: text/event-stream\r\n", &body)
                .await;
        });
        let outcome = crate::Client::new()
            .run(profile, schema_request("name a fruit"))
            .await
            .unwrap()
            .result()
            .await;
        peer.await.unwrap();
        if valid {
            assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
            assert_eq!(outcome.structured, Some(json!({"fruit": "banana"})));
        } else {
            assert_eq!(outcome.status, FinalStatus::Failed, "{outcome:?}");
            assert!(outcome.diagnostics.contains(&Diagnostic::SchemaInvalid));
            assert_eq!(outcome.structured, None);
        }
    }
}

#[tokio::test]
async fn opt_in_allows_images_and_schema_on_a_listed_model_alias() {
    for schema in [false, true] {
        let (listener, profile) = fixture(false).await;
        let client = crate::Client::new().allow_unqualified_one_shot();
        let peer = tokio::spawn(async move {
            let ok = Some((200, r#"{"status":"healthy"}"#));
            for _ in 0..2 {
                inspection(&listener, ok, Some((200, CATALOG)), VERSION, false).await;
            }
            catalog(&listener, false, CATALOG).await;
            version(&listener, VERSION).await;
            let connection = receive(&listener, "POST /v1/chat/completions", false).await;
            let request: Value = serde_json::from_slice(&connection.body).unwrap();
            assert_eq!(request["model"], MODEL);
            assert_eq!(request["tool_choice"], "none");
            let content = if schema {
                assert_eq!(request["response_format"]["type"], "json_schema");
                r#"{"fruit":"banana"}"#
            } else {
                assert_eq!(request["messages"][0]["content"][1]["type"], "image_url");
                "banana"
            };
            let body = format!(
                "{}{}{DONE}",
                frame(json!({"content": content}), Value::Null),
                finish()
            );
            connection
                .respond(200, "Content-Type: text/event-stream\r\n", &body)
                .await;
        });
        let mut shape = RequestShape::new(
            OperationShape::OneShot,
            vec![MessageShape::new(Role::User, vec![PartShape::Text])],
        );
        let request = if schema {
            shape.json_schema = true;
            schema_request("name a fruit")
        } else {
            shape.messages[0].parts.push(PartShape::Image {
                media_type: "image/png".into(),
            });
            image_request(Part::png(crate::media::RED_PNG.to_vec()).unwrap())
        };
        let report = client.capabilities(&profile, None).await.unwrap();
        assert!(
            report
                .conditions
                .contains(&SubmissionCondition::SchemaCompiles)
        );
        assert_eq!(report.support(&shape), Ok(Support::AllowedUnqualified));
        let outcome = client.run(profile, request).await.unwrap().result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn schema_needs_the_qualified_model_and_version_and_no_image() {
    let ok = Some((200, r#"{"status":"healthy"}"#));
    let older = VERSION.replace("0.8.5", "0.8.4");
    // The fixture model is listed but unqualified; then the qualified model below the floor.
    for (model, version) in [(MODEL, VERSION), (QUALIFIED_MODEL, older.as_str())] {
        let (listener, mut profile) = fixture(false).await;
        profile.model = model.into();
        let version = version.to_owned();
        let peer = tokio::spawn(async move {
            let both = IMAGE_CATALOG.replace(
                "]}",
                &format!(r#",{{"id":"{MODEL}","model_type":"vlm"}}]}}"#),
            );
            inspection(&listener, ok, Some((200, &both)), &version, false).await;
        });
        assert!(matches!(
            crate::Client::new().run(profile, schema_request("x")).await,
            Err(Error::CapabilityUnavailable(Capability::StructuredOutput))
        ));
        peer.await.unwrap();
    }

    let (listener, mut profile) = fixture(false).await;
    profile.model = QUALIFIED_MODEL.into();
    let peer = tokio::spawn(async move {
        inspection(&listener, ok, Some((200, IMAGE_CATALOG)), VERSION, false).await;
    });
    let mut request = schema_request("what is this?");
    request.messages[0]
        .parts
        .push(Part::png(crate::media::RED_PNG.to_vec()).unwrap());
    assert!(matches!(
        crate::Client::new().run(profile, request).await,
        Err(Error::CapabilityCombinationUnavailable(_))
    ));
    peer.await.unwrap();
}

#[tokio::test]
async fn later_versions_within_the_major_qualify() {
    let ok = Some((200, r#"{"status":"healthy"}"#));
    let later = VERSION.replace("0.8.5", "0.12.1");
    let (listener, mut profile) = fixture(false).await;
    profile.model = QUALIFIED_MODEL.into();
    let peer = tokio::spawn(async move {
        inspection(&listener, ok, Some((200, IMAGE_CATALOG)), &later, false).await;
    });
    let report = crate::Client::new()
        .capabilities(&profile, None)
        .await
        .unwrap();
    peer.await.unwrap();
    assert_eq!(report.check.provider_version.as_deref(), Some("0.12.1"));
    assert_eq!(report.check.tools, StageStatus::Passed);
    for capability in [Capability::StructuredOutput, Capability::ImageInput] {
        assert!(
            report
                .check
                .capabilities
                .contains(&(capability, CapabilityStatus::Verified)),
            "{capability:?}: {report:?}"
        );
    }
}
