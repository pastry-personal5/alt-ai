# P6-M3 oMLX live transcription architecture

Status: Done

Add a push-audio input beside the existing `Operation` and reuse its events, result, cancellation, and deadlines. The [overview](milestone-03-omlx-live-transcription-overview.md) has the scope and owner decisions.

## Public API

The owner approved this shape on 2026-12-26.

```rust
let (audio, operation) = client
    .transcribe_live(profile, LiveTranscriptionOptions::default())
    .await?;

// The first Event::Progress means that the server is ready for speech.
audio.send(samples).await?; // Vec<i16>, 16 kHz mono
audio.finish();             // no more audio; collect the remaining text
let outcome = operation.result().await;
```

| Item | Behavior |
|---|---|
| `LiveTranscriptionOptions` | `#[non_exhaustive]`. Optional `model`, `language`, and `RequestLimits`. |
| `AudioInput::send` | Takes 1 to 16,000 samples, up to one second. Waits while the 16-chunk buffer is full. |
| `AudioInput::finish` | Consumes the input and ends the recording normally. |
| Dropping `AudioInput` | Cancels the operation, so a crashed recorder can't produce a transcript that looks complete. |
| `Error::AudioInputClosed` | Returned by `send` after the operation ends. |

- **Model.** The profile uses the exact ID from oMLX's `/v1/models`, which is `Qwen3-ASR-1.7B-bf16` on the reference server. The Hugging Face name with its `mlx-community/` prefix fails as `ModelUnavailable`.
- **Language.** Omit it for automatic detection per segment. Otherwise use an ISO code or English name. The server doesn't reject unknown values and puts them in the model's prompt, so alt-ai accepts only ASCII letters and hyphens and rejects `auto`. It can't detect other wrong values.
- **Readiness.** `ready` produces the operation's only `Event::Progress`. Applications should start recording then, or keep their own bounded buffer. Audio sent earlier waits in the 16-chunk buffer, which holds 16 seconds of one-second chunks but only 320 ms of 20 ms chunks.
- **Busy profile.** `transcribe_live` returns `Error::QueueFull` when no slot is free. Queued live audio would be stale.

Invalid chunk sizes, an invalid language, and a profile that isn't oMLX return `Error::InvalidRequest`. Audio callbacks usually can't wait, so the application passes chunks to an async task that calls `send`.

`Part::Audio` was rejected because `Part` is exhaustive, which would force a major version, and because a request is complete when submitted.

## Affected modules

