# Backend capability comparison

Status: Archived

This report compares the four providers and six profile choices in alt-ai at `5c2b5cf` on 2026-12-12. It draws on the connector source, recorded qualification runs and upstream documentation. No new prompts or images were sent.

## Recommendation

Let an application answer **“Can this model describe this image in the format I need?”** before it sends the image. Today a picker can list models and a readiness check can show both image input and structured output as verified. A Codex request that combines them still fails because only the two separate uses have passed qualification.

Start with a model-specific capability query and a one-shot test that returns a validated description of a PNG on Codex. Next, try inline images with tools off on Claude Code and close the PNG/JPEG gap between Ollama profiles. For Qwen Code, establish where the image goes before enabling either input path.

## What applications can use today

These are the [recorded connector results](../phase-1/evidence/README.md) and the [P2-M1 discovery results](../archive/phases/phase-2/milestone-01-model-discovery-overview.md#completion-checklist). “Unverified” means alt-ai withholds that use. It leaves open what another version, model or protocol can do.

| Profile | Conversation and delivery | Selection and generation controls | JSON Schema | Image recognition |
|---|---|---|---|---|
| Codex App Server | User input, streamed text, optional retained text sessions with resume and compaction | List and override model, select effort | One-shot, tools off | Ordered inline PNGs, one-shot, tools off |
| Claude Code print | User text, streamed text, no resume | List and override model, select effort | Isolated one-shot | Unverified |
| Qwen Code ACP | User text, streamed text, fresh session per request | List and override model, no effort option | Unverified on ACP | Unverified |
| Qwen Code headless | User text, streamed text or final structured value | Model override, no listing | Patched build, two GU schemas exercised against a loopback fixture | Unverified |
| Ollama chat | System, user and assistant history, streamed text | List and override model, thinking on/off, prediction limit | Reference endpoint returned HTTP 501 | One trailing PNG on the reference profile |
| Ollama local-only | Same text roles, final reply only, explicit warm-up | Fixed model, context length, residency, thinking, prediction limit and temperature | Text output only | One trailing JPEG on a qualified local model digest |

Only Codex has qualified retained sessions. The other profiles leave history to the caller within their role constraints. Claude and both Qwen paths join user messages with blank lines. A fresh ACP session does not provide continuity between calls.

| Profile | Who controls tools | Evidence after cancellation |
|---|---|---|
| Codex | Off by default. Cached search and a read-only filesystem server are separate opt-ins. | Provider confirmation observed on text. |
| Claude Code | Tools off by default. Managed tools and hooks are an opt-in. Prompt commands need a further opt-in. | Text interrupt confirmed. Cancellation during tool execution remains unverified. |
| Qwen ACP | Qwen's default policy can execute built-ins even with an empty alt-ai tool set. | Original prompt response confirmed cancellation. |
| Qwen headless | Zero ordinary tool calls on the pinned build. The schema submission tool is exempt. | Local interruption left the provider outcome uncertain. |
| Both Ollama profiles | No tool execution exposed by alt-ai. | HTTP abort alone leaves the provider outcome uncertain. |

The [user guide](../user-guide.md#security-warnings) details the trust boundaries. [Readiness](../../src/client.rs) sends no inference prompt and leaves cancellation unknown. P2-M1 listing passed live on Codex `0.172.0` and Claude Code `2.1.340`. Qwen ACP `0.29.4` needed authentication and Ollama was offline for those listing checks. Earlier text and image results have their own scopes.

## Image delivery and recognition

“Upload” here means the application supplies encoded image bytes in `Part::Image` with a media type. The connector sends them inline on the prompt. There is no separate file store, reusable upload ID or image-generation step. The application needs no filesystem tool to attach pixels.

An upload control should reserve space for the full request. With the [default 4 MiB request limit](../../src/api/profile.rs), a 3 MiB image alone becomes 4 MiB of [base64](../../src/media.rs). The message envelope and prompt would push it over the limit. Show the size error before starting the turn and let the caller decide whether to resize.

| Profile | Evidence that pixels affected the answer | Best next experiment |
|---|---|---|
| [Codex](../phase-1/evidence/optional-capabilities.md#qualified-scope) | `0.172.0`, `gpt-5.6-luna`, restricted catalog, no tools. Red and blue PNGs produced different answers to the same prompt. Two PNGs were identified in order. | Put one PNG and `outputSchema` in the same `turn/start`. Require correct color, shape and count in a locally validated object. Then try JPEG separately. |
| [Claude Code](../phase-1/evidence/claude-code.md#p1-m9-schema-and-effort-preflight) | No image result. An [earlier `--file` probe](../phase-1/evidence/claude-code.md) expected a remote file ID. Schema and literal file-mention checks passed on `2.1.334` under separate tests. | Pass one text block and one base64 PNG block via print-mode stream JSON. Verify literal text, no file expansion, effective model, empty tool inventory and a matching final result. |
| [Qwen ACP](../phase-1/evidence/qwen-code.md#qwen-code-0284-requalification) | Stock `0.28.4` text passed. The agent advertises image prompts. The selected model and actual image destination still need proof. | Capture a synthetic ACP image at a controlled endpoint. Verify the direct vision model, disable or rule out alternate destinations, and withhold input if the destination cannot be established before dispatch. |
| [Qwen headless](../phase-1/evidence/qwen-code.md#headless-fallback-evaluation) | `0.28.4-alt-ai-literal.1` preserved literal text. Its schema fixture establishes no vision behavior. | Compare typed stream input against the patched stdin path. Test byte delivery, literal `@`, no ordinary tool calls and no recording before trying recognition. |
| [Ollama chat](../phase-1/evidence/optional-capabilities.md#qualified-scope) | `0.40.3`, `qwen3.6:35b-a3b`, uncredentialed `127.0.0.1:8186`. Red and blue PNGs passed. This supersedes an [earlier rejection](../phase-1/evidence/ollama.md) despite advertised vision. | Test JPEG on the same streaming profile. Try two trailing images in both orders separately. Reject interleaved text that the message-level image array cannot represent. |
| [Ollama local-only](../phase-1/milestone-10-bu-ollama-migration-overview.md#bu-live-parity) | Same version and model, approved cloud-disabled loopback server and pinned digest. JPEGs of one red circle and two blue squares passed color, shape and count checks. | Test one PNG with the same local safeguards. Preserve the `:local` suffix, digest check, final-only reply and rejection of remote execution fields. |

These small tests measure recognition of known visual facts. They do not establish OCR accuracy, document understanding or general caption quality. For OCR, use unseen short strings rendered only in the pixels, score exact transcription and record that result separately.

## Switches and arguments worth revisiting

Use typed fields for choices that affect the answer. Keep launch mechanics in the connector and permissions in the profile. The following are proposals against the current [request options](../../src/api/request.rs) and [profile settings](../../src/api/profile.rs).

| Backend | Current mapping and its limits | Proposed change |
|---|---|---|
| [Codex](../../src/connector/codex/readiness.rs) | Discovery omits `model_catalog_json`. Turns use a restricted catalog. `model/list` can report `inputModalities` and effort values such as `max` and `ultra` that the current effort enum cannot round-trip. | Surface reported modalities separately from verified uses. Preserve unfamiliar effort names for display. Make each selectable only after verifying its `turn/start.effort` mapping for the model. Keep `--disable`, `-c` and catalog selection internal. [App Server protocol](https://developers.openai.com/codex/app-server/) |
| [Claude Code](../../src/connector/claude/mod.rs) | Text uses `--input-format text`. Listing changes it to `stream-json`. `--effort` is optional. Schema uses `--json-schema` in place of partial-message output. | Select stdin framing by operation. Replace the two policy booleans with isolated, managed, and managed-with-commands choices. Keep isolation and persistence flags fixed for images. The [CLI reference](https://code.claude.com/docs/en/cli-reference) documents framing. The [Agent SDK example](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode#send-a-follow-up-with-an-image) suggests the block shape to test on the raw CLI. |
| [Qwen ACP](../../src/connector/qwen/mod.rs) | `--acp --safe-mode --approval-mode default --chat-recording=false` plus one `--model=…` argument. Initialization currently retains version and discards image metadata. | Retain the [agent's image declaration](https://github.com/QwenLM/qwen-code/blob/v0.28.4/packages/cli/src/acp-integration/acpAgent.ts) separately from model support. Use [ACP image blocks](https://agentclientprotocol.com/protocol/v1/content) with `mimeType` and base64 `data`. Treat [vision fallback](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/) as a separate disclosure decision. Preserve provider identity when bare model IDs collide. |
| [Qwen headless](../../src/connector/qwen/headless.rs) | `--max-tool-calls 0`, `--max-session-turns 4` and `--max-wall-time 540s` are fixed. `--json-schema` selects structured output. | Keep the zero cap and literal build check. Bound provider time by the smaller of its cap and the operation budget where representable. Test the turn cap against schema retries. The [headless documentation](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/) describes separate limits for schema submission. |
| [Ollama chat](../../src/connector/ollama/mod.rs) | `stream: true`, optional boolean `think`, optional `options.num_predict`. Listing tags omits per-model details. | Read [model details](https://docs.ollama.com/api-reference/show-model-details) on selection. Consider model-specific thinking levels and temperature where the [chat API](https://docs.ollama.com/api/chat) and model agree. Probe [schema output](https://docs.ollama.com/capabilities/structured-outputs) on a supporting endpoint before offering it there. |
| [Ollama local-only](../../src/connector/ollama/local.rs) | `stream: false`, required generation parameters, signed `keep_alive` and a warm-up variant using an empty conversation. | Give warm-up a dedicated operation. Replace magic numbers with unload, duration and indefinite residency choices. Share [image encoding](https://docs.ollama.com/capabilities/vision) while keeping local routing and reply validation independent. |

## Where a breaking change pays off

1. **Select the model once.** Today several option variants repeat a model override. [Preparation](../../src/runtime/request.rs) resolves it, but [capability evidence](../../src/runtime/capability.rs) is built for the profile default. A different listed model can work for text and fail an optional request. Use one model selection for inspection, qualification and submission. Keep fixed-model profiles and retained sessions pinned.
2. **Describe combinations.** A flat `ImageInput` status hides format, order, count, output mode and tool restrictions. Offer exact supported combinations with reasons for anything withheld. Separate an upstream declaration from live verification. Avoid inferring a maximum from the largest successful test.
3. **Make invalid choices harder to express.** Keep provider-specific effort and thinking controls distinct. Give callers a clear difference between omission, explicit off and a chosen value. Treat permissions, routing and persistence as profile decisions. Avoid arbitrary extra CLI arguments or HTTP fields that could override them.

## Other improvements to explore

These can be tested independently after the common model and capability work.

| Provider | Opportunity | Test that would justify it |
|---|---|---|
| Codex | Report per-turn token use in retained sessions. [Thread totals are currently omitted](../phase-1/evidence/optional-capabilities.md#qualified-scope). | Compare successive turns across resume and compaction. Expose counts only when the provider can attribute them to the matching turn without double counting. |
| Claude Code | Give parallel tool calls distinct identifiers in [tool events](../../src/api/outcome.rs). | Interleave two calls with the same name, deny one and finish the other. Verify a caller can pair each event without seeing tool arguments or results. |
| Qwen ACP | Distinguish authentication failure, a missing model and a failed session when listing. | Replay the [P2-M1 authentication failure](../archive/phases/phase-2/milestone-01-model-discovery-overview.md#completion-checklist) and a model mismatch. Offer different recovery guidance without exposing login details. |
| Qwen headless | Retire the private patch if a stock build preserves literal prompts. | Repeat the [literal-input checks](../phase-1/evidence/qwen-code.md#literal-input-build) with an existing file reference, email address, both schema fixtures and a rejected ordinary tool call. |
| Ollama | Let callers distinguish an installed model from a loaded one before deciding to warm it. | Compare the [running model list](https://docs.ollama.com/api/ps) with tags before and after an explicit warm-up. Inspecting either list should leave residency unchanged. |
