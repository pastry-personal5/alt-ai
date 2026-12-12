# P2-M3 — Capability inspection

Status: Planned

Let an application see what a selected model and profile can do before it sends user content. [Architecture plan](milestone-03-backend-capabilities-architecture.md). [P2-M4](milestone-04-capability-experiments-overview.md) runs the live experiments.

## Goal

An application should be able to answer three questions before sending user content.

- **Can this request run?** A user selects a model and attaches a PNG. Check image input, schema output and their combination independently without uploading the image or changing the profile default.
- **What can the backend access?** A user checks a fact in a private draft. Keep the public lookup separate from the private comparison. The app chooses the data, destination and edit target. A document or model reply cannot authorize a new action.
- **What survives a follow-up?** Show who stores history and what happens if the provider process exits.

## Prerequisites

- [P2-M2](milestone-02-model-selection-overview.md#completion-checklist) is done. Inspection reuses its request shape and matcher.
- Settle the [public contract](#decisions) before writing public types.
- Recheck the [installed and pinned provider versions](milestone-02-model-selection-overview.md#prerequisites) before each live run. Inspection sends no inference turns. Any live comparison with a submission counts against the [budget](milestone-04-capability-experiments-overview.md#inference-budget) shared with P2-M2, which has [already used part of it](milestone-02-model-selection-overview.md#inference-accounting).

## Decisions

The owner chose the full report on 2026-12-12. It covers request support, file, command and search access, the component enforcing each limit, and who stores history, for all six profiles. Keep default readiness and listing available, so existing text callers need no new query.

**Still open:** the public names and layout of the report, request shape and lookup result. Settle them before implementation and record them in the [changelog](changelog.md). The [proposed contract](milestone-03-backend-capabilities-architecture.md#proposed-public-contract) recommends:

1. A separate synchronous `Profile::access` for the local description, so an app can show access before starting a provider.
2. `Client::capabilities` for inspection and `CapabilityReport::support` for the local lookup.
3. A new `Support` result with `Baseline`, `Verified`, `Unsupported` and `Unknown`, leaving `CapabilityStatus` and `CheckReport` unchanged.

## Scope and sequence

Cover the [six profiles](../research/backend-capabilities.md#what-applications-can-use-today). Each change includes its tests and affected documentation.

1. **Local description.** Describe configured access and history without contacting a provider.
2. **Lookup rules.** Decide support from the [restrictions](milestone-03-backend-capabilities-architecture.md#restrictions-outside-the-evidence-rows), request validators and evidence rows. Test against scripted observations.
3. **Bounded inspection.** Observe the selected model on each connector and return the report. Cover profiles that cannot list models.
4. **Consumer example.** Demonstrate the [permission controls](../research/application-permission-controls.md) and [prompt injection defenses](../research/prompt-injection-defenses.md) with a scripted consumer. Include the current [web search limits](../research/web-search-capabilities.md).

**Outside P2-M3** are the [P2-M4 experiments](milestone-04-capability-experiments-overview.md), a release, a standalone app, new tool grants or search modes, interactive approvals, new sandboxes, arbitrary CLI flags, file or URL fetching, persistent uploads, automatic fallback, new connectors and downstream cutovers. Other image combinations, process-bound sessions, application restart recovery and automatic context management remain research options. Preserve [existing product decisions](../product-scope.md#decided--ask-before-changing).

## Completion checklist

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Distinguish scripted, loopback and live results and follow the [live-test guidance](../contribution-guide.md#live-tests).

- [ ] Record the owner's choice of public names and layout in the [changelog](changelog.md) and remove the item from "Undecided" in [AGENTS.md](../../AGENTS.md).
- [ ] For all six profiles, show local access and [history](milestone-03-backend-capabilities-architecture.md#describe-history) without starting a provider or resolving credentials.
- [ ] Test bounded inspection on all six profiles, including unavailable listing, authentication failure, malformed or oversized replies, timeout, cancellation and cleanup.
- [ ] Compare inspection and submission under identical observations for the [acceptance cases](milestone-03-backend-capabilities-architecture.md#acceptance-cases).
- [ ] Demonstrate the [application policy cases](milestone-03-backend-capabilities-architecture.md#application-policy). Distinguish sandbox scope, delegated authority, permission to search, observed execution and source freshness.
- [ ] Run the [private draft example](milestone-03-backend-capabilities-architecture.md#private-draft-and-public-lookup) with two drafts and one public topic. Verify the permitted lookup, comparison and reviewed edit, plus the blocked disclosures and unauthorized actions.
- [ ] Show that existing `Client::check` capability results, listing and text submission are [unchanged](milestone-03-backend-capabilities-architecture.md#keep-clientcheck-stable).
- [ ] Update rustdoc, README, user and troubleshooting guides, architecture and the [support matrix](../phase-1/evidence/README.md). Verify test-only evidence is absent from normal builds.
- [ ] Record the turns used per provider against the [inference budget](milestone-04-capability-experiments-overview.md#inference-budget).
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and update phase status, changelog and index with evidence.
