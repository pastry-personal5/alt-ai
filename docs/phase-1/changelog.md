# Phase 1 changelog

Status: Active

Records owner decisions and changes to the Phase 1 plan.

## Entries

- 2026-12-01 — Project owner — Approved the [P1-M4 architecture plan](milestone-04-ollama-architecture.md). Implementation hasn't started.
- 2026-12-01 — Project owner — Required the intermittent log-capture test to be fixed as a separate change before P1-M4 starts. See the [prerequisite](milestone-04-ollama-overview.md#prerequisite).
- 2026-12-01 — Project owner — Required every adapter to wait for the first poll of `next()` to send work, so the runtime can tell when nothing was sent. This also applies to P1-M5 and P1-M6. See the [P1-M4 plan](milestone-04-ollama-architecture.md#approaches).
- 2026-12-01 — Project owner — Allowed Ollama credentials for spellings that normalize to a loopback IP. Chose `uncertain` for a connection refused after the version check, and `failed` for HTTP 400. See the [P1-M4 plan](milestone-04-ollama-architecture.md#approaches).
- 2026-12-01 — Project owner — Left long-prompt delays out of the P1-M4 live tests and kept them as a [documented risk](milestone-04-ollama-architecture.md#risks-to-verify).
- 2026-12-01 — Project owner — Allowed adjacent `Progress` events to merge for every provider, after a live Ollama reply sent more thinking frames than the default event limit. See the [P1-M4 plan](milestone-04-ollama-architecture.md#frame-mapping).
- 2026-12-01 — Project owner — Chose NDJSON for all Ollama requests, replacing the planned single-JSON one-shot route. The public API has no delivery flag. See the [P1-M4 plan](milestone-04-ollama-architecture.md#approaches).
- 2026-12-01 — Project owner — Added an async credential resolver to P1-M4. How CLI connectors receive secrets is left to P1-M5. See the [P1-M4 plan](milestone-04-ollama-architecture.md#public-api-additions).
- 2026-12-01 — Project owner — Limited P1-M4 Ollama endpoints to HTTP, and credentials to literal loopback IPs. HTTPS is deferred until after 1.0.0. See the [P1-M4 plan](milestone-04-ollama-architecture.md#endpoint-and-http-policy).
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
