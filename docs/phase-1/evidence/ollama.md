# Ollama HTTP verification

Status: Active

Direct native `/api/chat` probes used the reference loopback endpoint, `http://127.0.0.1:8186`. The [P1-M4 qualification](#p1-m4-connector-verification) records checks through the public connector. A later [P1-M7 public connector check](optional-capabilities.md#qualified-scope) qualified one trailing PNG on this endpoint. [P1-M10 BU live parity](../milestone-10-bu-ollama-migration-overview.md#bu-live-parity) qualified one trailing JPEG on the local non-streaming profile at ports 8186, 11434, and a loopback override.

- Profile `ollama-loopback-r1`: reference endpoint, model `qwen3.6:35b-a3b`, `think: false`, bounded `num_predict`.
- Installed client: `0.40.3`. `GET /api/version` reported server version `0.40.3`.
- Workspace: no server-side workspace or native session. Requests contained only synthetic caller-owned content.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | `POST /api/chat` with `stream: false` returned HTTP success, the expected marker, `done: true`, and `done_reason: stop`. | Verified |
| Streaming | `POST /api/chat` with `stream: true` returned HTTP success. Provisional `message.content` deltas preceded the terminal `done: true` frame with `done_reason: stop`. | Verified |
| Default thinking (P1-M4 planning) | With `think` unset, `stream: true`, and `num_predict: 512`, a synthetic one-word prompt returned 173 newline-terminated frames: 171 with `message.thinking`, 1 with `message.content`, and none with both. The content had no `<think>` tags, and the stream ended with `done_reason: stop`. `/api/ps` listed no loaded models beforehand. Time to first byte was 2.18 s, and the reported `load_duration` was 2.11 s. This was a direct HTTP probe, not a library test. | Observed in one run |
| Metadata and missing model (P1-M4 planning) | `/api/show` returned HTTP 200 with a 24,351-byte body for the reference model. For a synthetic missing model, `/api/show` and `/api/chat` each returned HTTP 404 with a JSON object containing a string `error`. An unknown path returned a plain-text 404. Three malformed model names sent to `/api/chat` each returned HTTP 400 with a JSON `error`. These were direct HTTP probes that ran no inference, not library tests. | Observed in one run |
| Cancellation | The client ended the in-flight response after receiving multiple NDJSON text deltas. The captured prefix contained no terminal frame. | Local delivery stopped. Provider state uncertain. |
| Structured output | Passing the schema object in `format` returned HTTP `501`, identifying structured output as unavailable. On 2026-12-18, with the `0ce5ff81…` digest, a schema in `format`, `format: "json"`, and `response_format` on `/v1/chat/completions` each returned HTTP 501 `structured output is unavailable`. [P5-M12](../../archive/phases/phase-5/milestone-12-structured-output-overview.md) | Disabled for this profile |
| Image input | `/api/show` advertised vision. A chat request with a generated 32×32 PNG returned a model error that input was unsupported. | Rejected in this probe. Later qualified in [P1-M7](optional-capabilities.md#qualified-scope). |
| Native resume, compaction | The route sends caller-owned messages per request. | Unsupported on native chat |

## P1-M4 connector verification

The [opt-in test](../../../tests/ollama_live.rs) passed on 2026-12-01 against Ollama `0.40.3` at `http://127.0.0.1:8186`. It used the `ollama-loopback-r1` profile, reference model `qwen3.6:35b-a3b`, synthetic text, a 15-second startup deadline, a 90-second no-progress deadline, and a 120-second wall deadline.

```sh
cargo test --test ollama_live reference_ollama_connector -- --ignored --test-threads=1 --show-output
```

| Check | Observed result |
|---|---|
| Readiness | Configuration, transport, and model passed. Authentication was inapplicable, inference was unknown, and native sessions were unsupported. |
| Direct HTTP timing probe | `GET /api/ps` showed the model was already loaded. A separate bounded synthetic `POST /api/chat` reached response headers in 223.4 ms. |
| One-shot | `Completed` with first text in 35.8 ms from connector dispatch. |
| Stream with thinking disabled | Provisional text arrived before the final `Completed` outcome. First text arrived in 37.1 ms. |
| Stream with thinking unset | Progress was observed, thinking stayed out of answer text, and delivery stayed below the event limit. First text arrived in 438.7 ms and the operation completed. |
| Concurrent cancellation | One stream was cancelled after its first text. It ended `Uncertain` without a provider terminal. The other stream completed. The cancelled stream's server-side generation state was unverified. |
| Prediction limit and unavailable model | A one-token limit produced `Incomplete`. A synthetic missing model produced `Rejected` with `ModelUnavailable`. |

Cold-load timing for the public connector remains unverified. The test left the shared server's loaded model in place. Bearer authentication has [offline evidence](offline-fixtures.md#p1-m4-cases) only.

## Prior art

The existing BU adapter uses bounded response reads, explicit `done` and `done_reason` validation, structured-content parsing, separate connect and total deadlines, missing-model classification, and sanitized timing diagnostics. The shared connector carries these requirements into its bounded async interface.
