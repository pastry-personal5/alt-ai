# P1-M7 — Native sessions and verified optional capabilities

Status: Done

Qualify native session continuation, confirmed compaction, structured output, and image input through the built-in public connectors. Enable each mode only within the scope proven by live evidence. The [architecture plan](milestone-07-native-sessions-architecture.md) defines the candidates, owner decisions, and acceptance tests.

## Prerequisites

- Use the qualified text baseline for each route. [P1-M6 Codex](evidence/codex.md#p1-m6-connector-qualification), [P1-M5 Claude](evidence/claude-code.md#p1-m5-public-connector-qualification), and [P1-M4 Ollama](evidence/ollama.md#p1-m4-connector-verification) are complete. Qwen ACP work waits for [P1-M11](milestone-11-qwen-acp-text-overview.md).
- Start with tools off on Codex and Claude. Qualify Qwen optional capabilities under the P1-M11 stock ACP launch policy. Tool-enabled Codex and Claude profiles need the applicable P1-M6 or P1-M12 tool proofs and live evidence for the optional mode under that policy.
- Use the approved [handle ownership and process lifetime](milestone-07-native-sessions-architecture.md#decisions-before-session-implementation). Confirm authorized profiles, models, endpoints, and live budgets before provider probes.

## Scope

- Reuse the session API for fresh start, send, resume, and clear, subject to the qualified retention mode. Compact a session only where the provider confirms completion.
- Carry provider-enforced schemas and locally validated results through the existing request and outcome types. Qualify ordered image parts backed by caller-supplied bytes.
- Preserve one-shot behavior, caller-owned transcripts, and CLI policy. Transport changes, dependency changes, provider history deletion, and downstream migrations are outside this milestone. Handle import and export require an owner scope decision.
- Track every candidate as enabled, unsupported, failed, blocked, or deferred, with the supporting observation or reason. A documented disabled optional candidate can close its P1-M7 row. P1-M8 still requires live one-shot text and streaming on all four routes.

## Sequence

1. Record the session decisions and candidate dispositions. Probe the selected wire paths with scripted peers and sanitized fixtures. Shape one-shot schema and image work independently of session decisions.
2. Extend shared admission and terminal handling for the selected modes. Start with Codex and Claude and add Qwen ACP after its baseline qualifies. Keep evidence scoped to each mode and policy.
3. Run live checks through the public API before enabling any optional capability. Re-run affected text and policy regressions after enabling it.
4. Publish the supported scope and send the qualification matrix to [P1-M8](milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix).

## Qualification record

See the [live scope and candidate dispositions](evidence/optional-capabilities.md) and the [offline fixtures](evidence/offline-fixtures.md#p1-m7-cases).

## Completion checklist

- [x] The owner has resolved the session decisions, and each candidate has a recorded disposition and supporting evidence or reason. Every enabled row has a qualified text baseline.
- [x] Readiness and admission use the same evidence criteria. Offline tests reject missing, expired, conflicting, or mismatched evidence, unqualified model overrides, session modes, and capability combinations. A queued request whose evidence changes before execution sends no input.
- [x] Public API tests cover handle scope, retention opt-in, fresh start and clear, wrong native IDs, and the approved cross-connector behavior. Concurrent aliases serialize and independent sessions can progress within configured limits.
- [x] Scripted peers prove first-poll dispatch, cancellation before dispatch, correlated completion and cancellation, ambiguous outcomes without replay, and bounded cleanup after timeout or drop. Session tests also cover policy mismatch on resume and failed clear.
- [x] Structured output tests exercise the route's authoritative final value, offline schema validation, malformed or oversized results, and stream reconciliation. Image tests cover media and wire bounds, part order, and rejection before dispatch.
- [x] Every enabled mode passes its live acceptance checks under the recorded version, model, policy, workspace, and retention constraints. The matrix links to sanitized results and documents any disabled mode and reason.
- [x] Rustdoc, README, architecture, support matrix, fixture inventory, and Phase 1 status reflect the evidence. The P1-M8 handoff lists the qualified combinations and the conditions that require a rerun.
- [x] `cargo fmt --all -- --check` passes.
- [x] `cargo clippy --all-targets -- -D warnings` passes.
- [x] `cargo test` passes without provider access.

## Review checklist

- [x] Bound optional admission checks and eliminate redundant checks for work that already holds active capacity. Verify that queued work still rechecks evidence before dispatch.
- [x] Exercise retained first-send rejection, compaction correlation, and model reroutes with scripted peers.
- [x] Verify that Codex schema output uses the completed item when its provisional text differs.
- [x] Verify provider wire bounds and media checks before sending optional input.
- [x] Update the [offline fixture inventory](evidence/offline-fixtures.md#p1-m7-cases) and pass the standard Cargo gate with 163 offline tests. Live results remain recorded in the [qualification matrix](evidence/optional-capabilities.md).
