# P2-M2 — Model selection and request rules

Status: Planned

Let an application choose a model per request or session and apply the same qualification rules from preparation through dispatch. [Architecture plan](milestone-02-model-selection-architecture.md). [P2-M3](milestone-03-backend-capabilities-overview.md) adds inspection.

## Goal

A user selects a listed model and attaches a PNG. The request runs when that model is qualified, whatever the profile default is. Otherwise it is rejected before any user content is sent, with an error that names what is missing.

## Prerequisites

[P2-M1](milestone-01-model-discovery-overview.md#completion-checklist) is done. Preserve the [`1.3.0` contract](milestone-01-model-discovery-architecture.md#public-contract) as the migration baseline.

Qualifications apply to exact provider versions. The reference host had these versions on 2026-12-12. The [pinned copies](../phase-1/milestone-09-gu-parity-cutover-overview.md) for GU live in `~/.local/opt/alt-ai/`, outside `PATH`.

| Provider | Installed | Effect on this milestone |
|---|---|---|
| Codex | `0.172.0` | Matches the optional-capability rows. |
| Claude Code | `2.1.346` on `PATH`, `2.1.334` pinned | The [schema row](../../src/connector/claude/mod.rs) requires `2.1.334`. Schema stays withheld on newer versions until requalified. A tools-off prompt containing `@` also requires exactly `2.1.334` and otherwise fails with `ToolUnavailable`. Use the pinned binary for both regressions. |
| Qwen Code | `0.29.4` on `PATH`, `0.28.4-alt-ai-literal.1` pinned | Use the pinned [literal build](../phase-1/evidence/qwen-code.md#literal-input-build) for headless. ACP text was last qualified on stock `0.28.4`. P2-M1 listing and text passed on `0.29.4` with a disposable `openai-responses` configuration for local Ollama. Use the same setup for the ACP reload experiment. |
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

**Outside P2-M2** are capability reports, the consumer example, live experiments, new effort levels and a release. Preserve [existing product decisions](../product-scope.md#decided--ask-before-changing).

## Completion checklist

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Distinguish scripted, loopback and live results and follow the [live-test guidance](../contribution-guide.md#live-tests).

- [ ] Bind evidence to the selected model. With scripted peers, show a qualified override accepted under an unqualified default, and the reverse withheld with no turn, for Codex PNG and schema, Claude schema, Qwen headless schema and Ollama chat PNG. Show that the override shares the profile's admission budget.
- [ ] Every listed model and typed effort round-trips through `Request::model` and the settings structs. Omitted and explicit-off values are preserved, and unfamiliar Codex levels appear for display only.
- [ ] Record a disposition for each [switch and argument](../research/backend-capabilities.md#switches-and-arguments-worth-revisiting).
- [ ] Pass the [acceptance cases](milestone-02-model-selection-architecture.md#acceptance-cases), including existing Codex image layouts, fixed models, stale or conflicting evidence, queued work and post-dispatch mismatch.
- [ ] Capture CLI arguments, stdin frames and HTTP bodies at the [correct boundaries](milestone-02-model-selection-architecture.md#2-match-the-whole-request). Cover wrong-provider options, omitted defaults, explicit values, exact byte limits and one byte over. Check redaction and credential lookup counts.
- [ ] Verify that Codex retained sessions, including one with a non-default model, follow the [session identity rules](milestone-02-model-selection-architecture.md#3-keep-session-identity) through resume, compaction, clear and cancellation.
- [ ] Link offline fixtures and scoped live results from the [support matrix](../phase-1/evidence/README.md). Recheck affected text, streaming, schema, image, session, cancellation and cleanup behavior. Run Claude schema, Claude literal `@` and Qwen headless checks on their pinned builds. Verify test-only evidence is absent from normal builds.
- [ ] Compile migration examples for model selection, sessions, GU schema requests and BU local-only generation and warm-up. Update rustdoc, README, user and troubleshooting guides and architecture.
- [ ] Record the turns used per provider against the [inference budget](milestone-04-capability-experiments-overview.md#inference-budget).
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and update phase status, changelog and index with evidence.
