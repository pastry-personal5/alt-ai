# Phase 2 changelog

Status: Active

Owner decisions and changes to the Phase 2 plan.

## Entries

- 2026-12-12 — plan update — Mark [P2-M1](milestone-01-model-discovery-overview.md#completion-checklist) done after the Qwen Code and Ollama live checks passed. Nothing was released.
- 2026-12-12 — owner — Settle [P2-M2 choices](milestone-02-backend-capabilities-overview.md#prerequisites-and-decisions). Move the model override to `Request::model`, a source-breaking change. Let callers pick a session's model at creation. Keep accepting every Codex PNG layout that works today.
- 2026-12-12 — owner — Limit live inference to 500 turns per non-free provider and use cheap models. The [budget](milestone-03-capability-experiments-overview.md#inference-budget) applies to P2-M2 and P2-M3 separately.
- 2026-12-12 — owner — Split P2-M2. It keeps the API contract, inspection and consumer example. [P2-M3](milestone-03-capability-experiments-overview.md) takes the recognition, retention and performance experiments. Do not release yet. The version will be chosen when a release is planned.
- 2026-12-12 — plan review — Correct [P2-M2](milestone-02-backend-capabilities-overview.md) against the code and installed CLIs. Cover default-model evidence on every connector, protect existing Codex image layouts and per-feature readiness, and record which pinned builds the Claude schema and Qwen headless checks need. Missing access now closes an item only through a later run or an owner deferral. Live runs need an owner-approved budget. The API and version remain open.
- 2026-12-12 — planning request — Explore [prompt injection defenses](../research/prompt-injection-defenses.md) that preserve useful capabilities. Pair a private review and separate public lookup with checks that untrusted input cannot grant permissions or trigger unauthorized effects.
- 2026-12-12 — planning request — Explore [how an application using alt-ai can control sandboxing, modes and permissions](../research/application-permission-controls.md). Propose reporting existing restrictions and choosing compatible profiles in P2-M2. New grants, interactive approvals and process isolation remain open design options.
- 2026-12-12 — plan review — Separate [P2-M2's required API work](milestone-02-backend-capabilities-overview.md#scope-and-sequence) from qualification experiments. Specify how inspection and submission share selected-model evidence, when to withhold a candidate and how to compare [paired measurements](../research/session-retention-and-inference-performance.md#how-to-decide). The API and version remain open.
- 2026-12-12 — owner request — Expand P2-M2 with [session retention and inference performance ideas](../research/session-retention-and-inference-performance.md). The proposed experiments cover Qwen ACP reload, Claude policy checks, Codex worker reuse and Ollama inference. Existing retention defaults remain unchanged.
- 2026-12-12 — owner request — Plan [P2-M2](milestone-02-backend-capabilities-overview.md) after P2-M1. [Compare backend capabilities](../research/backend-capabilities.md), including image delivery and recognition, and reconsider switches and arguments. Breaking changes are allowed in the follow-up. Its API and release version remain open. P2-M1 keeps its `1.3.0` target.
- 2026-12-10 — owner — Keep Qwen Code ACP model listing, after briefly dropping it. Qwen headless still returns `Error::ModelListUnavailable`.
- 2026-12-10 — owner — Start P2-M1. Add a public model list for Codex first, then for Claude Code, Qwen Code, and Ollama where the provider supports it.
- 2026-12-10 — owner — Keep `ReasoningEffort` unchanged and release as `1.3.0`. The Codex list leaves out levels the enum can't express, such as `max` and `ultra`.
