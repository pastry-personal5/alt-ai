# P6-M5 Transcription context

Status: Active

Let applications provide match rosters and other vocabulary hints in oMLX file transcription. Design the corresponding realtime feature around a server version that applies the prompt throughout a session.

## Scope

- Expose an optional prompt for a complete WAV and qualify it on oMLX 0.8.9 with `Qwen3-ASR-1.7B-bf16`.
- Design realtime prompt support for the segmented Qwen3-ASR decoder. Its client implementation depends on oMLX adding a session-start prompt to the realtime route.
- Use the existing local oMLX endpoint and authentication. Read the [research and probe results](../research/transcription-context.md) for the compatibility and accuracy evidence.

## Completion checklist

- [x] Document the file API and realtime protocol design.
- [x] Verify that a caller's Unicode prompt reaches the file route verbatim, with omitted prompts absent from the request.
- [x] Verify that invalid or oversized prompts and unsupported model or version selections send no audio, and that the encoded request budget includes the prompt.
- [x] Verify prompted file transcription through the reference oMLX server and record the observed effect on name recognition.
- [x] Update affected user and connector documentation and pass the [standard Cargo gate](../contribution-guide.md#required-validation).
- [ ] Qualify a realtime server version that applies session-start context to every segment and the final flush, then expose it through `Client::transcribe_live`.

See the [architecture](milestone-05-transcription-context-architecture.md).

## File verification

On 2026-12-27, `reference_omlx_file_transcription_prompt` uploaded the same macOS-synthesized WAV twice through `Client::transcribe_file` with `language=en`, using oMLX 0.8.9 and `Qwen3-ASR-1.7B-bf16`. Both operations completed.

| Prompt | Final transcript |
|---|---|
| Omitted | Martin Odegaard sends the ball to Dominic Zaba's lay before Arsenal attack. |
| Football commentary with both player names | Martin Ødegaard sends the ball to Dominik Szoboszlai before Arsenal attack. |

The result establishes the file behavior on the reference model and one synthetic clip. The [loopback fixtures](../../src/connector/omlx/tests/live.rs) cover verbatim prompts, omission, admission, and byte limits. Formatting, the default Cargo test suite, Clippy across all targets with warnings denied, and `cargo doc --no-deps` passed.

## Realtime prerequisite

oMLX 0.8.9 accepts only model, authentication, and language settings for its realtime transcription startup. The server needs to apply vocabulary hints in its decoder before alt-ai can qualify the feature. The milestone stays active while this prerequisite is open. [Server route](https://github.com/jundot/omlx/blob/v0.8.9/omlx/api/audio_routes.py)

## v6.5.0 release

This release ships the file prompt. The realtime item above stays open.

- [x] Verify formatting, Clippy, offline tests and the packaged crate.
- [x] Verify the GitHub tag, release and downloadable crate against the release commit.

The [v6.5.0 release](https://github.com/pastry-personal5/alt-ai/releases/tag/v6.5.0) tag and packaged Git metadata match `db89d31cd493ccc0dfecceb15ac5d11aa0f07489`. Formatting, Clippy, 334 Rust tests and four script tests passed. Cargo verified 234 packaged files by compiling the crate. The local and downloaded archives share SHA-256 `c2618a73698dc193bf8cbb3308a0f09edfaabcd3e42a0d1cba31b52168d24c5f`.