| File | Change |
|---|---|
| `Cargo.toml` | The [dependencies](#dependencies) below |
| `src/live.rs` (new), `src/lib.rs` | `AudioInput` and `LiveTranscriptionOptions` |
| `src/client.rs`, `src/runtime/mod.rs` | `transcribe_live`, and submission without queueing |
| `src/api/error.rs` | `Error::AudioInputClosed` |
| `src/runtime/request.rs` | Validation that allows no messages for live audio |
| `src/connector.rs` | Optional audio receiver on `Turn`, and a record kind for sent audio |
| `src/runtime/supervisor.rs` | Sent audio resets `no_progress` without a public event |
| `src/connector/omlx/live.rs` (new) | WebSocket exchange |
| `src/connector/omlx/mod.rs` | Model and version checks, dispatch, and a shared credential lookup |
| Claude, Codex, and Ollama connector tests | The new field where they build a `Turn` |

The receiver selects the live path, so no new `OperationKind` is needed. It can't go in `Request`, which is `Clone` and `PartialEq`.

## Exchange

1. **Before connecting.** `open` checks the credential, the catalog, and the version. The model must be `audio_stt`. The live route needs its own minimum version, 0.8.9, because earlier versions weren't checked. The existing major-version rule covers later releases.
2. **Start.** In the first `next()` call, connect to the profile's loopback address and send `start` with the model, key, and language. The server loads the model before it replies `ready`, so `no_progress` bounds the load instead of the 15-second `startup` limit. Send no audio before `ready`.
3. **Stream.** Send audio frames and read text deltas at the same time.
4. **Finish.** Send `stop`, read the remaining deltas, then require `transcript.done`. Its text must equal the joined deltas. After a valid `done`, drop the socket and end. Waiting for the close handshake could turn a completed result into a failure.

Rules for the socket:

- **Keep reading in every state.** The server pings every 20 seconds and closes the connection if a reply takes over 20 seconds. Read while waiting for `ready`, during silence, while a write is blocked, and after `stop`.
- **Survive a dropped `next()`.** Keep the outgoing frame until the socket is ready, pass it to `start_send`, then remember that a flush is due. Don't use `SinkExt::send` inside `next()`, because dropping it can lose the frame.
- **Flush each chunk.** The library otherwise buffers 128 KiB, about 4 seconds of audio.

Audio frames are little-endian whatever the host order. The encoded start message must fit `Limits::request_bytes`. Incoming message payloads, including pings and pongs, count toward `record_bytes` and `wire_bytes`. Heartbeats don't reset the progress deadline. Outgoing audio doesn't count against either byte budget, since an hour is about 115 MB. Trimming excess allocation before enqueueing keeps the 16 buffered chunks within 512 KB of sample storage.

## When text arrives

The server decides what counts as speech for Qwen3-ASR:

- It decodes after 0.7 seconds of quiet, or after 30 seconds of continuous sound.
- Quiet means below about -40 dBFS (RMS 0.01). Pauses are measured in received audio, not elapsed time.
- Less than 0.3 seconds of sound before a pause or `stop` is discarded.

| Situation | Effect |
|---|---|
| Low microphone gain | Speech is discarded, and the session can return `Completed` with missing or empty text |
| Steady background noise above the threshold | No pause is detected, so text arrives about every 25 to 30 seconds |
| A very short word on its own | It can be discarded |
| The application stops sending silence | The last phrase waits for more audio or `finish` |

alt-ai can't detect these cases. The user guide must tell applications to check their input level and to keep sending silence.

## Long sessions

- **Wall time.** The default is 5 minutes with a 30-minute ceiling. A profile can already raise the ceiling to 24 hours. The user guide must show a long-session profile, because the default would cut off the expected use.
- **Silence.** Each audio chunk written resets `no_progress` (90 seconds by default). If the application stops sending for longer, the operation ends.
- **Events.** Sent audio must not publish `Event::Progress`. Those events would stop text from merging, and an unread stream would close with `EventOverflow` after about 64 phrases. Unread text alone can still overflow at `event_bytes`, 256 KiB by default. The final result is unaffected.
- **After `finish`.** The server decodes all remaining audio before it replies. Only `no_progress` and the remaining wall time apply, and passing either loses the last text. The long-session profile raises `no_progress`.
- **Falling behind.** The server's audio queue has no limit. If decoding is slower than speech, text arrives late and in batches. Model loads and other speech or embedding work share its decoding thread.
- **Known limit.** The server keeps accepting audio even if its decoder hangs. While audio is flowing, only the wall time catches that.
- **Admission.** A live session holds one of the profile's `active` slots (4 by default) and one of the 8 per endpoint until it ends.
- **Transcript size.** `transcript.done` repeats the whole text in one message, so `record_bytes` limits it to about 1 MiB by default.

## Outcomes

Before the connection starts:

| Condition | Status and diagnostic |
|---|---|
| Server not running | `Rejected`, `ConnectionFailed` |
| Missing credential | `Rejected`, `CredentialUnavailable` |
| Rejected key | `Rejected`, `AuthenticationFailed` |
| Model missing or not `audio_stt` | `Rejected`, `ModelUnavailable` |
| Server older than 0.8.9 | `Rejected`, `ToolUnavailable` |
| Checks exceed `startup` | `Rejected`, `StartupDeadline` |
| Cancelled, or input dropped | `Cancelled` |

After it starts:

| Condition | Status and diagnostic |
|---|---|
| `transcript.done` after `finish` | `Completed` |
| Server stopped after the checks | `Uncertain`, `ConnectionFailed` |
| WebSocket upgrade refused with an HTTP status | `Rejected` for 4xx, otherwise `Failed`, with `HttpStatus` |
| `error` before `ready`, such as a busy model or failed load | `Rejected`, `ProviderReplyError` |
| `error` after `ready` | `Failed`, `ProviderReplyError` |
| Connection lost, or closed without `done` | `Uncertain`, `TransportFailed` |
| Unexpected or malformed message | `Uncertain`, `InvalidTerminal` |
| Cancelled, or input dropped | `Uncertain`, no diagnostic |

The server describes its errors only in free text, which can include internal details. Don't match on it or log it. The reply names no model, so `Outcome::effective_model` stays empty.

oMLX runs one live session per loaded model. After a cancel or disconnect, it frees the model only when the current load or decode finishes. Until then a new session fails as busy, so applications should wait briefly and retry a limited number of times.

## Readiness

`Client::check` and `Client::capabilities` describe chat, and they keep reporting a speech model as unavailable. `transcribe_live` does its own checks. Changing the reports would make a speech model look usable for chat.

## Dependencies

| Crate | Use |
|---|---|
| `tokio-tungstenite` 0.30 | WebSocket client. MIT. Default features off, `handshake` on, so no TLS. |
| `futures-util` 0.3 | `Sink` and `Stream` support for the socket. Already in the lockfile. |
| `tokio` | Adds the `net` feature, previously enabled only for tests. |
| `log` 0.4 | Test-only. Captures the WebSocket library's records. |

Connect a `TcpStream` directly and pass it to `client_async_with_config`. That keeps the no-proxy, no-redirect behavior of the HTTP client. Recheck licenses in the lockfile diff.

## Privacy

This route takes the API key inside the `start` message instead of a header. `tungstenite` logs every frame it sends or receives at trace level through the `log` crate, including the content.

- **API key.** Don't send `start` through the library's message API. Build a masked text `Frame`, encode it with `Frame::format`, which doesn't log, and write the bytes to the stream from `get_mut()`. Do this right after the handshake, before any other write. The exchange owns the future that connects and writes, so a dropped `next()` can't truncate the frame.
- **Audio and transcript.** The library's trace records still contain them. alt-ai can't turn that off without changing the whole application's logging. The user guide must tell applications to keep the `tungstenite` log target at `info` or higher.
- **alt-ai itself.** Its records, errors, and `Debug` output for `AudioInput` and the options contain no audio, transcript, or key.
