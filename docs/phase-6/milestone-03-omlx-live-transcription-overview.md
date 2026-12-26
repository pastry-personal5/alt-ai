# P6-M3 oMLX live transcription

Status: Done

Let an application stream microphone audio to oMLX and receive text while the person is still speaking. Sessions can run for hours. This milestone adds one new client method and a WebSocket exchange.

## Why

alt-ai 6.2.0 has no speech transcription API. oMLX 0.8.9 serves live transcription at `/v1/audio/transcriptions/realtime`. The [research](../research/omlx-speech-transcription.md) records its behavior.

## Scope

**In:** live transcription on `ConnectorConfig::Omlx` over literal loopback, for models that the catalog lists as `audio_stt`. Offline fixtures, live checks, and user documentation.

**Out, with the reason:**

- **File transcription.** Moved to [P6-M4](phase-6.md#p6-m4-omlx-file-transcription).
- **Microphone capture and resampling.** The application supplies 16 kHz mono 16-bit PCM.
- **Whisper and other models.** Only Qwen3-ASR is qualified here. Others might work through the same route.
- **Reconnecting.** A lost connection ends the operation. The application decides whether to start another.
- **Prompt, word timestamps, and speaker labels.** The live route has none of them.

## Owner decisions

Decided by the project owner on 2026-12-26.

1. **Input.** Live microphone first. File transcription follows in P6-M4.
2. **Dependency.** Adding one is approved. The plan uses `tokio-tungstenite`. [Details](milestone-03-omlx-live-transcription-architecture.md#dependencies)
3. **Reference model.** `mlx-community/Qwen3-ASR-1.7B-bf16` first. oMLX lists it as `Qwen3-ASR-1.7B-bf16`.
4. **Text timing.** Text after each speech pause is good enough.
5. **Session length.** Sessions usually last over 30 minutes.
6. **Audio conversion.** The application converts its audio.
7. **Version target.** `6.3.0`. The API additions are source-compatible.
8. **API shape.** `Client::transcribe_live`, described in the [architecture](milestone-03-omlx-live-transcription-architecture.md#public-api).

## Completion checklist

- [x] The owner decisions above are recorded in the [changelog](changelog.md).
- [x] A live probe confirms the message sequence, pause timing, speech thresholds, and disconnect behavior on the installed server.
- [x] Text reaches `Event::Text` after a pause, before the application finishes the recording.
- [x] `finish` returns `Completed` with all text the server returned, including the segment it decodes after `finish`.
- [x] The first `Event::Progress` marks the server as ready, and sent audio publishes no events. More than 128 phrases with no event reader cause no `EventOverflow` within `event_bytes`.
- [x] A lost connection or missing `transcript.done` never returns `Completed`, and text already received is kept.
- [x] Silence longer than `no_progress` doesn't end a session while audio is still being sent.
- [x] A full audio buffer makes `send` wait. No accepted audio is dropped during a healthy session.
- [x] Cancelling, or dropping the audio input without `finish`, closes the connection. The server accepts a new session once its current load or decode finishes.
- [x] A profile with no free slot returns `Error::QueueFull` instead of queueing live audio.
- [x] The connection answers server pings while loading, during silence, while a write is blocked, and after `finish`.
- [x] A busy model, a rejected key, and an unsupported model each fail without sending audio.
- [x] Chat requests and `Client::list_models` still exclude speech models.
- [x] The API key appears in no log record at any level, including the WebSocket library's. alt-ai's own logs and `Debug` output contain no audio or transcript, and the user guide warns about the library's trace logs.
- [x] A live session longer than 30 minutes completes on the reference model, with the time from `finish` to the result and the memory use of both processes recorded.
- [x] The user guide, troubleshooting guide, support matrix, and product scope match the code.
- [x] The standard Cargo gate passes.

## Phase 6 review follow-up

Recheck live transcription and the shared request controls and runtime used by Phase 6 applications.

- [x] Offline tests check live request and receive limits, audio buffer retention, and fresh WebSocket masks.
- [x] Regression tests check transport reporting and capability inspection against connector behavior.
- [x] The live example preserves the final outcome when event delivery ends early.
- [x] Formatting and Clippy passed. The full suite passed with loopback access, with 304 tests passing and 54 ignored. The review used offline fixtures only.

Eight regression checks failed before the fixes and passed afterward. The [oMLX tests](../../src/connector/omlx/tests.rs) also cover stop string privacy, request sizes and warm-up routing. The [Qwen headless fixture](../../src/connector/qwen/headless/tests.rs) compares support with and without explicit reasoning on both literal builds. The revised [live example](../user-guide.md#transcribe-live-audio-with-omlx) compiled in a separate offline crate.

## Verification record

Recorded on 2026-12-26 with oMLX 0.8.9 and `Qwen3-ASR-1.7B-bf16`.

- **Server probe.** Message sequence, timing, thresholds, and disconnects are in the [research](../research/omlx-speech-transcription.md#probe-results).
- **Offline.** The [WebSocket fixtures](../../src/connector/omlx/tests/live.rs) and [runtime tests](../../src/runtime/tests/live.rs) cover the outcomes tables, pings, blocked writes, buffering, limits, and the key check on library logs.
- **Short live test.** Passed in three of three runs. The first phrase arrived while the recording was open, speech pending at `finish` was transcribed, and a new session started on the first try after a cancel.
- **Long live test.** One 31-minute session completed. All 186 phrases were transcribed exactly. The result arrived 7 ms after `finish`, with no speech left to decode. Client memory was 13 MiB in the first minute and 8 MiB at the end. Server memory was 32,867 MiB and 32,858 MiB, including its other loaded models.
- **Gate.** Formatting, Clippy, and all 297 offline tests pass.

Not tested: a real microphone, natural or non-English speech, a cold model load from disk, and sessions longer than 31 minutes.

See the [architecture](milestone-03-omlx-live-transcription-architecture.md) and [execution plan](milestone-03-omlx-live-transcription-execution-plan.md).
