# P2-M2 — Model selection and request rules

Status: Done

Let an application choose a model per request or session and apply the same qualification rules from preparation through dispatch. [Architecture plan](milestone-02-model-selection-architecture.md). [P2-M3](milestone-03-backend-capabilities-overview.md) adds inspection.

## Goal

A user selects a listed model and attaches a PNG. The request runs when that model is qualified, whatever the profile default is. Otherwise it is rejected before any user content is sent, with an error that names what is missing.

## Prerequisites

[P2-M1](milestone-01-model-discovery-overview.md#completion-checklist) is done. Preserve the [`1.3.0` contract](milestone-01-model-discovery-architecture.md#public-contract) as the migration baseline.

Qualifications apply to exact provider versions. The reference host had these versions during planning on 2026-12-12. The [pinned copies](../../../phase-1/milestone-09-gu-parity-cutover-overview.md) for GU live in `~/.local/opt/alt-ai/`, outside `PATH`.

| Provider | Installed | Effect on this milestone |
|---|---|---|
| Codex | `0.172.0` | Matches the optional-capability rows. |
| Claude Code | `2.1.346` on `PATH`, `2.1.334` pinned | The [schema row](../../../../src/connector/claude/mod.rs) requires `2.1.334`. Schema stays withheld on newer versions until requalified. A tools-off prompt containing `@` also requires exactly `2.1.334` and otherwise fails with `ToolUnavailable`. Use the pinned binary for both regressions. |
| Qwen Code | `0.29.4` on `PATH`, `0.28.4-alt-ai-literal.1` pinned | Use the pinned [literal build](../../../phase-1/evidence/qwen-code.md#literal-input-build) for headless. ACP text was last qualified on stock `0.28.4`. P2-M1 listing and text passed on `0.29.4` with a disposable `openai-responses` configuration for local Ollama. Use the same setup for the ACP reload experiment. |
| Ollama | `0.40.3` | The reference endpoint on port 8186 answered a version request. |

These are version observations, not qualification results. Recheck them before each live run. P2-M2 and P2-M3 share one [inference budget](milestone-04-capability-experiments-overview.md#inference-budget).

## Owner decisions

Recorded 2026-12-12 in the [changelog](changelog.md). Breaking changes are allowed.

- **Model selection:** Move the override from each `ProviderOptions` variant to `Request::model`.
- **Generation settings:** Give each provider variant a typed settings struct.
- **Codex effort:** Make `ReasoningEffort` non-exhaustive. Show unfamiliar levels for display only and keep the four selectable levels.
- **Sessions:** Add `SessionOptions::model` and keep `persistent`. Pin the model through resume, compaction and clear.
- **Ollama warm-up:** Keep it as a provider option.
- **Claude tool settings:** Keep the two booleans.
- **Codex PNG layouts:** Keep accepting every layout that works today. Document which ones were tested.
- **Release:** None yet. This milestone does not change the package version, tag or publish.

## Scope and sequence

Each change includes its tests and affected documentation.

1. **Selected-model evidence.** Bind evidence to the resolved model with the [shared fix](milestone-02-model-selection-architecture.md#1-select-a-model-once). This stops rejecting qualified overrides and needs no public API change, so it can land on its own.
2. **Public types.** Add `Request::model`, `SessionOptions::model` and the [settings structs](milestone-02-model-selection-architecture.md#settings-structs). Update callers, tests and the migration guide together.
3. **Request matching.** Derive the ordered request shape and share one matcher across preparation, admission and dispatch.

**Outside P2-M2** are capability reports, the consumer example, live experiments, new effort levels and a release. Preserve [existing product decisions](../../../product-scope.md#decided--ask-before-changing).

## Switch dispositions

The [backend comparison](../../../research/backend-capabilities.md#switches-and-arguments-worth-revisiting) proposed changes to generation controls and launch flags.

| Route | Disposition |
|---|---|
| Codex | Display unselectable effort names. Keep the four selectable efforts, restricted turn catalog, and launch flags. Reported modalities belong to capability inspection. |
| Claude Code | Keep typed optional effort, the schema argument, operation-specific framing, both policy booleans, and fixed isolation flags. Additional image framing remains unqualified. |
| Qwen ACP | Pass bare model IDs unchanged using one option value. Keep ACP policy and recording flags. Provider-qualified IDs, image declarations, image blocks, and vision fallback remain deferred. |
| Qwen headless | Keep the literal build check and fixed zero tool cap, four session turns and 540-second provider cap. The runtime applies the operation deadline. Provider cap negotiation and schema retry experiments remain out of scope. |
| Ollama chat | Keep streaming and typed optional thinking and prediction limits. Check model details for optional image qualification. Additional model metadata, model-specific thinking levels, temperature, and schema qualification remain deferred. |
| Ollama local-only | Keep non-streaming requests, signed residency, and an explicit warm-up option on `Client::run`. PNG and JPEG share base64 encoding. Local-only routing, digest, and terminal checks stay with the connector. |

## Completion checklist

- [x] Verify a session pin and its original default independently through clone resume and turn submission. [Session identity fixtures](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Recheck queued optional work before dispatch and reject expired evidence. [Runtime fixtures](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Accept qualified overrides under unqualified defaults and withhold the reverse for Codex PNG and schema, Claude schema, Qwen headless schema, and Ollama chat PNG. Share the profile admission budget. [Scripted and loopback cases](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Round-trip listed model IDs and typed efforts. Preserve omission and explicit false. Display unsupported Codex effort names. [Fixture inventory](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases) and [live tests](#opt-in-regressions)
- [x] Record each proposed switch and argument disposition. [Switch dispositions](#switch-dispositions)
- [x] Pass the shape and qualification cases, including Codex PNG layouts, fixed models, stale or conflicting observations, queued work and post-dispatch mismatch. [Acceptance cases and evidence](#verification-evidence)
- [x] Verify CLI arguments, stdin frames, HTTP bodies, byte limits, redaction and credential lookup counts. [Wire and diagnostic fixtures](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Verify retained Codex sessions through clone resume, compaction, clear and cancellation with a pinned model. [Opt-in regressions](#opt-in-regressions)
- [x] Run the pinned Claude schema and literal-mention checks and Qwen headless checks. Verify the normal build and link regression evidence. [Support matrix](../../../phase-1/evidence/README.md#optional-capability-evidence) and [verification evidence](#verification-evidence)
- [x] Compile model selection, session, GU schema and BU generation and warm-up examples. Update rustdoc, README, user and troubleshooting guides and architecture. [API migration](../../../user-guide.md#api-migration) and [Cargo gate](#cargo-gate)
- [x] Record turns against the shared inference budget. [Inference accounting](#inference-accounting)
- [x] Pass the standard Cargo gate and update phase status, changelog and index. [Cargo gate](#cargo-gate) and [phase plan](phase-2.md#milestones)

### Review follow-up

- [x] Withhold chat when Ollama image probes are incomplete, contradictory or change before dispatch. [Loopback tests](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Reject invalid profile model IDs before connector checks, listing, sessions and turns. [Runtime tests](../../../../src/runtime/tests.rs)
- [x] Retain observed model IDs on interrupted Codex, Claude and Qwen schema turns. Withhold structured results after a model change. [Scripted cases](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases)
- [x] Update the fixture inventory and [caller guidance](../../../troubleshooting-guide.md#readiness-and-configuration), then pass the [Cargo gate](#cargo-gate).

## Verification evidence

The scripted and loopback cases are indexed in the [offline fixture inventory](../../../phase-1/evidence/offline-fixtures.md#p2-m2-model-selection-cases). They cover model selection in both directions, request shape, admission and dispatch, wire and CLI arguments, and session identity. The normal library build excludes the injected Ollama test endpoint and the matcher fixture's combined qualification.

### Opt-in regressions

The runs used the P2-M2 working tree based on `012daf3b44e6be87269c1ddc5182bfb7f17e25bf` and a version check before each live suite. All prompts, images, and histories were synthetic. Codex and Claude used their existing logins. Qwen used disposable configuration and the same local Ollama instance as the native chat tests.

| Command | Profile and observed models | Result and cleanup |
|---|---|---|
| `cargo test --lib optional_live::codex_ -- --ignored --test-threads=1` | Codex `0.172.0`, restricted catalog, tools and filesystem off, `codex-optional-live` revision 1. Requested and observed `gpt-5.6-luna`. The retention fixture pins it under `unqualified-default` and grants persistence. | Both runs passed model list and selection, the `SYNTHETIC` schema fixture with and without streaming, red/blue PNGs, and two PNGs in order. The retained `AZURE-TULIP-28` fixture passed fresh-process resume, recall after compaction, clear, and terminal reconciliation on cancellation. Cleanup completed. Retained history follows provider policy. |
| `cargo test --test codex_live live_text_stream_and_cancel -- --ignored` | Codex `0.172.0`, `codex-live` revision 0, tools and filesystem off, requested and observed `gpt-5.6-luna`. | The production library passed one-shot and streamed text, low and extra-high effort, provider-confirmed cancellation, and a concurrently completed turn. |
| `cargo test --lib claude_schema_live -- --ignored`, `cargo test --lib claude_literal_mentions_live -- --ignored`, `cargo test --lib claude_text_live -- --ignored` | Pinned Claude `2.1.334`, tools and prompt commands off, `cli-fixture` revision 0. Requested and observed `claude-sonnet-4-6`. | The schema fixture returned the validated `orchid` object with low effort. The literal mention fixture returned `@fixture.txt` without the fixture contents. Ordinary text passed one-shot, streaming and provider-confirmed cancellation. All recorded process groups exited. The first ordinary-text check stopped before inference because its readiness assertion assumed all optional capabilities were unknown. The corrected fixture allows the pinned schema row. |
| `cargo test --lib qwen_headless_literal_schema_live -- --ignored` | Pinned Qwen `0.28.4-alt-ai-literal.1`, `cli-fixture` revision 0. Requested and observed `qwen3.6:35b-a3b` on local Ollama `0.40.3`. Literal mode, zero ordinary tool calls, and recording off. | The `user@example.com` text fixture returned the validated `orchid` schema object. All recorded process groups exited. |
| `cargo test --lib qwen_text_live -- --ignored --test-threads=1`, then `cargo test --lib qwen_text_live_cancellation -- --ignored` | Stock Qwen `0.29.4`, `cli-fixture` revision 0, ACP safe mode with default tool policy, client permission denials and recording off. Requested `qwen3.6:35b-a3b` and observed `qwen3.6:35b-a3b(openai-responses)` on local Ollama. Set `ALT_AI_QWEN_LOCAL_FIXTURE=1` for the disposable configuration. | One-shot and stream matched. The original counting prompt ended with `ToolDenied` and no visible text. A synthetic kite story started streaming and produced a provider-confirmed cancellation. All recorded process groups exited on the successful checks. |
| `cargo test --lib optional_live::ollama_images_live -- --ignored`, `cargo test --test ollama_live -- --ignored --test-threads=1` | Native chat on loopback Ollama `0.40.3` with no credential. `ollama-optional-live` revision 1 and `ollama-loopback-r1` revision 1. Requested and observed `qwen3.6:35b-a3b` on successful turns. A negative control requested a nonexistent model. | The baseline and override runs both matched the two PNG colors. The production library passed list and selection, one-shot and streaming text, omission and explicit-off thinking, prediction limits, missing-model rejection, and local cancellation while the other stream completed. Cancellation released the local exchange and the provider terminal remained unconfirmed. |

The review reran `cargo test --lib -- --ignored --test-threads=1 optional_live::ollama_images_live qwen_headless_literal_schema_live` with the same local profiles and versions. Both PNG colors and the Qwen schema result passed. The Qwen process groups exited. Hosted tests were not repeated during review.

The [qualified layouts](../../../phase-1/evidence/optional-capabilities.md#qualified-scope) for Codex PNG are text followed by one or two images. The scripted regression also preserves PNG, text, PNG order. The matcher keeps the Codex PNG row unconstrained by part order or count. PNG with schema still requires its own qualification.

### Inference accounting

| Provider | Turns sent | Shared P2-M2 and P2-M3 budget used |
|---|---:|---:|
| Codex | 29, including two optional-capability runs and five production-build text turns | 29 of 500 |
| Claude Code | 7, including the two schema and two literal-mention runs and three ordinary text turns | 7 of 500 |
| Qwen Code | 7 via local Ollama, including the first ACP cancellation attempt, its retry and the schema rerun | 0 hosted turns |
| Ollama native chat | 15 local requests, including a direct chat probe, cancellation, the nonexistent model control and two PNG reruns | Local inference has no cap |

### Cargo gate

`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` passed. The standard suite passed 220 offline tests. The 30 opt-in tests were excluded from that count. `cargo build` passed, and `rustdoc --test` compiled all eight Rust examples in the [user guide](../../../user-guide.md), including the four migration workflows.
