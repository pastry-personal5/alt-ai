# Phase 2 — Model discovery

Status: Active

Let applications discover which models a profile's connector offers and which reasoning levels each model accepts, so they can choose a model and level for each request. Ships as `1.3.0`.

## Exit criteria

- `Client::list_models` returns each connector's models where the provider reports them, and a documented error where it doesn't.
- Every listed model can be passed back as the model override, and every listed reasoning level can be sent through `ProviderOptions`.

## Milestones

| ID | Theme | Status | Exit gate |
|----|-------|--------|-----------|
| P2-M1 | Model discovery ([overview](milestone-01-model-discovery-overview.md), [architecture plan](milestone-01-model-discovery-architecture.md)) | Active | [Standard gate and per-connector evidence](milestone-01-model-discovery-overview.md#completion-checklist) |
