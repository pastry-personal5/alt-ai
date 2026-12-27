# Connector verification evidence

Status: Active

Find tested connector versions, profile settings, and feature combinations for this checkout. For a packaged release, use the [release notes and corresponding source tag](../../../README.md#releases).

See [P1-M8 release qualification](../milestone-08-release-qualification-overview.md) for the 1.0.0 candidate and GU handoff.

## Built-in connector support

| Provider | Connector protocol | Baseline qualification | Cancellation |
|---|---|---|---|
| [oMLX](#omlx-reference-verification) | Chat Completions over loopback HTTP | oMLX `0.8.5` at port 8196 with `Qwen4-35B-A3B-oQ6e-mtp`. Authenticated discovery, text with caller history, and provisional streaming with tools disabled. [WAV uploads](../../phase-6/milestone-04-omlx-file-transcription-overview.md#verification), [file vocabulary prompts](../../phase-6/milestone-05-transcription-context-overview.md), and [live transcription](#omlx-live-transcription) on `0.8.9` with `Qwen3-ASR-1.7B-bf16`. | Local abort. Provider outcome remains uncertain without a terminal. |
| [Ollama](ollama.md#p1-m4-connector-verification) | Native HTTP chat | Ollama `0.40.3`, reference loopback endpoint, `qwen3.6:35b-a3b`. Readiness, one-shot text, and streaming. | Local abort. Provider outcome remains uncertain without a terminal. |
| [Codex](codex.md#p1-m6-connector-qualification) | App Server over stdio | Codex `0.172.0` with `gpt-5.6-luna`. Readiness, one-shot text, streaming, cached web search, and opt-in read-only filesystem MCP. | Provider-confirmed in the live checks. |
| [Claude Code](claude-code.md#p1-m14-managed-tools-qualification) | Print-mode stream JSON | Claude Code `2.1.334` with `claude-sonnet-4-6`. Readiness, one-shot text, and streaming with tools off. | Provider-confirmed in the live text check. |
| [Qwen Code](qwen-code.md#qwen-code-0284-requalification) | Stock ACP over stdio | Qwen Code `0.28.4` with `qwen3.6:35b-a3b`. Readiness, one-shot text, and streaming under Qwen’s default tool policy. | Provider-confirmed through the built-in connector. |

The table records representative baseline runs. See the [optional capability evidence](#optional-capability-evidence) for later versions qualified for specific workloads.

Qwen Code owns permissions for its built-in tools. Qwen profiles with any alt-ai allowed tool fail configuration validation. A successful `Client::check` verifies ACP initialization and leaves authentication, model, inference and tools unknown. The scoped native-session row requires an advertised resume path. See the [user guide warning](../../user-guide.md#security-warnings).

Claude Code profiles require an empty `allowed_tools` set. The project owner
deferred all alt-ai-selected Claude tools for 1.0.0 after the P1-M12 managed-hook investigation.
[P1-M12 disposition](../milestone-12-cli-tool-qualification-overview.md).
The `managed_tools` opt-in delegates tools to Claude's managed policy, and `check()` reports `tools: Unknown`.
Its live evidence is Claude Code `2.1.334` with `claude-sonnet-4-6`, under the reference host's managed policy.
That covers workspace `Read`, text delivery, and cancellation with no tool running. Subagent delegation ends with `ToolViolation`.
The [release qualification](../milestone-08-release-qualification-overview.md) records the tested `prompt_commands` cases. Claude decides which slash commands are available in print mode.
[P1-M14 evidence](claude-code.md#p1-m14-managed-tools-qualification).

## Model discovery

The [user guide](../../user-guide.md#list-and-choose-models) maps each connector to its discovery source, reported reasoning choices, and tested version. See the [Phase 2 discovery record](../../archive/phases/phase-2/milestone-01-model-discovery-overview.md#completion-checklist) and the later [Codex](../../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence) and [Claude Code](claude-code.md#model-listing) checks.

## Optional capability evidence

These capabilities are gated by the model, version, policy, and feature combination. Claude Code, Codex, Qwen Code, oMLX, and Ollama rows apply from the listed version through later versions with the same major version, so oMLX `0.8.5` covers later `0.x` releases. The patched Qwen headless build needs the exact listed version. See the [P1-M7 live scope and dispositions](optional-capabilities.md) and the [P4-M1 live evidence](../../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence).

| Connector | Structured output | Image input | Native resume | Compaction |
|---|---|---|---|---|
| [oMLX](#omlx-reference-verification) | One-shot on oMLX `0.8.5` with `Qwen4-35B-A3B-oQ6e-mtp`, text only, with thinking on or off. The server enforces the schema through `response_format`, and alt-ai validates the reply. Schema with an image is unqualified. [P5-M12](../../archive/phases/phase-5/milestone-12-structured-output-overview.md) | One user message with text then one PNG, JPEG, still WebP, or AV1 HEIF on oMLX `0.8.5` with `Qwen4-35B-A3B-oQ6e-mtp` listed as `vlm`. The model ID and version pin the scope because the catalog lacks checkpoint identity. [P5-M4](../../archive/phases/phase-5/milestone-04-omlx-image-input-overview.md) | Outside connector scope | Outside connector scope |
| [Ollama](ollama.md) | Unsupported. On 2026-12-18, Ollama `0.40.3` on port 8186 with the `0ce5ff81…` digest returned HTTP 501 for every schema route. Other endpoints and the `ea74e05c…` digest were not probed. [P5-M12](../../archive/phases/phase-5/milestone-12-structured-output-overview.md) | One trailing PNG or simple still WebP on the reference profile. The local non-streaming profile accepts JPEG, PNG, and simple still WebP on both qualified digests. [PNG on `0ce5ff81…`](../../archive/phases/phase-5/milestone-09-ollama-png-digest-overview.md) [P5-M10](../../archive/phases/phase-5/milestone-10-webp-input-overview.md) [Local image evidence](../../archive/phases/phase-5/milestone-01-heif-image-input-findings.md#public-local-ollama-image-input) | Unsupported on native chat | Unsupported on native chat |
| [Codex](codex.md) | One-shot from `0.172.0` with `gpt-5.6-luna` and tools off. Live on `0.172.0` and `0.178.0`. | One-shot inline PNG or simple still WebP. [P5-M10](../../archive/phases/phase-5/milestone-10-webp-input-overview.md) Schema also qualifies with exactly one text part followed by one PNG and explicit low effort. | From 0.172.0 with explicit persistence opt-in. Live on 0.172.0 and 0.178.0. | From 0.172.0 in retained sessions. Live on 0.172.0 and 0.178.0. |
| [Claude Code](claude-code.md) | One-shot from `2.1.334` with `claude-sonnet-4-6` and the isolated profile. Live on `2.1.334`, `2.1.348`, and `2.1.351`. | Deferred | Disabled under the qualified tool policy | Deferred |
| [Qwen Code](qwen-code.md) | P1-M9 headless one-shot on the `0.28.4-alt-ai-literal.1` build against a loopback endpoint, with GU's two schemas | Unqualified | Stock ACP from `0.29.4`, live on `0.29.4` and `0.30.3`, `qwen3.6:35b-a3b(openai-responses)`, default approvals and both persistence opt-ins. Verified on local Ollama. | Unqualified |

`Client::capabilities` reports the same rows for a whole request shape, together with the connector restrictions that rows do not record. [Inspection evidence](../../archive/phases/phase-2/milestone-03-backend-capabilities-overview.md#verification-evidence).

The [offline fixture inventory](offline-fixtures.md) links deterministic tests and sanitized fixtures.

The [P2-M2 model-selection record](../../archive/phases/phase-2/milestone-02-model-selection-overview.md#verification-evidence) links the scripted, loopback and live regressions for the selected-model API.

The [capability experiments](../../archive/phases/phase-2/milestone-04-capability-experiments-findings.md) record combined recognition, retention dispositions and paired performance results.

## oMLX reference verification

On 2026-12-17, the server at `http://127.0.0.1:8196` advertised oMLX 0.8.5 through `/openapi.json`. The authenticated catalog exposed `Qwen4-35B-A3B-oQ6e-mtp` as `vlm` and returned HTTP 401 without the bearer credential. The public API test observed the selected model in both completed turns and reported 61 input tokens and 26 output tokens per turn. Both turns recognized the word from caller-supplied history. One read only the final result, and the other also matched its provisional text to the final text. The installed catalog had no configured alternative alias for live testing. [Live test](../../../tests/omlx_live.rs) · [Offline fixtures](offline-fixtures.md#omlx-chat-completions)

With the inference key supplied in `OMLX_API_KEY` when required by the server, run:

```sh
ALT_AI_OMLX_MODEL=Qwen4-35B-A3B-oQ6e-mtp cargo test --locked --offline --test omlx_live -- --ignored --skip reference_omlx_long_live_transcription --nocapture
```

Optional `ALT_AI_OMLX_ENDPOINT` selects another plain HTTP loopback origin. The command also tests default, unset, explicit off, and opt-in thinking against `Qwen4-35B-A3B-oQ6e-mtp`. The P5-M14 live test returned the correct final answer in all four cases and emitted reasoning progress only with explicit opt-in. [P5-M14 verification](../../archive/phases/phase-5/milestone-14-omlx-thinking-overview.md#verification-record)

On 2026-12-17 the same command also ran `reference_omlx_image_formats` through the public client with thinking off. A text-only control replied `unavailable`. PNG, JPEG, lossy and lossless WebP, and AV1 HEIF were each recognized for the expected color, shape, and count, covering both scenes for PNG, JPEG, and HEIF and one scene for each WebP variant. [Image test](../../../tests/omlx_live.rs) · [P5-M4](../../archive/phases/phase-5/milestone-04-omlx-image-input-overview.md)

On 2026-12-18 the same command ran `reference_omlx_structured_output`. Inspection reported structured output as `Verified`. A prose prompt with a nested claim schema completed with a locally validated object, with thinking off and on. [Schema test](../../../tests/omlx_live.rs) · [P5-M12](../../archive/phases/phase-5/milestone-12-structured-output-overview.md)

On 2026-12-25 all nine live tests passed at least once on oMLX `0.8.9` with `Qwen4-35B-A3B-oQ6e-mtp`. [Live test](../../../tests/omlx_live.rs) · [P6-M2](../../phase-6/milestone-02-omlx-app-readiness-overview.md)

- **Output limit.** `max_tokens` of 8 returned `Incomplete` with 8 output tokens at temperatures 0.0 and 0.8. With thinking on, the same limit returned no answer text.
- **Warm-up.** An already loaded model completed in 9 ms. A cold load hasn't been tested.
- **Sampling settings.** One request with every sampling setting, a seed, and a stop string completed. Two runs with seed 42 gave similar but different text. A stop string of `5` ended a count after 4 and still reported `Completed`.
- **Thinking budget.** At the highest effort, a budget of 32 cut reasoning from 8 progress events to 3 in both runs. The reply grew from 146 to 191 output tokens, because the model worked through the problem in its answer.
- **Image formats.** The image test failed in two of its eight runs. Both failures were wrong counts for the last HEIF image, which the model otherwise described correctly.
- **Application workload.** With `wire_bytes` of 1 MiB, a JPEG caption took 0.36 seconds (4 output tokens) and a Korean two-speaker script with a JSON Schema took 0.83 seconds (82 output tokens). The caption prompt asked for Korean, but the model answered in Chinese and called the red circle the Japanese flag. The test checks completion, not language or accuracy.

On 2026-12-17 the reference oMLX server had these custom size settings: `max_image_upload_size` 50MB, `max_image_side_length` 8192, `max_request_body_size` 512MB, and `max_audio_upload_size` 100MB. These are server settings and alt-ai did not test them at their limits. At the default 4 MiB `Limits::request_bytes`, alt-ai rejects any image above about 3 MiB before oMLX can apply its own limits. With these settings, a 5712×3213 lossy WebP photo (873 KB, converted from an iPhone HEIC without resizing) was accepted and described correctly through the public client. Images above 8192 pixels on a side are not covered by tests. [Image size](../../user-guide.md#optional-capabilities)

### oMLX live transcription

On 2026-12-26 `Client::transcribe_live` passed on oMLX `0.8.9` with `Qwen3-ASR-1.7B-bf16`, listed as `audio_stt`. The tests send synthetic English speech at real-time speed. A 31-minute session transcribed all 186 phrases exactly. Real microphones and other languages weren't tested. [Results](../../phase-6/milestone-03-omlx-live-transcription-overview.md#verification-record) · [Live tests](../../../tests/omlx_live.rs)

With the inference key in `OMLX_API_KEY`, run the short test on macOS:

```sh
cargo test --locked --offline --test omlx_live reference_omlx_live_transcription -- --ignored --exact --nocapture
```

The long test, `reference_omlx_long_live_transcription`, takes 31 minutes and needs the server's process ID in `ALT_AI_OMLX_PID`. Run it by itself, because the server allows one live session per model. The general oMLX command above skips it.

## Direct image format probes

- **oMLX 0.8.5 with `Qwen4-35B-A3B-oQ6e-mtp`.** PNG, JPEG, both still WebP variants and AV1-in-HEIF were recognized. Both HEVC-in-HEIC specimens returned HTTP 400. [Format results](../../archive/milestone-02-omlx-connector-overview.md#image-probe-results)
- **Local Ollama 0.40.3 with `qwen3.6:35b-a3b`.** JPEG and lossy and lossless WebP stills were recognized. The tested BMP, TIFF, AV1-in-HEIF, and HEVC-in-HEIC stills returned HTTP 400.
- **Codex, Claude Code, and Qwen Code ACP.** All three recognized PNG, JPEG, and both WebP variants. For the tested HEIF and HEIC files, Codex reported a processing failure, Claude Code converted the files to PNG, and Qwen Code omitted the image before inference.

The optional capability table above gives public alt-ai support. [Format results and tested configurations](../../archive/phases/phase-5/milestone-01-heif-image-input-findings.md#image-input-support)
