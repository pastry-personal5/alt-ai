# Phase 2 — Model discovery and backend capabilities

Status: Active

Let applications discover a profile's models, choose supported request and session options, and assess ways to reduce inference time. P2-M1 targets `1.3.0`. P2-M2 may introduce breaking changes. P2-M3 runs the live experiments. No release is planned yet.

## Exit criteria

- `Client::list_models` returns each connector's models where the provider reports them, and a documented error where it doesn't.
- Every listed model and reasoning level can be passed back through the corresponding typed request settings. Document migration from [the P2-M1 API](milestone-01-model-discovery-architecture.md#public-contract) for any breaking change.
- Applications can inspect the selected model without sending user content. Inspection and submission agree on profile restrictions and exact feature combinations under the same observations. A declaration alone cannot authorize an optional request.
- Record the combined recognition and retention results, including reproducible blockers and any owner deferral for missing access. State who stores history and which process can restart. Publish paired timing, quality and resource measurements for Codex and Ollama.

## Milestones

| ID | Theme | Status | Exit gate |
|----|-------|--------|-----------|
| P2-M1 | Model discovery ([overview](milestone-01-model-discovery-overview.md), [architecture plan](milestone-01-model-discovery-architecture.md)) | Done | [Standard gate and per-connector evidence](milestone-01-model-discovery-overview.md#completion-checklist) |
| P2-M2 | Backend capabilities and request options ([overview](milestone-02-backend-capabilities-overview.md), [architecture plan](milestone-02-backend-capabilities-architecture.md)) | Planned | [Model selection, inspection and consumer example](milestone-02-backend-capabilities-overview.md#completion-checklist) |
| P2-M3 | Capability experiments ([overview](milestone-03-capability-experiments-overview.md), [architecture plan](milestone-03-capability-experiments-architecture.md)) | Planned | [Recognition, retention and performance results](milestone-03-capability-experiments-overview.md#completion-checklist) |
