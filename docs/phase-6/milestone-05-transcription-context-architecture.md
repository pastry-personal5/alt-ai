# P6-M5 Transcription context architecture

Status: Active

Use the oMLX file route's multipart `prompt` field to pass recording-specific context and spelling hints. Realtime uses a different protocol and needs its own server qualification.

## File transcription

Add `FileTranscriptionOptions::prompt: Option<String>` to the existing non-exhaustive, defaultable options. A prompt holds plain UTF-8 text with context and expected spellings. `None` omits the multipart field. Reject whitespace-only prompts and WAV-plus-prompt sizes over the profile request budget before admission. After admission, retain the existing encoded multipart size check. Preserve the caller's prompt bytes and keep them out of option debug output and diagnostics.

Only `Qwen3-ASR-1.7B-bf16` is qualified for the prompted path, on the existing file route version floor of oMLX 0.8.9 and its same-major version policy. Check the resolved model ID and its `audio_stt` catalog type before uploading. An unqualified speech model with a prompt produces `Diagnostic::CapabilityUnverified`. Unprompted uploads keep the existing admission rules. The server maps `prompt` to the model's `system_prompt`, including during SSE token decoding. The hint can change how the model resolves an ambiguous name and does not guarantee its spelling.

Verify the exact multipart fields on a scripted peer, including Unicode and optional language. Reuse the request boundary fixture with a prompt and check oversize rejection before upload. Run an opt-in paired WAV comparison against the reference model and use the existing SSE outcome behavior for both requests.

## Realtime transcription

The proposed oMLX wire extension adds an optional UTF-8 `prompt` to the existing `start` object. The server validates it before `ready`, rejects a prompt when the selected decoder cannot apply it, and retains it only in the resulting session. For Qwen3-ASR, the segmented backend passes it as `system_prompt` into every decode, including the pending segment flushed by `stop`. New sessions can carry different rosters. The initial scope uses one fixed roster per session.

Once a server implementation is available, qualify its version, the reference model, handshake rejection, acoustic accuracy, final flush, and session isolation. Then add an optional prompt to `LiveTranscriptionOptions`, enforce the full encoded start-frame size, and sanitize diagnostics. oMLX 0.8.9 ignores unknown `start` keys and cannot qualify for realtime prompts. A successful `ready` on that server does not establish context support.
