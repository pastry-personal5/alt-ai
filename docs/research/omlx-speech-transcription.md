# oMLX speech transcription

Status: Active

alt-ai 6.2.0 has no speech transcription API. The oMLX server already offers one, including streamed text, and its text fits the existing `Operation` and `Event::Text` contract. This snapshot is dated 2026-12-26 and comes from reading the installed oMLX 0.8.9 source. No live transcription was run.

## What oMLX 0.8.9 offers

| Route | Audio in | Text out |
|---|---|---|
| `POST /v1/audio/transcriptions` | Complete file, multipart | One JSON reply |
| Same route with `stream=true` | Complete file, multipart | SSE text deltas |
| `WS /v1/audio/transcriptions/realtime` | Live 16 kHz mono PCM16 frames | JSON text deltas |

Source: `omlx/api/audio_routes.py` and `omlx/engine/stt.py` in the app bundle.

### Request fields

| Field | Behavior |
|---|---|
| `file`, `model` | Required. The filename extension helps select the decoder. |
| `language`, `prompt` | Optional. `prompt` biases vocabulary. Models without that hook ignore it. |
| `max_tokens` | Optional oMLX extension, above 0. |
| `word_timestamps` | JSON reply only. Dropped when streaming. |
| `response_format` | Only `diarized_json` has an effect, and it rejects streaming. |
| `temperature` | Accepted and ignored. |

The upload limit defaults to 100 MB and is configurable on the server. WAV, MP3, and FLAC decode in the server. M4A, AAC, Ogg, Opus, and WebM need `ffmpeg` on the server's `PATH`.

## File streaming

The stream has two event types and no `[DONE]` marker:

```text
data: {"type": "transcript.text.delta", "delta": "Hello"}
data: {"type": "transcript.text.done", "text": "Hello world", "usage": {...}}
```

`usage` is present only when the model reports tokens. How incremental the text is depends on the model:

| Model | Delta size |
|---|---|
| Qwen3-ASR | Per token |
| Whisper | Per segment of up to 30 seconds. A shorter clip arrives as one delta. |
| Models with a native `stream` option | Set by the model |
| Other models | The full text in one delta |

Behavior the connector must handle:

- **Late headers.** The server waits for the first event before it sends headers. Model load and the first decode therefore count against `Limits::no_progress` (90 seconds by default). A model that sends one delta stays silent for the whole decode.
- **Mid-stream failure.** After the first event, an error ends the stream without an error event. A stream without `transcript.text.done` must fail as `InvalidTerminal` or `TransportFailed`.
- **Hidden truncation.** No finish reason is sent, so alt-ai can't report `Incomplete` when a model reaches its token limit.
- **No model attribution.** The reply names no model. Leave `Outcome::effective_model` empty.
- **Cancellation.** Closing the connection stops the stream between decode steps. A Whisper segment already decoding still finishes on the server.
- **Silence.** Audio without speech can produce only a `done` event with empty text.

## Live microphone streaming

The WebSocket route is a separate protocol. The client sends a `start` message with the model and API key, waits for `ready`, sends PCM frames, then sends `stop`. The server returns `transcript.delta` messages and a final `transcript.done`.

When text arrives depends on the model:

| Model | Live text |
|---|---|
| Qwen3-ASR and other models without a streaming decoder | After about 0.7 seconds of quiet, or after 30 seconds of speech without a pause |
| Whisper | About every second, after the first two seconds |
| Voxtral Realtime | As the model decodes |

It needs three things alt-ai lacks: a WebSocket dependency, a public way to push audio into a running operation, and backpressure rules. The server also allows one realtime session per loaded model. OpenAPI does not list the route.

## Gaps in alt-ai

| Area | Current state |
|---|---|
| Request type | `Part` holds text or an image. It is not `#[non_exhaustive]`, so an audio variant is a breaking change. |
| Model catalog | `parse_catalog` in `src/connector/omlx/mod.rs` drops `audio_stt` models, so they fail as `ModelUnavailable`. |
| HTTP body | reqwest's `multipart` feature is off. |
| Stream parser | `Chat` in `src/connector/omlx/stream.rs` accepts only chat frames. Its SSE line handling is reusable. |
| Request size | `Limits::request_bytes` defaults to 4 MiB, about 131 seconds of 16 kHz mono PCM16. Callers can raise it. |

## Outcome

On 2026-12-26 the project owner chose live microphone transcription first, in [P6-M3](../phase-6/milestone-03-omlx-live-transcription-overview.md). File transcription follows in [P6-M4](../phase-6/phase-6.md#p6-m4-omlx-file-transcription).

## Not verified

- Live behavior, latency, and accuracy. No transcription was run.
- Which models outside Whisper and Qwen3-ASR stream natively from a file.

On 2026-12-26 the reference server's catalog listed `Qwen3-ASR-1.7B-bf16`, `Qwen3-ASR-1.7B-8bit`, and `whisper-large-v3-turbo-asr-fp16` as `audio_stt`.
