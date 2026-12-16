# P5-M1 — Image format findings

Status: Active

Records the current disposition of JPEG, HEIF, and HEIC for each built-in backend. Update these notes with probe and qualification results as evidence becomes available. [Backend research](../research/jpeg-heif-heic-backend-input.md)

## Current dispositions

| Profile | JPEG (`image/jpeg`) | HEIF (`image/heif`) | HEIC (`image/heic`) |
|---|---|---|---|
| Local Ollama | Live-qualified for one trailing JPEG in a non-streaming text request. The public JPEG test and both native controls passed in this round. | Ollama rejected both tested AV1-in-HEIF stills with HTTP 400. alt-ai rejects this MIME type before dispatch. | Ollama rejected both tested HEVC-in-HEIF stills with HTTP 400. alt-ai rejects this MIME type before dispatch. |
| Reference Ollama chat | alt-ai image admission is scoped to PNG on this profile. | alt-ai rejects the input. Native decoding is unverified for this route. | alt-ai rejects the input. Native decoding is unverified for this route. |
| Codex App Server | OpenAI documents JPEG for vision. alt-ai currently admits inline PNG on the qualified one-shot routes. JPEG qualification is deferred. | The direct App Server turn completed with an image processing failure. | The direct App Server turn completed with an image processing failure. |
| Claude Code print mode | Claude’s API accepts JPEG. alt-ai generation sends text stdin. Inline JPEG qualification is deferred. | Claude Code accepted the tested file via structured stdin and converted it to PNG for the Messages API. | Claude Code accepted the tested file via structured stdin and converted it to PNG for the Messages API. |
| Qwen Code ACP | ACP can carry typed JPEG bytes. alt-ai currently sends text blocks. JPEG qualification is deferred. | Qwen Code omitted the image from the Ollama Responses request even with vision explicitly enabled. | Qwen Code omitted the image from the Ollama Responses request even with vision explicitly enabled. Hosted Model Studio separately documents HEIC and was outside this round. |
| Qwen Code headless | alt-ai builds a text prompt on this profile. JPEG delivery is unqualified. | alt-ai builds a text prompt on this profile. HEIF delivery is unqualified. | alt-ai builds a text prompt on this profile. HEIC delivery is unqualified. |

Sources for current admission and prior qualification are the [shared request validation](../../src/runtime/request.rs) and the [connector support matrix](../phase-1/evidence/README.md). Provider documentation and the local conversion smoke check are linked in the [research findings](../research/jpeg-heif-heic-backend-input.md).

## Local Ollama first round

On 2026-12-17, a temporary loopback server on macOS 27.2.1 ran Ollama 0.40.3 with cloud features disabled. The installed vision-capable `qwen3.6:35b-a3b` model had the qualified manifest digest `ea74e05c0c271485864cebc537b70e9af425b60ad29603063c46f81fec29a318`. The server used a temporary model directory referencing the installed blobs. It was stopped after the probes.

The controls came from the repository’s two 128 × 128 synthetic scenes, [one red circle](../../tests/fixtures/codex/shape-a.png) and [two blue squares](../../tests/fixtures/codex/shape-b.png). For each scene, `sips -s format jpeg` produced the JPEG, and libheif 1.23.6 `heif-enc --avif` and `heif-enc --hevc` produced the two container variants. `heif-info -d` confirmed the brands and primary codec, and `heif-dec` decoded all four containers locally before submission. The HEIF case uses an AVIF-branded, `mif1`-compatible file with an AV1 primary image. It covers that specific HEIF variant.

Each native probe sent one user message to `POST /api/chat` with the original file bytes in the base64 `images` field and the model set to `qwen3.6:35b-a3b:local`. The wire field carries no MIME label. The settings were `stream: false`, `think: false`, `num_ctx: 8192`, `num_predict: 40`, `temperature: 0`, and a 300-second keep-alive. The same prompt requested the fill color, shape, and number of shapes for every probe.

| Input | File brand and primary codec | One red circle | Two blue squares |
|---|---|---|---|
| JPEG (`image/jpeg`) | JPEG | HTTP 200, terminal `stop`, reply `red circle 1` | HTTP 200, terminal `stop`, reply `blue square 2` |
| HEIF (`image/heif`) | `avif`, compatible `mif1`, AV1 (`av01`) | HTTP 400, no completed turn | HTTP 400, no completed turn |
| HEIC (`image/heic`) | `heic`, compatible `mif1`, HEVC (`hvc1`) | HTTP 400, no completed turn | HTTP 400, no completed turn |

All four ISO container requests returned the same server error, `qwen3.5 does not support  input`. The error text names `qwen3.5`, while the verified request and both successful replies identify `qwen3.6:35b-a3b:local`. This establishes rejection on the tested server and model path. The response does not expose the failing decoder or establish support for other codecs, brands, model builds, or Ollama versions.

