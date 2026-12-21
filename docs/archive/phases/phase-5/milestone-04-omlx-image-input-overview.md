# P5-M4 — oMLX image input

Status: Done

Let the oMLX connector send still images through the public client. Admit PNG, JPEG, WebP, and AV1 HEIF only on the qualified server version and model, using the request layout from the P5-M2 probe.

## Scope

- **Qualification.** The project owner chose to admit images when the serving version is `0.8.5`, the selected model ID is `Qwen4-35B-A3B-oQ6e-mtp`, and the catalog reports `vlm` for it. The catalog still has no backing checkpoint identity, so the model ID and version pin the scope, as for local Ollama. [P5-M2 image probe](../../milestone-02-omlx-connector-overview.md#image-probe-results)
- **Formats.** `image/png`, `image/jpeg`, `image/webp`, and `image/heif` with an `avif` major brand and `mif1` compatibility. Each must pass its container check. HEVC HEIC stays rejected.
- **Layout.** One one-shot user message with one text part followed by one image part, sent as an inline data URL in a Chat Completions content array. Other layouts stay unqualified.
- **Out of scope.** Other oMLX versions or models, `image/avif` labels, multiple images, sessions, and a release.

## Completion checklist

- [x] Add `Part::heif` and a HEIF container check limited to the AVIF brand with `mif1` compatibility and an AV1 primary item. Verify that HEVC, truncated, and mislabeled containers are rejected. [Media checks](../../../../src/media.rs)
- [x] Admit oMLX image requests only with qualified evidence. Verify rejection for another version, model, or catalog type and for an unqualified layout. [oMLX fixtures](../../../../src/connector/omlx/tests.rs)
- [x] Encode the qualified layout as a content array with a base64 data URL, and keep text-only messages as strings. Verify the wire body and the request size limit in loopback fixtures.
- [x] Send each admitted format through the public client to the reference server. PNG, JPEG, and HEIF were recognized in both scenes, and each WebP variant in one scene. Confirm that a text-only control replies `unavailable`. [Live test](../../../../tests/omlx_live.rs)
- [x] Update the user guide, README, support matrix, fixture inventory, P5-M1 findings, Phase 5 plan, changelog, and docs index.
- [x] Pass the [standard Cargo gate](../../../contribution-guide.md#required-validation). Formatting, Clippy, and rustdoc passed, and the default suite passed 259 tests (256 library, 3 `private_draft`) with 42 live tests ignored. The opt-in oMLX image test passed separately. [Reference evidence](../../../phase-1/evidence/README.md#omlx-reference-verification)
