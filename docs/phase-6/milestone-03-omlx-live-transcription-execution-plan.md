# P6-M3 oMLX live transcription execution plan

Status: Done

Ordered, test-first tasks for the [architecture](milestone-03-omlx-live-transcription-architecture.md). Each code task leaves the suite passing and fits one commit.

## Before starting

- [x] The owner approves this plan. Record the confirmed version and API shape in the [changelog](changelog.md).
- [x] Set the three P6-M3 docs and the phase entry to `Active`, and create a branch.
- [x] Install `mlx-community/Qwen3-ASR-1.7B-bf16` in oMLX. On 2026-12-26 the catalog listed it as `Qwen3-ASR-1.7B-bf16` with type `audio_stt`. Use that ID in requests.
- [x] Load `OMLX_API_KEY` as described in the [contribution guide](../contribution-guide.md#omlx-key).
- [x] Run `cargo test --lib omlx` and confirm it passes before any change.

## Task 1: Probe the server

Use a throwaway script outside the repository and synthetic speech.

- [x] Record the message sequence for speech, a pause, more speech, and `stop`.
- [x] Measure the delay from the end of a phrase to its text, the model load time before `ready`, and the time from `stop` to `transcript.done`.
- [x] Send quiet speech, a short word, and speech over steady noise. Compare the results with the [documented thresholds](milestone-03-omlx-live-transcription-architecture.md#when-text-arrives).
- [x] Check two minutes of silence, a second session on the same model, a bad key, and a disconnect during a decode followed by a new session.
- [x] Add the results to the [research](../research/omlx-speech-transcription.md). Stop and revise the architecture if they contradict it.

## Task 2: Audio input and runtime support

Files: `src/live.rs`, `src/lib.rs`, `src/api/error.rs`, `src/connector.rs`, `src/runtime/`, and the connector tests that build a `Turn`. Test with a scripted connector.

- [x] Add failing tests for chunk sizes, language values, a full buffer, `finish`, dropping the input, and `send` after the end.
- [x] Add a failing test that a profile with no free slot returns `QueueFull`.
- [x] Add a failing test with more than 128 alternating audio and text records and no event reader. Expect no `EventOverflow`.
- [x] Add failing paused-clock tests: silence with audio flowing outlasts `no_progress`, a stalled recorder doesn't, `no_progress` applies after `finish`, and a two-hour wall limit is honored.
- [x] Implement `AudioInput`, the options, the `Turn` field, the sent-audio record, and the submission path.
- [x] Commit together with Task 3, because unused runtime code fails the lint gate.

## Task 3: WebSocket exchange and public method

Files: `Cargo.toml`, `src/client.rs`, `src/lib.rs`, `src/connector/omlx/live.rs`, `src/connector/omlx/mod.rs`, and their tests.

- [x] Add a loopback WebSocket fixture and failing tests for the start message, one ready event, text before `finish`, split speech, and the final transcript.
- [x] Add failing tests for each row of the [outcomes tables](milestone-03-omlx-live-transcription-architecture.md#outcomes).
- [x] Add a failing test that drops `next()` repeatedly while a write is blocked, then checks that the start message and every sample arrive once and in order.
- [x] Add failing tests that a ping is answered while loading, during silence, while a write is blocked, and after `finish`.
- [x] Add a failing test that installs a trace-level `log` logger and finds no API key in any record.
- [x] Add tests that chat rejects a speech model, `list_models` omits it, and `Debug` output is redacted.
- [x] Implement the exchange, its checks, and `Client::transcribe_live`, with rustdoc.
- [x] Commit: `feat(omlx): add live transcription`

## Task 4: Live verification

File: `tests/omlx_live.rs`. Keep these tests ignored by default.

- [x] Send short speech at real-time speed and check that text arrives before `finish`.
- [x] Cancel a session, then start another on the same model with a bounded retry.
- [x] Run one session longer than 30 minutes with speech and silence. Record the time from `finish` to the result, and the memory of the client and server at the start and end.
- [x] Commit: `test(omlx): verify live transcription`

## Task 5: Documentation and gate

- [x] Update the README, user guide, troubleshooting guide, support matrix, fixture inventory, and [product scope](../product-scope.md).
- [x] In the user guide, cover the audio format, the ready event, input level, sending silence, a long-session profile, retrying a busy model, and the `tungstenite` log level.
- [x] Run the [standard Cargo gate](../contribution-guide.md#required-validation).
- [x] Check the overview's completion checklist against evidence, then update the phase entry and changelog.
- [x] Commit: `docs(omlx): document live transcription`

Releasing `6.3.0` is separate work that needs the owner's direction.