The existing public API selector `ALT_AI_LOCAL_OLLAMA_ENDPOINT=<loopback-url> cargo test --locked --offline --lib ollama_local_jpeg_live -- --ignored` also passed against the same server. It verified JPEG capability, a completed provider turn, the effective model, and the expected `red circle` reply.

Callers can prepare a JPEG outside alt-ai for the qualified local-only Ollama route. The earlier [macOS smoke check](../research/jpeg-heif-heic-backend-input.md#local-conversion-feasibility) verified HEIC-to-JPEG conversion for one HEVC still. The standard `ConnectorConfig::Ollama` chat profile separately qualifies one PNG after text on the reference Ollama 0.40.3 and `qwen3.6:35b-a3b` endpoint. `ConnectorConfig::OllamaLocal` accepts JPEG only. [Ollama PNG evidence](../phase-1/evidence/optional-capabilities.md#qualified-scope) · [Local profile validation](../../src/connector/ollama/local.rs)

## Codex and Claude Code second round

On 2026-12-17, direct CLI probes used the [two blue squares](../../tests/fixtures/codex/shape-b.png) PNG as the positive control and the matching AV1-in-HEIF and HEVC-in-HEIC files from the Ollama round. These probes used the CLI protocols directly to test backend behavior behind alt-ai’s existing format admission.

| Route | PNG control | HEIF (`avif`/`mif1`, AV1) | HEIC (`heic`/`mif1`, HEVC) |
|---|---|---|---|
| Codex App Server 0.178.0, `gpt-5.6-luna`, low effort | Completed, `blue square 2` | Completed, reply reported image processing failure | Completed, reply reported image processing failure |
| Claude Code 2.1.348 print mode, `claude-sonnet-4-6`, low effort | Exit 0, `blue, square, 2` | Exit 0, `blue, square, 2` | Exit 0, `blue, square, 2` |

- **Codex.** Each fresh ephemeral thread used read-only sandboxing, approvals set to `never`, and disabled tools and MCP. The App Server `turn/start` request used an inline image data URL labeled with the source MIME type. A completed terminal alone was insufficient. Both HEIF-family replies explicitly said the image could not be processed, and the probe did not distinguish App Server preprocessing from inference-side handling.
- **Claude Code.** Each fresh print-mode process used structured stdin, tools off, empty MCP configuration, and session persistence disabled. A separate local capture using the same CLI and stdin framing observed the bytes sent to the Messages API. The PNG control was forwarded byte for byte. The AV1-in-HEIF and HEVC-in-HEIC inputs were re-encoded as 1,199-byte and 1,755-byte PNGs, respectively. The capture’s synthetic HTTP 400 marked the end of this wire check. The successful live runs show Claude Code can take both tested files as input through its own conversion. Native HEIF-family delivery to the Claude API remains unverified, and alt-ai’s Claude connector currently has no image path.

## Qwen Code ACP second round

Installed Qwen Code 0.30.3 used safe mode, no supplied MCP servers, and disabled chat recording in a temporary workspace. It declared ACP image capability and selected `qwen3.6:35b-a3b(openai-responses)` against a temporary cloud-disabled Ollama 0.40.3 endpoint with the same manifest digest as the first round. A loopback proxy inspected request types and forwarded them to Ollama’s `/v1/responses` route.

Initially the provider configuration inferred the model’s modalities. All three input formats produced outbound text only, including the PNG control. With the documented `generationConfig.modalities.image` option set to `true` in the disposable model configuration, the PNG control appeared as `input_image` with MIME type `image/png` and the model identified two blue squares. Both HEIF-family inputs still reached Ollama as text only, and their answers reported the image unavailable. These results locate the failure before Ollama inference on this Qwen Code route. The hosted Model Studio route was outside the test scope. [Qwen Code model provider settings](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/)

## What to record for each excluded or failed case

- **Scope** — Caller MIME type, fixture or container brand and primary codec, intended request shape, connector/profile, connector version, selected model and digest when available, and the wire format if transmitted.
- **Disposition** — Qualified native, rejected by alt-ai, unsupported on the tested backend, unverified, deferred, or inconclusive.
- **Evidence** — Date, fixture and control result, failure stage, observable outcome or sanitized error, and a reproduction command or source link when available. Distinguish connector admission, decoder failure, transport failure, and a completed answer that fails the visual check. Record documented limitations and deferred tests with their scope and source.
- **User impact** — Supported route or conversion workaround if available, and the remaining limitation if none is qualified.

The [Phase 5 exit criteria](phase-5.md#exit-criteria) require recording the native results and obtaining explicit owner approval before closure.
