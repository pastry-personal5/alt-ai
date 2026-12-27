# Transcription context and vocabulary

Status: Active

Applications can supply expected names and domain terms to improve speech recognition. In alt-ai 6.4.0, neither transcription entry point exposes these hints. The reference oMLX 0.8.9 server already has a prompt path for file transcription, while its realtime transcription WebSocket needs a server change.

This snapshot informed [P6-M5 Transcription context](../phase-6/milestone-05-transcription-context-overview.md).

## What the current routes support

| Route | alt-ai 6.4.0 | oMLX 0.8.9 |
|---|---|---|
| Complete WAV with streamed text | `FileTranscriptionOptions` exposes model, language, and limits. The multipart body sends `file`, `model`, `stream=true`, and optional `language`. | `POST /v1/audio/transcriptions` accepts an optional multipart `prompt` with both JSON and SSE responses. |
| Live audio with streamed text | `LiveTranscriptionOptions` exposes model, language, and limits. The WebSocket `start` frame sends the model, optional key, and optional language. | `/v1/audio/transcriptions/realtime` reads the key, model, and language from `start` and creates the session with only `language`. Extra `prompt` or `keywords` fields have no effect. `ready` confirms session startup only. |

[Public options](../../src/live.rs#L10) · [File request encoder](../../src/connector/omlx/stream.rs#L68) · [Realtime start frame](../../src/connector/omlx/live.rs#L71) · [oMLX 0.8.9 routes](https://github.com/jundot/omlx/blob/v0.8.9/omlx/api/audio_routes.py)

The oMLX file route forwards `prompt` to the STT engine. The engine maps it to Qwen3-ASR's `system_prompt` or Whisper's `initial_prompt` based on the model's generation signature. The Qwen3-ASR file token stream forwards the mapped prompt into decoding. Whisper uses it as a short decoder prefix. Models without a recognized hook can return a successful transcription while ignoring the prompt. The reference model `Qwen3-ASR-1.7B-bf16` is the first candidate for qualification. [oMLX 0.8.9 STT engine](https://github.com/jundot/omlx/blob/v0.8.9/omlx/engine/stt.py) · [Upstream prompt support PR](https://github.com/jundot/omlx/pull/2082)

For live Qwen3-ASR, the server buffers speech and invokes the model on each segment. The existing model hook makes session-wide vocabulary feasible if oMLX reads `prompt` from `start` and passes it through the segmented backend on every decode, including the final flush on `stop`. Whisper's rolling decoder and the backend for models with native streaming each need separate qualification. The realtime factory currently selects these backends independently, so a change to the segmented backend covers only that path. [oMLX 0.8.9 STT engine](https://github.com/jundot/omlx/blob/v0.8.9/omlx/engine/stt.py) · [Live protocol and segmentation findings](omlx-speech-transcription.md#live-microphone-streaming)

OpenAI provides a comparison for API design. Its file transcription guide documents `prompt` and, for `gpt-transcribe`, a separate `keywords` list. Its Realtime API documents `prompt` and `keywords` under `session.audio.input.transcription` in `session.update` for `gpt-live-transcribe`. These fields belong to OpenAI's own protocol. [OpenAI file transcription](https://developers.openai.com/api/docs/guides/speech-to-text#add-transcription-context) · [OpenAI Realtime transcription](https://developers.openai.com/api/docs/guides/realtime-transcription)

## Proposed sequence

1. **File first.** Qualify an optional transcription prompt on `FileTranscriptionOptions`, forwarded as multipart `prompt`. Start with the reference oMLX build and Qwen3-ASR model. Check the selected model and server support when a caller supplies a prompt, and report unsupported use explicitly. Include the encoded prompt in the existing multipart request-size check and keep its text out of diagnostics. Calls without hints retain the current request shape.
2. **Realtime next.** Propose an upstream session-start prompt for the segmented Qwen3-ASR backend. Qualify the server version and model before alt-ai sends it, since 0.8.9 ignores unknown fields in `start`. A fixture should verify that session context reaches every segment and the stop flush and disappears when the session ends. A session-start value covers a match roster known in advance.
3. **Interim workflow.** An application that needs visible live text today can keep the provisional realtime transcript and run a prompted file pass over the recording via the direct oMLX endpoint. The second transcript becomes available after upload and decode. Splitting the recording into short WAVs incurs that cost per chunk and needs application handling for speech across chunk boundaries.

For a match, start with a one-line description and a short list of likely spellings, for example `Football commentary, Arsenal vs. Liverpool. Expected names: Bukayo Saka, Martin Ødegaard, Dominik Szoboszlai.` Keep the list specific to the fixture. These are recognition hints and can bias a model toward a listed name it did not hear.

## Local probe

On 2026-12-27, the installed oMLX 0.8.9 server ran `Qwen3-ASR-1.7B-bf16` with `stream=true`. Each comparison used identical synthesized WAV bytes and changed only the multipart `prompt`.

| Clip | No prompt | Match vocabulary prompt |
|---|---|---|
| Ødegaard passes to Szoboszlai | `Martin Odegaard` and `Dominic Zaba's layback` | `Martin Ødegaard` and `Dominik Szoboszlai`. A nearby phrase still differed from the script. |
| Bellingham finds Vinicius Junior | `Vinicius Jr.` | `Vinicius Junior` |
| Haaland battles Saliba | Expected sentence | Same transcript |
| Mbappe passes to Saka | `Cillian Mbappe` | Same transcript, including `Cillian Mbappe` despite the hint `Kylian Mbappe` |

An unrelated roster changed the first clip's misrecognition to `Dominic Zabasleba` and produced the baseline transcript on the Bellingham and Haaland clips. The results show that hints can affect spelling and recognition on this model. Accuracy on match commentary remains unmeasured.

## How to qualify recognition

- Feed identical audio to the same server and model with no prompt, a correct match roster, and a roster containing plausible distractors. Use real or authorized commentary for the accuracy check, and use synthetic speech for reproducible probes.
- Compare exact player and team spellings, entity insertions and substitutions, and overall word error rate. Include crowd noise, accents, silence, and clips with no listed names. P6-M4 already observed invented speech on silent uploads without a vocabulary prompt. [File transcription verification](../phase-6/milestone-04-omlx-file-transcription-overview.md#verification)
- For realtime, measure time from speech to the first visible text, accuracy across pause boundaries and the final flush, and isolation between sessions using different match rosters. For file uploads, record first text and completion times for the same inputs with and without a prompt.
