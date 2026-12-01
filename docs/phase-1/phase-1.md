# Phase 1 — Project foundation

Status: Active

Establish the project foundation, implement the four target connectors, and qualify the Rust package for version `1.0.0`. See [product scope](../product-scope.md) for the release scope and performance metrics.

## Exit criteria

P1-M1 through P1-M10 are complete, with P1-M3 onward meeting the [standard exit gate](../development-process.md#definition-of-done). Offline and live checks verify one-shot text and streaming on all four target connectors. Each enabled optional capability has live evidence for its supported scope.

## Milestones

| ID | Theme | Status | Exit gate |
|----|-------|--------|-----------|
| P1-M1 | [Research](milestone-01-research-overview.md) | Done | Exempt from the standard Cargo gate |
| P1-M2 | Architecture ([overview](milestone-02-architecture-overview.md), [architecture plan](milestone-02-architecture-architecture.md)) | Done | [Live connector smoke tests recorded](evidence/README.md). Exempt from the standard Cargo gate. |
| P1-M3 | Scaffolding ([overview](milestone-03-scaffolding-overview.md), [architecture plan](milestone-03-scaffolding-architecture.md)) | Done | [Standard gate passed](milestone-03-scaffolding-overview.md#completion-checklist) |
| P1-M4 | Ollama and end-to-end connector operation ([overview](milestone-04-ollama-overview.md), [architecture plan](milestone-04-ollama-architecture.md)) | Done | [Standard gate and live Ollama checks passed](milestone-04-ollama-overview.md#completion-checklist) |
| P1-M5 | CLI supervision, Qwen Code, and Claude Code ([overview](milestone-05-cli-connectors-overview.md), [proposed architecture plan](milestone-05-cli-connectors-architecture.md)) | Planned | Standard |
| P1-M6 | Codex App Server ([overview](milestone-06-codex-app-server-overview.md), [architecture plan](milestone-06-codex-app-server-architecture.md), [findings](milestone-06-codex-app-server-findings.md), [design notes](milestone-06-codex-app-server-design-notes.md)) | Planned | Standard |
| P1-M7 | Native sessions and verified optional capabilities | Planned | Standard |
| P1-M8 | 1.0.0 release qualification | Planned | Standard |
| P1-M9 | GU parity and cutover | Planned | Standard |
| P1-M10 | BU Ollama migration | Planned | Standard |

### Future milestone scope

| ID | Theme | Scope |
|----|-------|-------|
| P1-M6 | Codex App Server | Add text requests, streaming, and cancellation using a [small warm pool](milestone-06-codex-app-server-design-notes.md#process-choice). Enforce the [MCP policy](../architecture.md#execution-and-data-boundaries), with optional read-only filesystem MCP. |
| P1-M9 | GU parity and cutover | Verify parity for GU’s existing connector workflows, then switch GU in one cutover. |
| P1-M10 | BU Ollama migration | After GU, migrate BU’s Ollama transport and image input while preserving its caption prompts and application logic. |
