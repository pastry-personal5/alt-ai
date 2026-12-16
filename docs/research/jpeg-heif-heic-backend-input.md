# JPEG, HEIF, and HEIC input across backends

Status: Active

This research supports [P5-M1](../phase-5/milestone-01-heif-image-input-overview.md). JPEG already works on the qualified local Ollama route. Native HEIC has a documented hosted Qwen route. The local conversion experiment provides evidence for a caller-side workaround.

## Format scope

JPEG uses `image/jpeg` for both `.jpg` and `.jpeg`. HEIF is a container family that can hold images encoded with different codecs. HEIC is the HEVC-coded subset with specific compatible brands. The registrations for `image/heif` and `image/heic` overlap for some files, so inspect container brands and the primary image's codec before claiming support. A renamed HEIC fixture cannot establish coverage of additional HEIF codecs. [IANA registration](https://www.iana.org/assignments/media-types/image/heif)

## Connector findings

| Backend and route | JPEG | Native HEIF and HEIC | Qualification and caller options |
|---|---|---|---|
| **Ollama native chat** | Live-qualified for one JPEG after text on the non-streaming local Ollama 0.40.3 profile with `qwen3.6:35b-a3b` and a qualified digest. | The REST API carries base64 bytes. Ollama documents JPEG and PNG examples, and its current interactive CLI image allowlist omits HEIF and HEIC. The REST documentation leaves native support on the exact server and model combination unverified. | Run one direct native probe per MIME/container case with a JPEG control on the qualified local profile. If native delivery fails, callers can convert the primary still image to JPEG before submitting it through that profile. [Ollama vision docs](https://docs.ollama.com/capabilities/vision) · [CLI source](https://github.com/ollama/ollama/blob/main/cmd/interactive.go) · [Live JPEG evidence](../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence) |
| **Codex App Server** | OpenAI documents JPEG for vision input, and App Server has an image item. alt-ai currently emits only PNG data URLs, so JPEG is a candidate for qualification on the same inline route. | OpenAI’s documented vision input formats omit both. App Server’s `localImage` takes a path and provides no promise of HEIF decoding. | Callers can convert to PNG for the existing qualified inline route. If JPEG is later in scope for Codex, qualify `data:image/jpeg` with the tools-off profile and selected vision model. [App Server turn inputs](https://learn.chatgpt.com/docs/app-server#turns) · [OpenAI vision formats](https://developers.openai.com/api/docs/guides/images-vision#image-input-requirements) · [alt-ai serializer](../../src/connector/codex/mod.rs) |
| **Claude Code print mode** | The Claude Messages API accepts JPEG. Claude Code documents structured stdin in print mode, and alt-ai currently sends text stdin for generation. Inline JPEG delivery on the installed Claude Code version needs a wire and vision probe under the isolated profile. | The Claude vision API format list omits both. | Qualify inline JPEG or PNG support in the Claude Code connector before recommending either as a caller-side workaround for this route. Preserve the existing tools-off policy. [Claude vision formats](https://platform.claude.com/docs/en/build-with-claude/vision#supported-formats) · [Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference) · [alt-ai connector](../../src/connector/claude/mod.rs) |
| **Qwen Code via ACP** | ACP can carry JPEG as a typed base64 image block when the agent advertises image prompt support. Qwen Code 0.29.4 maps image blocks to inline media, and alt-ai currently sends only text blocks. | Alibaba Cloud Model Studio documents `image/heic` for hosted Qwen vision requests. Its list omits generic `image/heif`. The alt-ai reference ACP session uses an Ollama endpoint and a different model deployment. | Add and qualify ACP image framing for the exact agent, endpoint, and vision model. A hosted HEIC probe would also need to verify that the configured adapter delivers the MIME type and image bytes to Model Studio. [ACP image blocks](https://agentclientprotocol.com/protocol/v1/content#image-content) · [Qwen Code 0.29.4 source](https://github.com/QwenLM/qwen-code/blob/v0.29.4/packages/cli/src/acp-integration/session/Session.ts) · [Model Studio vision formats](https://www.alibabacloud.com/help/en/model-studio/vision/#image-limits) · [alt-ai ACP connector](../../src/connector/qwen/mod.rs) |

The separate Qwen Code headless profile currently builds a text prompt. ACP image blocks would apply only to the ACP profile. [Headless connector](../../src/connector/qwen/headless.rs)

## Local conversion feasibility

- On reference macOS 27.2.1 (26B131), a local `sips` smoke test encoded the synthetic 320 × 240 JPEG fixture as HEIC, then decoded that file to JPEG and PNG at the original dimensions. Its header had major brand `heic` and compatible brand `mif1`. The test used temporary files and checked format and dimensions. The first run failed during HEIC encoding inside the execution sandbox, and the rerun with access to system image services succeeded. [Synthetic JPEG fixture](../../tests/fixtures/ollama/red-circle.jpg)
- For an in-process implementation on the reference platform, evaluate Image I/O with caller-owned bytes and primary-image selection. If broader platform coverage is needed, libheif is a candidate with codec-specific build options and resource limits. Any dependency or build tool change requires owner approval. [Apple Image I/O](https://developer.apple.com/documentation/imageio/cgimagesource) · [libheif](https://github.com/strukturag/libheif)
- Check declared media type, container, and supported primary-image codec. Test orientation, color, and the handling of auxiliary images. Bound input size, decoded dimensions and memory, converted size, and the resulting wire request. When converting, encode the primary pixels without copying source metadata.

## Proposed qualification order

1. Probe raw HEIF and HEIC on the existing local Ollama version and model digest with a paired JPEG control. Verify that answers identify known color, shape, and count. A successful HTTP response alone can still miss the image.
2. Record unsupported formats and any caller-side workaround. Use a HEIC fixture and a separately validated HEIF fixture. Document the exact MIME types, brands, and codecs covered.
3. Treat Claude Code and Qwen ACP image support, and native JPEG on Codex, as separate connector qualifications if that scope is requested.

This review ran a local format conversion check. The [P5-M1 native Ollama results](../phase-5/milestone-01-heif-image-input-findings.md#local-ollama-first-round) record the subsequent inference probes and the pending owner review.
