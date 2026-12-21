# P5-M1 — HEIF image input

Status: Done

Test whether the backend accepts HEIF and HEIC file bytes natively, then qualify any resulting public API path. Verify the existing JPEG route and record unsupported combinations by connector and format. [Architecture](milestone-01-heif-image-input-architecture.md) · [Format findings](phases/phase-5/milestone-01-heif-image-input-findings.md)

## Current support

- Local Ollama accepts one trailing JPEG on both qualified model digests, and one PNG or simple opaque WebP still on the installed digest. [User guide](../user-guide.md#local-ollama-warm-up-and-image-input) · [Public live evidence](phases/phase-5/milestone-01-heif-image-input-findings.md#public-local-ollama-image-input)
- HEIF and HEIC inputs are rejected before dispatch. [Request validation](../../src/runtime/request.rs)

## Scope

- The first test round covered one-shot, non-streaming text output on the existing local Ollama JPEG profile. The second covered direct probes on Codex, Claude Code, and Qwen Code. Both rounds tested the source formats through the backend or CLI protocol before any change to runtime admission.
- Scope any qualified delivery to caller-owned bytes for a single primary still image. Define coverage by input MIME type, container brand, and primary-image codec. Use a verified HEIC fixture and a separate verified HEIF fixture. Record which variants each fixture covers.
- Preserve existing JPEG input and regression-test PNG if runtime behavior changes. Image conversion inside alt-ai, additional JPEG profiles, new Claude Code and Qwen Code image transports, file-path handling, image sequences, and auxiliary images as separate inputs are outside implementation scope.
- Record each unsupported, unverified, or deferred format and profile in the [format findings](phases/phase-5/milestone-01-heif-image-input-findings.md), including any caller-side workaround. An unsupported format can be the outcome of qualification. The [Phase 5 exit criteria](phases/phase-5/phase-5.md#exit-criteria) govern closure.

## Owner review gate

The owner approved local-only Ollama PNG and WebP after the probe rounds and directed milestone closure on 2026-12-17. [Phase 5 exit criteria](phases/phase-5/phase-5.md#exit-criteria)

## Second test round

Test native HEIF and HEIC delivery on Codex App Server, Claude Code print mode, and Qwen Code ACP with the configured local Ollama endpoint. Use synthetic inputs and a JPEG or PNG image recognition control on each route. Record the installed CLI, effective model, destination, format, and failure stage. If a route cannot deliver the control, explain what the result establishes and leave backend decoding unverified.

## Completion checklist

- [x] Record native probe results with passing JPEG controls and the planned disposition of each format and profile. [First-round results](phases/phase-5/milestone-01-heif-image-input-findings.md#local-ollama-first-round)
- [x] Verify the existing local Ollama JPEG route and record unsupported-format notes, including the failure stage and control result. [Public JPEG control and native failures](phases/phase-5/milestone-01-heif-image-input-findings.md#local-ollama-first-round)
- [x] Publish the first Ollama test report, link the limitations from the connector support matrix, and run the [standard Cargo gate](../contribution-guide.md#required-validation). Formatting and Clippy passed. The offline test suites passed 242 tests and skipped 37 opt-in tests.
- [x] Record the owner’s decision on the first round. [Phase 5 changelog](phases/phase-5/changelog.md)
- [x] Record the HEIF, HEIC, and control results on [Codex and Claude Code](phases/phase-5/milestone-01-heif-image-input-findings.md#codex-and-claude-code-second-round) and [Qwen Code ACP](phases/phase-5/milestone-01-heif-image-input-findings.md#qwen-code-acp-second-round).
- [x] Probe native lossy and lossless WebP on the same local Ollama build and record recognition outcomes against paired JPEG controls. [WebP results](phases/phase-5/milestone-01-heif-image-input-findings.md#local-ollama-webp-probe)
- [x] Test the remaining still format gaps on the existing probe routes. Use paired JPEG controls for local Ollama BMP and TIFF, and PNG controls for direct Codex, Claude Code, and Qwen Code ACP JPEG and WebP. [Additional format results](phases/phase-5/milestone-01-heif-image-input-findings.md#additional-still-format-probes)
- [x] Record the owner’s decision on the second-round results. [Phase 5 changelog](phases/phase-5/changelog.md)
- [x] Document the local-only PNG and WebP MIME types, request shape, codec limits, and digest scope. [Integration scope](#local-ollama-png-and-webp)
- [x] Verify inspection and admission against both qualified digests and cover framing, mislabeled files, unsupported formats, and the encoded request limit. [Offline evidence](../phase-1/evidence/offline-fixtures.md#local-ollama-images)
- [x] Verify PNG and both WebP variants through the public API with paired synthetic scenes, and rerun the existing JPEG live case and offline PNG regressions. [Public image tests](phases/phase-5/milestone-01-heif-image-input-findings.md#public-local-ollama-image-input)
- [x] Update the README, user guide, and connector support matrix. Formatting and Clippy passed. The offline suite passed 243 tests and skipped 38 opt-in tests. Both local Ollama image selectors passed separately.
- [x] Record the owner’s decision to close the milestone after the local-only PNG and WebP additions. [Phase 5 changelog](phases/phase-5/changelog.md#entries)

## Local Ollama PNG and WebP

Qualify one PNG or simple still WebP after one text part on the non-streaming local-only profile. Scope the new formats to Ollama 0.40.3 and the installed `ea74e05c…` model digest used in the probes. Keep the existing JPEG qualification on both digests. Submit original image bytes and verify the PNG and lossy and lossless WebP fixtures through the public API.
