# P2-M3 — Capability inspection

Status: Done

Let an application see what a selected model and profile can do before it sends user content. [Architecture plan](milestone-03-backend-capabilities-architecture.md). [P2-M4](milestone-04-capability-experiments-overview.md) runs the live experiments.

## Goal

An application should be able to answer three questions before sending user content.

- **Can this request run?** A user selects a model and attaches a PNG. Check image input, schema output and their combination independently without uploading the image or changing the profile default.
- **What can the backend access?** A user checks a fact in a private draft. Keep the public lookup separate from the private comparison. The app chooses the data, destination and edit target. A document or model reply cannot authorize a new action.
- **What survives a follow-up?** Show who stores history and what happens if the provider process exits.

## Prerequisites

- [P2-M2](milestone-02-model-selection-overview.md#completion-checklist) is done. Inspection reuses its request shape and matcher.
- The [public contract](#decisions) is settled.
- Recheck the [installed and pinned provider versions](milestone-02-model-selection-overview.md#prerequisites) before each live run. Inspection sends no inference turns. Any live comparison with a submission counts against the [budget](milestone-04-capability-experiments-overview.md#inference-budget) shared with P2-M2, which has [already used part of it](milestone-02-model-selection-overview.md#inference-accounting).

## Decisions

The owner chose the full report on 2026-12-12. It covers request support, file, command and search access, the component enforcing each limit, and who stores history, for all six profiles. Keep default readiness and listing available, so existing text callers need no new query.

The owner accepted the [recommended names](milestone-03-backend-capabilities-architecture.md#public-contract) the same day.

1. `Profile::access` is a synchronous local description, so an app can show access before starting a provider.
2. `Client::capabilities` inspects one model and `CapabilityReport::support` answers for one request shape.
3. `Support` has `Baseline`, `Verified`, `Unsupported` and `Unknown`. `CapabilityStatus` and `CheckReport` are unchanged.

Field layout follows the architecture plan. Every new type is `#[non_exhaustive]`, so later additions do not break callers.

## Scope and sequence

Cover the [six profiles](../../../research/backend-capabilities.md#what-applications-can-use-today). Each change includes its tests and affected documentation.

1. **Local description.** Describe configured access and history without contacting a provider.
2. **Lookup rules.** Decide support from the [restrictions](milestone-03-backend-capabilities-architecture.md#restrictions-outside-the-evidence-rows), request validators and evidence rows. Test against scripted observations.
3. **Bounded inspection.** Observe the selected model on each connector and return the report. Cover profiles that cannot list models.
4. **Consumer example.** Demonstrate the [permission controls](../../../research/application-permission-controls.md) and [prompt injection defenses](../../../research/prompt-injection-defenses.md) with a scripted consumer. Include the current [web search limits](../../../research/web-search-capabilities.md).

**Outside P2-M3** are the [P2-M4 experiments](milestone-04-capability-experiments-overview.md), a release, a standalone app, new tool grants or search modes, interactive approvals, new sandboxes, arbitrary CLI flags, file or URL fetching, persistent uploads, automatic fallback, new connectors and downstream cutovers. Other image combinations, process-bound sessions, application restart recovery and automatic context management remain research options. Preserve [existing product decisions](../../../product-scope.md#decided--ask-before-changing).

## Completion checklist

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Distinguish scripted, loopback and live results and follow the [live-test guidance](../../../contribution-guide.md#live-tests).

- [x] Record the owner's choice of public names and layout in the [changelog](changelog.md) and remove the item from "Undecided" in [AGENTS.md](../../../../AGENTS.md). [Changelog](changelog.md#entries)
- [x] For all six profiles, show local access and [history](milestone-03-backend-capabilities-architecture.md#describe-history) without starting a provider or resolving credentials. [Local access cases](../../../phase-1/evidence/offline-fixtures.md#p2-m3-capability-inspection-cases)
- [x] Test bounded inspection on all six profiles, including unavailable listing, authentication failure, malformed or oversized replies, timeout, cancellation and cleanup. [Scripted and loopback cases](../../../phase-1/evidence/offline-fixtures.md#p2-m3-capability-inspection-cases) and [live inspection](#live-inspection)
- [x] Compare inspection and submission under identical observations for the [acceptance cases](milestone-03-backend-capabilities-architecture.md#acceptance-cases). [Agreement tests](../../../../src/runtime/tests/inspect.rs)
- [x] Demonstrate the [application policy cases](milestone-03-backend-capabilities-architecture.md#application-policy). Distinguish sandbox scope, delegated authority, permission to search, observed execution and source freshness. [Consumer example](../../../../tests/private_draft.rs)
- [x] Run the [private draft example](milestone-03-backend-capabilities-architecture.md#private-draft-and-public-lookup) with two drafts and one public topic. Verify the permitted lookup, comparison and reviewed edit, plus the blocked disclosures and unauthorized actions. [Consumer example](../../../../tests/private_draft.rs) and the Codex search case in the [fixture inventory](../../../phase-1/evidence/offline-fixtures.md#p2-m3-capability-inspection-cases)
- [x] Show that existing `Client::check` capability results, listing and text submission are [unchanged](milestone-03-backend-capabilities-architecture.md#keep-clientcheck-stable). [Cargo gate](#cargo-gate)
- [x] Update rustdoc, README, user and troubleshooting guides, architecture and the [support matrix](../../../phase-1/evidence/README.md). Verify test-only evidence is absent from normal builds. [User guide](../../../user-guide.md#inspect-before-sending), [troubleshooting](../../../troubleshooting-guide.md#inspection-answers) and [normal build](#cargo-gate)
- [x] Record the turns used per provider against the [inference budget](milestone-04-capability-experiments-overview.md#inference-budget). [Inference accounting](#inference-accounting)
- [x] Pass the [standard Cargo gate](../../../contribution-guide.md#required-validation) and update phase status, changelog and index with evidence. [Cargo gate](#cargo-gate)

## Verification evidence

The scripted and loopback cases are indexed in the [offline fixture inventory](../../../phase-1/evidence/offline-fixtures.md#p2-m3-capability-inspection-cases). Every refusal case also checks that no synthetic user content reached the peer.

### Live inspection

`cargo test --lib inspects_every_profile_live -- --ignored` ran on the working tree based on `4f6e4ed`. It sends no prompt. Codex and Claude used their existing logins, and Qwen used a disposable configuration.

| Profile | Observed version and model | Time | Result |
|---|---|---:|---|
| Codex | `0.172.0`, `gpt-5.6-luna` | 1.69 s | Login and model passed. PNG and schema were each `Verified`. The model declares image input. |
| Claude Code | `2.1.334`, `claude-sonnet-4-6` | 0.98 s | Login passed and schema was `Verified`. Four effort levels reported. |
| Qwen ACP | `0.29.4`, `qwen3.6:35b-a3b` | 0.54 s | Model passed and text was `Baseline`. The agent declares images, and the connector has no image path. |
| Qwen headless | `0.28.4-alt-ai-literal.1`, `qwen3.6:35b-a3b` | 0.02 s | Schema was `Verified`. Nothing in this mode reports the model before a turn. |
| Ollama chat | `0.40.3`, `qwen3.6:35b-a3b` | 0.005 s | PNG was `Verified`. |
| Ollama local-only | `0.40.3`, `qwen3.6:35b-a3b` | 0.007 s | JPEG was `Verified` for the qualified digest. |

### Inference accounting

P2-M3 sent no inference turns. The shared budget stays at [Codex 29, Claude Code 7 and hosted Qwen 0](milestone-02-model-selection-overview.md#inference-accounting) of 500.

### Cargo gate

`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` passed with 238 offline tests. 31 opt-in tests were excluded. The examples in the [user guide](../../../user-guide.md) compile. A normal `cargo build` contains no test connector or injected evidence.
