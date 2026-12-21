# P5-M2 — oMLX connector

Status: Done

Add oMLX as a built-in local HTTP connector with a default origin of `http://127.0.0.1:8196`. Qualify discovery and text on the installed reference server, then test which still-image formats can be enabled through the public client.

## Scope

- Connect to the caller-managed oMLX server on the Apple silicon reference system. Accept an explicit plain HTTP loopback origin and an optional inference credential reference.
- Offer prompt-free readiness, model discovery, and capability inspection. Support caller-selected chat model IDs and caller-managed text history. One `Client::run` operation provides a final result and an optional provisional event stream.
- Test PNG, JPEG, lossy and lossless still WebP, AV1-in-HEIF, and HEVC-in-HEIC using the P5-M1 recognition controls. Enable each format only when live recognition, observable deployment and model identity, validation, and public admission agree. The milestone can complete with text support and documented image dispositions. [P5-M1 controls and format findings](phases/phase-5/milestone-01-heif-image-input-findings.md)
- Initial scope is limited to loopback inference access. Remote endpoints, server and model management, native sessions and compaction, tool execution, external image URLs, image conversion, and structured output are outside the milestone.

## Reference system

On 2026-12-17 the installed app bundle reported version 0.8.5. A direct request to `http://127.0.0.1:8196/health` returned HTTP 200 with `status: healthy`, and unauthenticated `GET /v1/models` returned HTTP 401. The authenticated catalog and serving version were then confirmed. [Reference verification and command](../phase-1/evidence/README.md#omlx-reference-verification) [oMLX 0.8.5 API documentation](https://github.com/jundot/omlx/blob/v0.8.5/README.md#api-compatibility)

## Image probe results

The oMLX 0.8.5 server received original inline data-URL bytes over SSE Chat Completions for `Qwen4-35B-A3B-oQ6e-mtp`. Each request used one user message with one text part followed by one still image and disabled tools. Every request used `temperature: 0`, `max_tokens: 384`, and the same prompt: “What are the fill color, shape, and number of shapes in the image? Answer only with the three values, or say unavailable if there is no image.” The text-only control replied `unavailable`. PNG, JPEG, both WebP variants, and AV1-in-HEIF finished with `stop` and `[DONE]` for both scenes. The files were prepared using the [P5-M1 scenes and encodings](phases/phase-5/milestone-01-heif-image-input-findings.md#local-ollama-first-round).

| MIME and encoding | One red circle | Two blue squares |
|---|---|---|
| `image/png`, PNG | Recognized | Recognized |
| `image/jpeg`, JPEG | Recognized | Recognized |
| `image/webp`, opaque lossy VP8 | Recognized | Recognized |
| `image/webp`, opaque lossless VP8L | Recognized | Recognized |
| `image/heif`, `avif`/`mif1` with AV1 (`av01`) | Recognized | Recognized |
| `image/heic`, `heic`/`mif1` with HEVC (`hvc1`) | HTTP 400 before a stream | HTTP 400 before a stream |

The inference catalog exposed only a mutable model selection with a declared `vlm` type and no backing checkpoint identity. All six formats remain unqualified through alt-ai. The HTTP 400 result identifies rejection on this tested route and leaves the decoder failure stage unresolved.

## Completion checklist

- [x] Write and index [the oMLX research snapshot](../research/omlx-features-and-connections.md) as a snapshot as of 2026-12-17. Cover oMLX features, supported API and client connections, and implications for alt-ai. Cite versioned sources and identify which claims come from observations on the reference system. [Research scope](milestone-02-omlx-connector-architecture.md#research-deliverable)
- [x] Confirm the serving version and authentication mode at port 8196. Record the catalog, selected IDs, and model configuration used for the live probes.
- [x] Verify built-in registration, the default port, normalized explicit loopback origins, endpoint access reporting, and credential resolution. Offline tests cover rejected origins, redirects, proxies, and secret redaction.
- [x] Exercise `Client::check`, `Client::list_models`, and `Client::capabilities` through the built-in connector without sending a prompt. Cover startup loading, incompatible catalogs, missing or non-chat models, aliases, and authentication errors. Verify the selected model is checked before a prompt is sent.
- [x] Verify live text through `Client::run` with caller-supplied history and a model override. Exercise final-result-only and event-consuming callers. Record model attribution, terminal status, and usage where reported. Offline fixtures verify tools-off request framing, fragmented SSE, failure outcomes, cancellation, and limit enforcement.
- [x] Record a live result or concrete blocker for each image candidate. For every admitted format, prove recognition via the public API, matching inspection and admission, byte-for-byte delivery, and withholding of generation when model or deployment evidence is missing or changed.
- [x] Update the README, user guide, troubleshooting guide, connector support matrix, and offline fixture inventory. Link sanitized evidence and reproducible opt-in live commands from the support matrix.
- [x] Passed the [standard Cargo gate](../contribution-guide.md#required-validation). The default suite passed 251 tests, and the opt-in reference oMLX test passed separately. [Phase 5 milestone status](phases/phase-5/phase-5.md#p5-m2--omlx-connector)

See the [architecture plan](milestone-02-omlx-connector-architecture.md) for the implementation and verification sequence.

## Per-request thinking follow-up

- [x] Expose a typed oMLX setting that distinguishes thinking on, thinking off, and the server default.
- [x] Verify both boolean values and omission on the wire, and reject oMLX settings on other providers. [Loopback fixtures](../../src/connector/omlx/tests.rs)
- [x] Verify thinking on and off against the reference model through the public client. [Reference evidence](../phase-1/evidence/README.md#omlx-reference-verification)
- [x] Document the setting and pass the standard Cargo gate. The default suite passed 252 tests, and both opt-in oMLX tests passed. [Setup](../user-guide.md#configure-omlx)

## Implementation review follow-up

- [x] Preserve prompt-free catalog and version observations when health stalls. Verify that credential failure still permits an unauthenticated version observation and that an empty version is treated as unknown. [Loopback fixtures](../../src/connector/omlx/tests.rs)
- [x] Confirm a successful or incomplete stream terminal only after the HTTP response ends cleanly. Verify malformed trailing data, stalled response closure, and raw SSE record and wire limits. [Fixture inventory](../phase-1/evidence/offline-fixtures.md#omlx-chat-completions)
- [x] Pass the standard Cargo gate. Formatting and Clippy passed. All 255 default tests passed on rerun after one Qwen readiness fixture timed out.
- [x] Rerun both opt-in oMLX tests on version 0.8.5 with `Qwen4-35B-A3B-oQ6e-mtp`. Both passed, covering authenticated discovery, final text, provisional events, and thinking on and off. [Reference commands](../phase-1/evidence/README.md#omlx-reference-verification)
