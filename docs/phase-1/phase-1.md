# Phase 1 — Project foundation

Status: Active

Establish the project foundation, implement the four target connectors, and qualify the Rust package for version `1.0.0`. See [product scope](../product-scope.md) for the release scope and performance metrics.

## Exit criteria

All listed milestones are complete. Milestones from P1-M3 onward meet the [standard exit gate](../development-process.md#definition-of-done). Offline and live checks verify one-shot text and streaming on all four target connectors. Each enabled optional capability has live evidence for its supported scope.

## Milestones

| ID | Theme | Status | Exit gate |
|----|-------|--------|-----------|
| P1-M1 | [Research](milestone-01-research-overview.md) | Done | Exempt from the standard Cargo gate |
| P1-M2 | Architecture ([overview](milestone-02-architecture-overview.md), [architecture plan](milestone-02-architecture-architecture.md)) | Done | [Direct transport smoke tests recorded](milestone-02-architecture-architecture.md#selected-transports). Exempt from the standard Cargo gate. |
| P1-M3 | Scaffolding ([overview](milestone-03-scaffolding-overview.md), [architecture plan](milestone-03-scaffolding-architecture.md)) | Done | [Standard gate passed](milestone-03-scaffolding-overview.md#completion-checklist) |
| P1-M4 | Ollama and end-to-end connector operation ([overview](milestone-04-ollama-overview.md), [architecture plan](milestone-04-ollama-architecture.md)) | Done | [Standard gate and live Ollama checks passed](milestone-04-ollama-overview.md#completion-checklist) |
| P1-M6 | Codex App Server ([overview](milestone-06-codex-app-server-overview.md), [architecture plan](milestone-06-codex-app-server-architecture.md), [findings](milestone-06-codex-app-server-findings.md), [design notes](../archive/milestone-06-codex-app-server-design-notes.md)) | Done | [Standard gate and live Codex checks passed](milestone-06-codex-app-server-overview.md#completion-checklist) |
| P1-M5 | Shared CLI supervision and Claude Code text ([overview](milestone-05-cli-connectors-overview.md), [architecture plan](milestone-05-cli-connectors-architecture.md)) | Done | Standard and independent Claude text qualification |
| P1-M7 | Native sessions and verified optional capabilities ([overview](milestone-07-native-sessions-overview.md), [architecture plan](milestone-07-native-sessions-architecture.md)) | Done | [Standard gate, live evidence for enabled modes, and a disposition for each candidate](milestone-07-native-sessions-overview.md#completion-checklist) |
| P1-M11 | Qwen ACP text ([overview](milestone-11-qwen-acp-text-overview.md), [architecture plan](milestone-11-qwen-acp-text-architecture.md)) | Done | [Standard gate and stock Qwen ACP text qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification). |
| P1-M12 | Claude Code text-only disposition ([overview](milestone-12-cli-tool-qualification-overview.md)) | Done | [Standard gate, qualified text route, and tool deferral](milestone-12-cli-tool-qualification-overview.md#completion-checklist) |
| P1-M13 | Refactoring ([overview](milestone-13-refactoring-overview.md), [architecture plan](milestone-13-refactoring-architecture.md)) | Done | [Standard gate, connector extension proof, and verified API documentation and handoffs](milestone-13-refactoring-overview.md#completion-evidence) |
| P1-M14 | Opt-in Claude Code tools and hooks ([overview](milestone-14-claude-managed-tools-overview.md), [architecture plan](milestone-14-claude-managed-tools-architecture.md)) | Done | [Standard gate, default tools-off behavior, and live evidence for the opt-in profile](milestone-14-claude-managed-tools-overview.md#completion-checklist) |
| P1-M8 | 1.0.0 release qualification ([overview](milestone-08-release-qualification-overview.md), [architecture plan](milestone-08-release-qualification-architecture.md)) | Done | [Standard gate, live connector and timing evidence, verified package, and GU handoff](milestone-08-release-qualification-overview.md#completion-checklist) |
| P1-M9 | GU parity and cutover ([overview](milestone-09-gu-parity-cutover-overview.md), [architecture plan](milestone-09-gu-parity-cutover-architecture.md)) | Done | [Standard gate, parity matrix dispositions, GU gate, and one-change cutover](milestone-09-gu-parity-cutover-overview.md#completion-checklist) |
| P1-M10 | BU Ollama migration ([overview](milestone-10-bu-ollama-migration-overview.md), [architecture plan](milestone-10-bu-ollama-migration-architecture.md)) | Done | [Standard gate, BU parity and cutover evidence](milestone-10-bu-ollama-migration-overview.md#completion-checklist) |
| P1-M15 | Security hardening ([overview](milestone-15-security-hardening-overview.md), [architecture plan](milestone-15-security-hardening-architecture.md)) | Active | [Standard gate, rejected unsafe CLI configurations, advisory check, and verified 1.2.1 archive](milestone-15-security-hardening-overview.md#completion-checklist) |

P1-M11 builds on the verified shared CLI supervision. P1-M12 depends on the qualified Claude text route. P1-M7 may qualify optional capabilities on routes that are ready. P1-M13 follows P1-M12. P1-M14 follows P1-M13 and hands the Claude profiles to P1-M8. See the [P1-M8 prerequisites](milestone-08-release-qualification-overview.md#prerequisites).

P1-M9 verifies parity for GU’s existing connector workflows before a single cutover. After GU, P1-M10 migrates BU’s Ollama transport and image input while preserving its caption prompts and application logic. P1-M15 follows P1-M10 and ships the security hardening as `1.2.1`.
