# Phase 1 changelog

Status: Active

Records owner decisions and changes to the Phase 1 plan.

## Entries

- 2026-12-01 — Project owner — Added P1-M9 for GU parity and cutover and P1-M10 for BU's Ollama migration. Detailed milestone plans are deferred.
- 2026-12-01 — Project owner — Requested caller-supplied connector configuration, including a custom Codex home. See the [profile contract](../architecture.md#caller-supplied-configuration).
- 2026-12-01 — Project owner — Set Ollama's 1.0.0 reference model to `qwen3.6:35b-a3b` for connector testing and capability evidence.
- 2026-12-01 — Project owner — Approved live smoke testing, the provider-neutral API baseline, the sanitized evidence index, and free adoption of compatible implementation dependencies when needed. Ollama uses the local endpoint on port `8186`.

- 2026-12-01 — Project owner — Approved the async API shortlist, bounded streaming, result provenance, and the GU-then-BU adoption order. See [product scope](../product-scope.md#decided--ask-before-changing).
- 2026-12-01 — Project owner — Chose one CLI transport per provider for P1-M2 and required live smoke evidence from all four connectors before completion. Dependency candidates are proposals for separate approval. See the [architecture overview](milestone-02-architecture-overview.md).
- 2026-12-01 — Project owner — Added performance measurement and delay logging to the 1.0.0 target. See [product scope](../product-scope.md).
- 2026-12-01 — Project owner — Deferred connector handling of rate-limit delays for Phase 1 and kept rate-limit errors visible to callers. See [product scope](../product-scope.md).
- 2026-12-01 — Project owner — Set Phase 1's target to Rust package version `1.0.0`. See the [Phase 1 plan](phase-1.md).
- 2026-12-01 — Project owner — Deferred LM Studio and kept Ollama as the only first-version API connector. See [product scope](../product-scope.md).
- 2026-12-01 — Project owner — Set the CLI compatibility target to the installed Qwen Code, Claude Code, and Codex CLIs, covering their current major versions and later. See [product scope](../product-scope.md).
- 2026-12-01 — Project owner — Expanded CLI runtime research and added API-based connectors, starting with Ollama and LM Studio. See the [research overview](milestone-01-research-overview.md).
- 2026-12-01 — Project owner — Reopened P1-M1 to explore additional package features. See the [feature brainstorm](../research/feature-brainstorm.md).
- 2026-12-01 — Project owner — Scoped P1-M1 to Qwen Code, Claude Code, and Codex CLI connectors, covering basic interfaces, compaction, and clear. See the [research overview](milestone-01-research-overview.md).

- 2026-11-29 — Project owner — Exempted Research and Architecture from all milestone exit gates.
