# P6-M4 oMLX file transcription architecture

Status: Implemented

Use oMLX's multipart file route and read its server-sent events through the existing operation supervisor. The [overview](milestone-04-omlx-file-transcription-overview.md) defines qualification and the approved decisions.

## Public API

```rust,ignore
impl Client {
    pub async fn transcribe_file(
        &self,
        profile: Profile,
        wav: Vec<u8>,
        options: FileTranscriptionOptions,
    ) -> Result<Operation, Error>;
}
```

Make `FileTranscriptionOptions` defaultable and non-exhaustive, with optional `model` and `language` and a `RequestLimits` field. An omitted model selects the profile default. An omitted language lets the server detect it. Reuse the live language syntax if the file probe confirms compatibility. Keep `Request` and `Part` unchanged.

The caller supplies a complete WAV in memory. Check the byte budget before scanning the file. Before admission, require a RIFF header with the WAVE identifier, a declared RIFF size matching the supplied bytes, a `fmt ` chunk with at least 16 payload bytes, and a `data` chunk. Walk all chunks using checked arithmetic, allowing unknown chunks and accounting for the padding byte after odd-length payloads. Reject truncated headers, payloads, or padding with `Error::InvalidRequest`. The server handles codec support and audio decoding. Document the parameter checks proved by the fixtures and probe. Use a fixed multipart filename such as `audio.wav` and media type `audio/wav`.

## Admission and upload

Represent live and file transcription as distinct internal audio inputs on `Turn`. Allow an empty message list for those inputs and compaction. File requests use ordinary one-shot admission, including `queue_wait`. Microphone input keeps immediate admission. Convert the validated vector to `Box<[u8]>` before enqueueing to discard spare capacity. Each queued upload then retains at most `Limits::request_bytes` of audio storage, and `Limits::queued` bounds the number of waiting uploads. Reuse the existing bytes for the HTTP request body where possible.

Before opening the exchange, resolve the credential and check the same catalog type (`audio_stt`) used by live transcription. Qualify the file route against its own version floor, set from the live evidence. The initial reference is oMLX 0.8.9. Keep speech models out of chat readiness and chat model lists.

Build one multipart `POST /v1/audio/transcriptions` with `file`, `model`, `stream=true`, and `language` when supplied. Reuse the oMLX client's loopback, proxy, redirect, retry, and sensitive-header rules. Check the encoded multipart body length, including metadata and framing, before dispatch. Reject a raw file over `request_bytes` at submission and an encoded body over that limit with `RequestLimit` before upload. Keep catalog and version checks within `startup` and their fixed control reply limit.

## Response and outcomes

Start the POST on the first exchange poll. Upload, model loading, and the wait for response headers are subject to the no-progress and wall deadlines. The [file-streaming findings](../research/omlx-speech-transcription.md#file-streaming) describe why headers can arrive late. Document that the upload completes before the response stream begins.

Require HTTP 200 and `text/event-stream`. Share bounded SSE framing with chat where practical and keep the two event decoders separate. Count response bytes, bound individual events as well as lines, and leave comments outside transcript events and progress reporting. Emit nonempty `transcript.text.delta` data as `Event::Text`. Parse optional usage using the fields verified by the probe. Keep `Outcome::effective_model` empty because the stream lacks model attribution.

Require exactly one valid `transcript.text.done` and a clean stream end before reporting `Completed`. Check deltas against the final text using the relationship established by the probe. Require concatenation to match final text, with an empty terminal allowed for silence. Treat a contradiction, duplicate terminal, or transcript event after the terminal as `InvalidTerminal`. The stream carries no finish reason, so document that a valid terminal confirms protocol completion and cannot prove that the model transcribed the entire recording.

| Condition | Outcome |
|---|---|
| Credential, catalog, or version check fails | `Rejected` with the existing oMLX diagnostic |
| Upload receives an HTTP error | Use the existing oMLX status mapping |
| Connection drops after dispatch | `Uncertain` with `ConnectionFailed` or `TransportFailed` |
| Clean end without a valid terminal | `Uncertain` with `InvalidTerminal` and any accepted text |
| Wire, record, result, or time budget expires | Use the existing supervisor diagnostic and keep any accepted text |
| Caller cancels | `Cancelled` before dispatch. After dispatch close the response or upload and use `Uncertain` when the server gives no conclusive terminal |

Keep event overflow independent of final text and status. Hold the request and I/O state in the exchange so cancellation and cleanup release body resources. Redact audio, transcript, bearer keys, and response error bodies from library traces and diagnostics. The server may continue a decode already underway after the connection closes.

## Execution sequence

The [verification record](milestone-04-omlx-file-transcription-overview.md#verification) covers the server probe, admission, exchange fixtures and reference run. Loopback tests deliberately stall the upload and response to check client deadlines independently of model speed.
