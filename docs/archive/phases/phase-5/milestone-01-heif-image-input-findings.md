# P5-M1 — Image format findings

Status: Archived

Records still-image format support by backend and alt-ai profile. The results cover the versions, formats, and request paths named below. [Backend research](../../../research/jpeg-heif-heic-backend-input.md)

## Image input support

| Backend or CLI route | JPEG | PNG | WebP | HEIF with AV1 | HEIC with HEVC | Qualified alt-ai image input |
|---|---|---|---|---|---|---|
| Ollama 0.40.3, `qwen3.6:35b-a3b`, native chat | Recognized both controls | Recognized both scenes | Recognized both scenes as lossy VP8 and lossless VP8L stills | HTTP 400 | HTTP 400 | `OllamaLocal` accepts JPEG, PNG, and simple still WebP on both qualified digests. The reference `Ollama` profile accepts PNG and simple still WebP. [P5-M10](milestone-10-webp-input-overview.md) [Public Ollama results](#public-local-ollama-image-input) |
| Codex App Server 0.178.0, `gpt-5.6-luna` | Recognized | Recognized | Recognized lossy VP8 and lossless VP8L stills | Completed with an image processing failure | Completed with an image processing failure | Inline PNG or simple still WebP on the qualified tools-off one-shot profile. [P5-M10](milestone-10-webp-input-overview.md) [HEIF and HEIC results](#codex-and-claude-code-second-round) · [JPEG and WebP results](#additional-still-format-probes) |
| Claude Code 2.1.348 print mode, `claude-sonnet-4-6` | Recognized | Recognized | Recognized lossy VP8 and lossless VP8L stills | Recognized after Claude Code converted the file to PNG | Recognized after Claude Code converted the file to PNG | None. alt-ai sends a text prompt on this route. [HEIF and HEIC results](#codex-and-claude-code-second-round) · [JPEG and WebP results](#additional-still-format-probes) |
| Qwen Code 0.30.3 ACP, local Ollama Responses endpoint | Recognized with image modality explicitly enabled | Recognized with image modality explicitly enabled | Recognized lossy VP8 and lossless VP8L stills with image modality explicitly enabled | Qwen Code omitted the image before inference | Qwen Code omitted the image before inference | None. alt-ai sends only text blocks in ACP prompts. [HEIF and HEIC results](#qwen-code-acp-second-round) · [JPEG and WebP results](#additional-still-format-probes) |
| Qwen Code headless | Text-only profile | Text-only profile | Text-only profile | Text-only profile | Text-only profile | None. The connector excludes image request shapes, so this profile was outside the live image probes. [Headless connector](../../../../src/connector/qwen/headless.rs) |

The tested HEIF file used the `avif` major brand and was `mif1`-compatible. The HEIC file used the `heic` major brand and was also `mif1`-compatible. alt-ai rejects `image/heif` and `image/heic` before dispatch, except AV1 `image/heif` on the qualified oMLX route added in [P5-M4](milestone-04-omlx-image-input-overview.md). [Request validation](../../../../src/runtime/request.rs) · [Connector support matrix](../../../phase-1/evidence/README.md)

The hosted Model Studio vision API documents BMP, JPEG, PNG, TIFF, WebP, and HEIC below 4K and JPEG and PNG from 4K to 8K. Generic HEIF is unlisted there. The tested BMP and TIFF stills each returned HTTP 400 on native local Ollama chat. The hosted endpoint was outside the live probes. [Local BMP and TIFF results](#additional-still-format-probes) · [Model Studio image limits](https://www.alibabacloud.com/help/en/model-studio/vision/#image-limits)

## Owner decisions

- Test the formats through the backend or CLI before changing alt-ai admission. Keep image conversion outside alt-ai. A caller can supply JPEG to the qualified local-only Ollama profile or PNG to a qualified PNG profile.
- The owner approved PNG and WebP on local-only Ollama after the probe rounds and directed milestone closure on 2026-12-17. [Phase 5 changelog](changelog.md#entries)

## Local Ollama first round

On 2026-12-17, a temporary loopback server on macOS 27.2.1 ran Ollama 0.40.3 with cloud features disabled. The installed vision-capable `qwen3.6:35b-a3b` model had the qualified manifest digest `ea74e05c0c271485864cebc537b70e9af425b60ad29603063c46f81fec29a318`. The server used a temporary model directory referencing the installed blobs. It was stopped after the probes.

The controls came from the repository’s two 128 × 128 synthetic scenes, [one red circle](../../../../tests/fixtures/codex/shape-a.png) and [two blue squares](../../../../tests/fixtures/codex/shape-b.png). For each scene, `sips -s format jpeg` produced the JPEG, and libheif 1.23.6 `heif-enc --avif` and `heif-enc --hevc` produced the two container variants. `heif-info -d` confirmed the brands and primary codec, and `heif-dec` decoded all four containers locally before submission. The HEIF case uses an AVIF-branded, `mif1`-compatible file with an AV1 primary image. It covers that specific HEIF variant.

Each native probe sent one user message to `POST /api/chat` with the original file bytes in the base64 `images` field and the model set to `qwen3.6:35b-a3b:local`. The wire field carries no MIME label. The settings were `stream: false`, `think: false`, `num_ctx: 8192`, `num_predict: 40`, `temperature: 0`, and a 300-second keep-alive. The same prompt requested the fill color, shape, and number of shapes for every probe.

| Input | File brand and primary codec | One red circle | Two blue squares |
|---|---|---|---|
| JPEG (`image/jpeg`) | JPEG | HTTP 200, terminal `stop`, reply `red circle 1` | HTTP 200, terminal `stop`, reply `blue square 2` |
| HEIF (`image/heif`) | `avif`, compatible `mif1`, AV1 (`av01`) | HTTP 400, no completed turn | HTTP 400, no completed turn |
| HEIC (`image/heic`) | `heic`, compatible `mif1`, HEVC (`hvc1`) | HTTP 400, no completed turn | HTTP 400, no completed turn |

All four ISO container requests returned the same server error, `qwen3.5 does not support  input`. The error text names `qwen3.5`, while the verified request and both successful replies identify `qwen3.6:35b-a3b:local`. This establishes rejection on the tested server and model path. The response does not expose the failing decoder or establish support for other codecs, brands, model builds, or Ollama versions.

The existing public API selector `ALT_AI_LOCAL_OLLAMA_ENDPOINT=<loopback-url> cargo test --locked --offline --lib ollama_local_jpeg_live -- --ignored` also passed against the same server. It verified JPEG capability, a completed provider turn, the effective model, and the expected `red circle` reply.

Callers can prepare a JPEG outside alt-ai for the qualified local-only Ollama route. The earlier [macOS smoke check](../../../research/jpeg-heif-heic-backend-input.md#local-conversion-feasibility) verified HEIC-to-JPEG conversion for one HEVC still. The standard `ConnectorConfig::Ollama` chat profile separately qualifies one PNG after text on the reference endpoint. [Reference PNG evidence](../../../phase-1/evidence/optional-capabilities.md#qualified-scope)

### Qwen model card and runtime formats

- Qwen’s exact `Qwen3.6-35B-A3B` model card shows JPEG inputs in its image examples and describes several serving frameworks. It gives no exhaustive file format list. Ollama’s exact tag page advertises vision and shows MLX and llama.cpp variants. The published Qwen-family MLX preprocessing code decodes the file into pixels before constructing vision patches. [Qwen model card](https://huggingface.co/Qwen/Qwen3.6-35B-A3B) · [Ollama model tag](https://ollama.com/library/qwen3.6:35b-a3b) · [Ollama preprocessing source](https://github.com/ollama/ollama/commit/1e85fe8e9a1ee8e6bca8ec527914b547fd384e18)
- Ollama’s current interactive CLI lists JPEG, PNG, and WebP among its accepted file types. The local 0.40.3 probes establish JPEG, PNG, and still WebP recognition on the tested routes. [Ollama CLI source](https://github.com/ollama/ollama/blob/main/cmd/interactive.go#L3286) · [Local WebP probe](#local-ollama-webp-probe)

## Local Ollama WebP probe

On 2026-12-17, the same cloud-disabled Ollama 0.40.3 loopback setup and qualified `qwen3.6:35b-a3b` digest recognized both synthetic scenes from original WebP bytes sent to `POST /api/chat`. The request settings and prompt matched the first round. The 128 × 128 fixtures used `cwebp` 1.6.0 with `-q 90` for lossy VP8 and `-lossless` for lossless VP8L. The probe checked the RIFF/WebP header, chunk type, and successful local decode with `dwebp`. [WebP encoder reference](https://developers.google.com/speed/webp/docs/cwebp) · [WebP decoder reference](https://developers.google.com/speed/webp/docs/dwebp)

| Input | One red circle | Two blue squares |
|---|---|---|
| JPEG control | `red circle 1` | `blue square 2` |
| Lossy WebP (VP8) | `red circle 1` | `blue square 2` |
| Lossless WebP (VP8L) | `red circle 1` | `blue square 2` |

All six requests returned HTTP 200 with terminal reason `stop`, and the public alt-ai JPEG test passed again. This qualifies ordinary opaque still WebP for the tested native Ollama route. Animation and alpha were outside the probe scope.

## Public local Ollama image input

On 2026-12-17, the public API verified PNG and WebP capability inspection and correctly identified both synthetic scenes in each format on Ollama 0.40.3 with the installed `ea74e05c…` digest. The existing JPEG live test passed on the same server. Run both selectors with `ALT_AI_LOCAL_OLLAMA_ENDPOINT=<loopback-url> cargo test --locked --offline --lib ollama_local_ -- --ignored`. The original `0ce5ff81…` digest retains its JPEG qualification. Offline tests cover this digest distinction and verify that admitted images reach Ollama byte for byte. [Live tests](../../../../src/runtime/tests/optional_live.rs) · [Offline wire tests](../../../../src/connector/ollama/tests.rs)

## Codex and Claude Code second round

On 2026-12-17, direct CLI probes used the [two blue squares](../../../../tests/fixtures/codex/shape-b.png) PNG as the positive control and the matching AV1-in-HEIF and HEVC-in-HEIC files from the Ollama round. These probes used the CLI protocols directly to test backend behavior behind alt-ai’s existing format admission.

| Route | PNG control | HEIF (`avif`/`mif1`, AV1) | HEIC (`heic`/`mif1`, HEVC) |
|---|---|---|---|
| Codex App Server 0.178.0, `gpt-5.6-luna`, low effort | Completed, `blue square 2` | Completed, reply reported image processing failure | Completed, reply reported image processing failure |
| Claude Code 2.1.348 print mode, `claude-sonnet-4-6`, low effort | Exit 0, `blue, square, 2` | Exit 0, `blue, square, 2` | Exit 0, `blue, square, 2` |

- **Codex.** Each fresh ephemeral thread used read-only sandboxing, approvals set to `never`, and disabled tools and MCP. The App Server `turn/start` request used an inline image data URL labeled with the source MIME type. A completed terminal alone was insufficient. Both HEIF-family replies explicitly said the image could not be processed, and the probe did not distinguish App Server preprocessing from inference-side handling.
- **Claude Code.** Each fresh print-mode process used structured stdin, tools off, empty MCP configuration, and session persistence disabled. A separate local capture using the same CLI and stdin framing observed the bytes sent to the Messages API. The PNG control was forwarded byte for byte. The AV1-in-HEIF and HEVC-in-HEIC inputs were re-encoded as 1,199-byte and 1,755-byte PNGs, respectively. The capture’s synthetic HTTP 400 marked the end of this wire check. The successful live runs show Claude Code can take both tested files as input through its own conversion. Native HEIF-family delivery to the Claude API remains unverified, and alt-ai’s Claude connector currently has no image path.

## Qwen Code ACP second round

Installed Qwen Code 0.30.3 used safe mode, no supplied MCP servers, and disabled chat recording in a temporary workspace. It declared ACP image capability and selected `qwen3.6:35b-a3b(openai-responses)` against a temporary cloud-disabled Ollama 0.40.3 endpoint with the same manifest digest as the first round. A loopback proxy inspected request types and forwarded them to Ollama’s `/v1/responses` route.

Initially the provider configuration inferred the model’s modalities. All three input formats produced outbound text only, including the PNG control. With the documented `generationConfig.modalities.image` option set to `true` in the disposable model configuration, the PNG control appeared as `input_image` with MIME type `image/png` and the model identified two blue squares. Both HEIF-family inputs still reached Ollama as text only, and their answers reported the image unavailable. These results locate the failure before Ollama inference on this Qwen Code route. The hosted Model Studio route was outside the test scope. [Qwen Code model provider settings](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/)

## Additional still format probes

On 2026-12-17, the same local Ollama 0.40.3 server configuration and qualified `qwen3.6:35b-a3b` digest received BMP and TIFF encodings of both synthetic scenes over native `POST /api/chat`. The original bytes came from macOS `sips` and decoded locally at 128 × 128. Both paired JPEG controls returned HTTP 200 and correctly described the scenes. The existing public JPEG test passed again.

| Format | Native Ollama result for both scenes |
|---|---|
| BMP (`image/bmp`) | HTTP 400, `decode image: image: unknown format`. The server reported a decoder failure. |
| TIFF (`image/tiff`) | HTTP 400, `qwen3.5 does not support  input`. The server rejected the input before a completed turn and did not identify a decoder. |

For the CLI routes, the two-blue-squares scene was submitted as PNG, JPEG, lossy WebP (VP8), and lossless WebP (VP8L). All four encodings were recognized correctly on each tested route.

| Route | Evidence |
|---|---|
| Codex App Server 0.178.0, `gpt-5.6-luna` | Each inline data URL produced a completed turn and the expected `blue square 2` reply in a fresh read-only thread with tools disabled. |
| Claude Code 2.1.348 print mode, `claude-sonnet-4-6` | Each structured stdin input reached a successful terminal. Separate loopback captures showed byte-for-byte forwarding of the PNG, JPEG, and both WebP files to the Messages API with their original MIME types. |
| Qwen Code ACP 0.30.3, `qwen3.6:35b-a3b(openai-responses)` | With `generationConfig.modalities.image` enabled, the loopback capture showed `input_image` entries with the expected MIME type for all four formats. Ollama returned HTTP 200 and Qwen returned the expected color, shape, and count for each. The offline ACP admission test `unqualified_capabilities_never_open_an_acp_session` passed, confirming alt-ai still excludes the image request before opening an ACP session. |

These probes cover the named still encodings and routes. They leave other BMP and TIFF variants, WebP animation and alpha, the hosted Model Studio endpoint, and image transport changes outside the results.

## What to record for each excluded or failed case

- **Scope** — Caller MIME type, fixture or container brand and primary codec, intended request shape, connector/profile, connector version, selected model and digest when available, and the wire format if transmitted.
- **Disposition** — Qualified native, rejected by alt-ai, unsupported on the tested backend, unverified, deferred, or inconclusive.
- **Evidence** — Date, fixture and control result, failure stage, observable outcome or sanitized error, and a reproduction command or source link when available. Distinguish connector admission, decoder failure, transport failure, and a completed answer that fails the visual check. Record documented limitations and deferred tests with their scope and source.
- **User impact** — Supported route or conversion workaround if available, and the remaining limitation if none is qualified.

The [Phase 5 exit criteria](phase-5.md#exit-criteria) require recording the native results and obtaining explicit owner approval before closure.
