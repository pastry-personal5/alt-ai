# P2-M2 — Backend capabilities and request options

Status: Planned

Let an application choose a model and a permission profile, explain which requests can run and enforce the same rules at submission. The [architecture plan](milestone-02-backend-capabilities-architecture.md) defines the proposed interfaces and connector checks. [P2-M3](milestone-03-capability-experiments-overview.md) runs the live experiments.

## Goal

An application should be able to answer three questions before sending user content.

- **Can this request run?** A user selects a model and attaches a PNG. Check image input, schema output and their combination independently without uploading the image or changing the profile default.
- **What can the backend access?** A user checks a fact in a private draft. Keep the public lookup separate from the private comparison. The app chooses the data, destination and edit target. A document or model reply cannot authorize a new action.
- **What survives a follow-up?** Show who stores history and what happens if the provider process exits.

## Prerequisites and decisions

[P2-M1](milestone-01-model-discovery-overview.md#completion-checklist) is done. Preserve the [`1.3.0` contract](milestone-01-model-discovery-architecture.md#public-contract) as the migration baseline.

Qualifications apply to exact provider versions. The reference host had these versions on 2026-12-12. The [pinned copies](../phase-1/milestone-09-gu-parity-cutover-overview.md) for GU live in `~/.local/opt/alt-ai/`, outside `PATH`.

| Provider | Installed | Effect on this milestone |
|---|---|---|
| Codex | `0.172.0` | Matches the optional-capability rows. |
| Claude Code | `2.1.346` on `PATH`, `2.1.334` pinned | The [schema row](../../src/connector/claude/mod.rs) requires `2.1.334`. Use the pinned binary for schema regressions. Schema stays withheld on newer versions until requalified. |
| Qwen Code | `0.29.4` on `PATH`, `0.28.4-alt-ai-literal.1` pinned | Use the pinned [literal build](../phase-1/evidence/qwen-code.md#literal-input-build) for headless. ACP text was last qualified on stock `0.28.4`. P2-M1 listing and text passed on `0.29.4` with a disposable `openai-responses` configuration for local Ollama. Use the same setup for the ACP reload experiment. |
| Ollama | `0.40.3` | The reference endpoint on port 8186 answered a version request. |

These are version observations, not qualification results. Recheck them before each live run. Stay within the [inference budget](milestone-03-capability-experiments-overview.md#inference-budget).

The [owner allowed breaking changes](changelog.md) and decided these points on 2026-12-12:

- **Model selection:** Move the override from each `ProviderOptions` variant to `Request::model`.
- **Session model:** Let the caller pick a model when creating a session, then pin it through resume, compaction and clear.
- **Codex PNG layouts:** Keep accepting every layout that works today. Document which ones were tested.

**No release yet.** The owner deferred the release on 2026-12-12. This milestone does not change the package version, tag or publish.

The choices below remain proposals except where decided above. Record the decisions and migration impact in the changelog before changing the affected public types.

| Choice | Proposed direction | Compatibility check |
|---|---|---|
| Generation settings | Keep them typed and provider-specific. | Listed IDs and typed efforts round-trip. Preserve omitted values and explicit off. |
| Policy and capability reports | Describe the configured profile locally, then inspect a selected model on demand. Keep default readiness and listing available. | Existing text callers need no discovery or policy query. |
| Session options | Choose how `SessionOptions` carries the model and whether `persistent` becomes a lifetime choice. Keep provider retention explicitly authorized by both profile and caller. | Resume through client clones, preserve the model on clear and reject scope changes. |

## Scope and sequence

Build the shared contract using the [six profiles](../research/backend-capabilities.md#what-applications-can-use-today) and [existing qualifications](../phase-1/evidence/README.md#optional-capability-evidence). Each change includes its tests and affected documentation.

1. **Selection and request rules.** First bind evidence to the resolved model on every connector. This fixes rejected overrides without a public API change and needs none of the open choices. Then derive the ordered request shape and share matching across preparation, admission and dispatch. Add regression cases for the default and override in both directions.
2. **Inspection and application controls.** Expose the same rules without user content. Separate local settings from provider observations, startup checks and outcomes. Cover profiles that cannot list models.
3. **Consumer example and migration.** Demonstrate the [permission controls](../research/application-permission-controls.md) and [prompt injection defenses](../research/prompt-injection-defenses.md) with a scripted consumer. Include the current [web search limits](../research/web-search-capabilities.md), schema requests and local-only generation.

**Outside P2-M2** are the [P2-M3 experiments](milestone-03-capability-experiments-overview.md), a release, a standalone app, new tool grants or search modes, interactive approvals, new sandboxes, arbitrary CLI flags, file or URL fetching, persistent uploads, automatic fallback, new connectors and downstream cutovers. Other image combinations, process-bound sessions, application restart recovery and automatic context management remain research options. Preserve [existing product decisions](../product-scope.md#decided--ask-before-changing).

## Completion checklist

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Distinguish scripted, loopback and live results and follow the [live-test guidance](../contribution-guide.md#live-tests).

### Contract and submission

- [ ] Link P2-M1 completion, public API decisions and the disposition of [switches and arguments](../research/backend-capabilities.md#switches-and-arguments-worth-revisiting).
- [ ] For all six profiles, show local settings without starting a provider or resolving credentials. Test bounded inspection separately, including unavailable listing, authentication failure, malformed or oversized replies, timeout, cancellation and cleanup.
- [ ] Compare inspection and submission under identical observations for the [acceptance cases](milestone-02-backend-capabilities-architecture.md#acceptance-cases). Verify qualified and unqualified overrides on every connector with optional evidence, existing Codex image layouts, sessions with a non-default model, fixed models, stale or conflicting evidence, queued work and post-dispatch mismatch.
- [ ] Capture CLI arguments, stdin frames and HTTP bodies at the [correct boundaries](milestone-02-backend-capabilities-architecture.md#3-share-the-decision-with-submission). Cover wrong-provider options, omitted defaults, explicit values, exact byte limits and one byte over. Check redaction and credential lookup counts.
- [ ] Demonstrate the [application policy cases](milestone-02-backend-capabilities-architecture.md#application-policy). Distinguish sandbox scope, delegated authority, permission to search, observed execution and source freshness.
- [ ] Run the [private draft example](milestone-02-backend-capabilities-architecture.md#private-draft-and-public-lookup) with two drafts and one public topic. Verify the permitted lookup, comparison and reviewed edit, plus the blocked disclosures and unauthorized actions.
- [ ] Report who stores history for all six profiles. Verify that existing Codex retained sessions follow the [session identity rules](milestone-02-backend-capabilities-architecture.md#4-keep-session-identity) through resume, compaction, clear and cancellation.

### Final checks

- [ ] Record the turns used per provider against the [inference budget](milestone-03-capability-experiments-overview.md#inference-budget).
- [ ] Link offline fixtures and scoped live results from the [support matrix](../phase-1/evidence/README.md). Recheck affected text, streaming, schema, image, session, cancellation and cleanup behavior. Run Claude schema and Qwen headless checks on their pinned builds. Verify test-only evidence is absent from normal builds.
- [ ] Compile a migrated consumer covering model listing and selection, GU schema requests and BU local-only generation and warm-up. Update rustdoc, README, user and troubleshooting guides, architecture and migration examples.
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and update phase status, changelog and index with evidence.
