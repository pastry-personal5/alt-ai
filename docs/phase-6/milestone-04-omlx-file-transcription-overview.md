# P6-M4 oMLX file transcription

Status: Done

Let an application submit a complete audio file to oMLX and receive provisional text while the server transcribes it. Use the existing operation events, cancellation, and final outcome.

## Scope

- Use the oMLX file route over literal loopback HTTP. Upload the complete file as multipart and request streamed text.
- Qualify WAV first with `Qwen3-ASR-1.7B-bf16` on the reference oMLX server. Measure when text arrives relative to upload completion and the final event.
- Keep file transcription separate from chat and the realtime microphone path. The application reads or converts the file and supplies its bytes.
- Leave additional formats and models, vocabulary prompts, generation controls, timestamps, diarization, and non-streaming response formats for later qualification.

## Owner decisions

1. Approved the additive `Client::transcribe_file` API, with caller-owned WAV bytes, an optional model and language, and the usual operation limits.
2. Approved enabling reqwest's existing multipart feature. The lockfile adds `mime_guess` 2.0.5 (MIT), `mime` 0.3.18 and `unicase` 2.10.0 (both MIT OR Apache-2.0). All three allow Apache-2.0 distribution.
3. Target `6.4.0`. The roadmap records `6.3.0` for the completed live transcription milestone.

## Completion checklist

- [x] Record the owner decisions in the [Phase 6 changelog](changelog.md).
- [x] Probe the file route with a synthetic WAV and record the server version, model, event sequence, delta and final text relationship, usage shape, and timing. Demonstrate provisional text before completion on the reference model.
- [x] Verify that invalid RIFF/WAVE identifiers or sizes, missing or undersized format chunks, missing data chunks, truncated chunks or padding, over-budget files, and unqualified versions or model types send no audio. Verify that queued cancellation and queue expiry send no upload.
- [x] Queue a small valid WAV with spare capacity larger than the request limit. Verify that queued storage equals the file length and that the uploaded bytes match the original.
- [x] Verify that a structurally valid WAV reaches the server and a server-side decode error follows the existing HTTP status mapping without exposing the error body.
- [x] Verify the multipart route, fields, credential handling, and encoded request size at and above the limit. Keep the caller's original path and file name out of the request and logs.
- [x] Verify complete and empty transcripts, optional usage, malformed or contradictory events, interrupted responses, and retention of accepted deltas on failure.
- [x] Verify cancellation during upload and decode, delayed headers, deadline and size limits, and final result delivery after event overflow. Verify that chat and live transcription retain their existing behavior.
- [x] Compile the user guide example and update the README, product scope, troubleshooting guide, support matrix, and offline fixture inventory.
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and record the live evidence.
- [x] Verify empty SSE data events fail file transcription while silence with a valid terminal succeeds.

See the [architecture and execution sequence](milestone-04-omlx-file-transcription-architecture.md).

## Code review follow-up

Review the shared runtime, inputs, transports and built-in connectors for application-visible failures. Preserve the existing API, dependencies and qualification rules.

- [x] Reproduce incorrect byte-limit diagnostics and verify the fixes at and above the limits.
- [x] Verify that malformed catalogs, image metadata and CLI profile values fail safely.
- [x] Exercise early, duplicate and contradictory provider replies with offline fixtures. Verify that incomplete writes cannot yield successful turns.
- [x] Test that the Qwen literal build keeps writes inside staging and preserves an ordinary source tree.
- [x] Verify that the Claude cancellation fixture accepts a confirmed interrupt or completion under parallel load and still times out when the peer stays silent.
- [x] Verify oMLX file and live transcription, chat and the other connectors with the standard Cargo gate. Update affected documentation and record the results.

The [offline review fixtures](../phase-1/evidence/offline-fixtures.md#p6-m4-review-cases) reproduce the catalog panic, invalid inputs, incorrect byte accounting and contradictory replies. Local Ollama retains partial text and usage on a length stop. The Qwen builder rejects symbolic links along every staged write path.

On 2026-12-27 the first parallel test run timed out waiting for a Claude fixture to acknowledge cancellation. The case passed in isolation. The fixture now uses the normal stop budget for responding peers and a short deadline for the silent peer. The full rerun passed 329 unit and three integration tests with 55 opt-in tests ignored. Formatting, Clippy across all targets with warnings denied, rustdoc, and all four isolated builder tests passed. This review used offline fixtures only.

## Verification

On 2026-12-27 the loopback oMLX 0.8.9 server ran `Qwen3-ASR-1.7B-bf16`. A 49,808-byte synthetic speech WAV yielded the first delta 98 ms after the HTTP client finished sending and the terminal at 146 ms. Six `transcript.text.delta` strings concatenated exactly to the `transcript.text.done` text. The terminal included `usage.type=tokens` with input, output and total token counts. A clean EOF followed. The server accepted `language=en` and automatic detection. A wrong key returned 401 and a missing model returned 404. Disconnecting after the first token allowed a successful follow-up. Server-side cancellation timing remains unobservable.

The ignored `reference_omlx_file_transcription` test in `tests/omlx_live.rs` used macOS synthesized speech. From submission, the first text arrived at 110 ms and the operation completed at 190 ms with the expected sentence. These samples measure one warm setup. They give no general accuracy or cold-load guarantee. Both 2 s and 120 s silent WAVs generated invented speech. The latter used 3,840,044 bytes and delivered first and last events around 402 and 547 ms after starting the probe. Empty output is covered by a fixture.

The [loopback tests](../../src/connector/omlx/tests/live.rs) cover validation, queueing, multipart boundaries, failure, interruption, overflow and cancellation. The queue stores a boxed byte slice. The retained-capacity case checks the allocation and the queued upload case compares the bytes at the peer. The guide example compiled against the local crate with rustc. The final reference rerun saw the first delta at 114 ms and completion at 193 ms.

The formatting check, Clippy across all targets with warnings denied, `cargo test` (314 unit tests and three integration tests passed, 55 ignored), and `cargo doc --no-deps` passed. The reference file test ran separately. The fixture verifies the no-progress deadline against a stalled response. The probe established a successful 3.84 MB upload, leaving the server's maximum upload size and internal stall timeout unmeasured.

## v6.4.0 release

- [x] Verify formatting, Clippy, offline tests and the packaged crate.
- [x] Verify the GitHub tag, release and downloadable crate against the release commit.

The [v6.4.0 release](https://github.com/pastry-personal5/alt-ai/releases/tag/v6.4.0) tag and packaged Git metadata match `9ca08575c2be23acb3c5be864977682e2174a5ec`. Formatting, Clippy, 332 Rust tests and four script tests passed. Cargo verified 230 packaged files by compiling the crate. The local and downloaded archives share SHA-256 `953b7fc7a4dd95765b159043fcf3cb52bda29d40a8de5f4ad752568407b5e399`.
