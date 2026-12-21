# Phase 5 — Image file input

Status: Done

Determine native HEIF and HEIC input support, verify the existing JPEG path, add a qualified local oMLX connector, and release `v5.0.0`, `v5.1.0`, `v5.1.1`, `v5.2.0`, `v5.3.0`, `v5.4.0`, and `v6.0.0`.

## Exit criteria

- Record the native HEIF and HEIC probe outcomes and evidence for each evaluated profile. Any format admitted through the public request API has a documented live qualification.
- The existing qualified JPEG route still passes its regression checks. The support matrix identifies the verified scope of JPEG, HEIF, and HEIC and links the [notes on unsupported formats](milestone-01-heif-image-input-findings.md).
- The oMLX connector has live evidence for authenticated model discovery and text generation on the reference system at port 8196, with both final-result and provisional-event consumption verified. The support matrix links the disposition of each oMLX image candidate and the serving version and model scope for any format admitted.
- The project owner explicitly approves closing Phase 5 after reviewing the milestone evidence. Record that decision in the [Phase 5 changelog](changelog.md) before marking the phase `Done` in this plan or the [roadmap](../../../roadmap.md).

## Closure record

All 16 milestones are done, including the [relaxed one-shot qualification milestone](milestone-16-relaxed-one-shot-overview.md) merged alongside the phase closure. The [image format findings](milestone-01-heif-image-input-findings.md) record native probe outcomes and JPEG regression checks. The [connector support matrix](../../../phase-1/evidence/README.md) records qualified image formats and authenticated oMLX discovery, final results, and provisional streaming. The [v6.0.0 verification record](milestone-15-v6-release-overview.md#verification-record) records the final release checks. The project owner approved closure on 2026-12-21. [Decision](changelog.md#entries)

## Milestones

### P5-M1 — HEIF image input

Status: Done

Test native HEIF and HEIC image input, verify JPEG compatibility, and record format limitations. [Overview](../../milestone-01-heif-image-input-overview.md) · [Architecture](../../milestone-01-heif-image-input-architecture.md) · [Findings](milestone-01-heif-image-input-findings.md)

### P5-M2 — oMLX connector

Status: Done

Add a local oMLX connector with model discovery and text generation. Use port 8196 by default and record which image inputs qualify. [Overview](../../milestone-02-omlx-connector-overview.md) · [Architecture](../../milestone-02-omlx-connector-architecture.md) · [Implementation review](../../milestone-02-omlx-connector-overview.md#implementation-review-follow-up)

#### Connector names documentation follow-up

- [x] Verify all six production `ConnectorId` values and seven `ConnectorConfig` mappings against the Rust definitions. [Connector names](../../../connector-names.md)
- [x] Verify the documentation index entry and reference links.
- [x] Pass the standard Cargo gate. Formatting and Clippy passed, and all 255 default tests passed with loopback access.

### P5-M3 — v5.0.0 release

Status: Done

Qualify and publish the Phase 4 and Phase 5 work as `v5.0.0`. [Overview](milestone-03-v5-release-overview.md) · [Architecture](milestone-03-v5-release-architecture.md)

### P5-M4 — oMLX image input

Status: Done

Send PNG, JPEG, WebP, and AV1 HEIF images to the qualified oMLX model through the public client. [Overview](milestone-04-omlx-image-input-overview.md)

### P5-M5 — v5.1.0 release

Status: Done

Publish the oMLX image input as `v5.1.0`, a GitHub release with a verified Cargo archive. [Overview](milestone-05-v5-1-release-overview.md)

### P5-M6 — v5.1.1 release

Status: Done

Publish the dependency update as `v5.1.1`, a GitHub release with a verified Cargo archive. [Overview](milestone-06-v5-1-1-release-overview.md)

### P5-M7 — Connector requalification

Status: Done

Requalify the installed Claude Code, Qwen Code, and Codex builds, and accept later builds within the qualified major version. [Overview](milestone-07-connector-requalification-overview.md)

### P5-M8 — v5.2.0 release

Status: Done

Publish the connector requalification as `v5.2.0`, a GitHub release with a verified Cargo archive. [Overview](milestone-08-v5-2-release-overview.md)

### P5-M9 — Ollama PNG on the earlier Qwen digest

Status: Done

Qualify PNG on the local Ollama profile for the `0ce5ff81…` digest served on port 8186. [Overview](milestone-09-ollama-png-digest-overview.md)

### P5-M10 — WebP input across backends

Status: Done

Record WebP input support on every backend and admit still WebP where the public client can deliver it. [Overview](milestone-10-webp-input-overview.md)

### P5-M11 — v5.3.0 release

Status: Done

Publish the P5-M10 WebP input as `v5.3.0`, a GitHub release with a verified Cargo archive. [Overview](milestone-11-v5-3-release-overview.md)

### P5-M12 — Structured output across connectors

Status: Done

Record JSON Schema output support on every connector and admit it on oMLX. [Overview](milestone-12-structured-output-overview.md)

### P5-M13 — v5.4.0 release

Status: Done

Publish the P5-M12 structured output and version rule as `v5.4.0`, a GitHub release with a verified Cargo archive. [Overview](milestone-13-v5-4-release-overview.md)

### P5-M14 — oMLX thinking opt-in

Status: Done

Keep Qwen4 thinking off by default and let callers enable it per request. [Overview](milestone-14-omlx-thinking-overview.md) · [Architecture](milestone-14-omlx-thinking-architecture.md)

### P5-M15 — v6.0.0 release

Status: Done

Publish opt-in oMLX thinking as a GitHub release with a verified Cargo archive. [Overview](milestone-15-v6-release-overview.md)

### P5-M16 — Relaxed one-shot qualification

Status: Done

Offer an opt-in policy for one-shot requests with missing model-specific qualification. [Overview](milestone-16-relaxed-one-shot-overview.md)
