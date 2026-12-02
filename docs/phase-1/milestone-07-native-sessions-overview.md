# P1-M7 — Native sessions and verified optional capabilities

Status: Planned

Enable native session continuation, confirmed compaction, structured output, and image input where the public connector passes live qualification. Reuse the one-shot runtime and the selected transports. See the [architecture plan](milestone-07-native-sessions-architecture.md) for the route matrix and implementation sequence.

## Prerequisites

- Use the qualified baseline for each route. Codex provides the ephemeral worker pool handoff. Claude's baseline is P1-M5, and Qwen's is P1-M11. Candidate work may proceed on qualified routes while another route is blocked. [Phase 1 order](phase-1.md#milestones), [Codex handoff task](milestone-06-codex-app-server-architecture.md#task-8-live-checks-and-documentation).
- Resolve the session-handle and process-lifetime questions in the [architecture plan](milestone-07-native-sessions-architecture.md#decisions-before-session-implementation). Confirm the authorized profiles, models, and live test budgets before making provider calls.

## Scope

- Native start, send, resume, and clear through the existing session API. Serialize mutations within a resolved session scope. Require profile opt-in when the route retains native history.
- Compaction with correlated completion evidence and schema-constrained responses with local validation. Support image input through a verified byte-based route.
- Keep unsupported and unverified combinations disabled. Record the disposition of every candidate, including failures and blocked probes. Phase 1 still requires live text and streaming from all four connectors.
- Preserve caller-owned transcripts, CLI tool and approval policy, and existing one-shot behavior. Transport changes, new dependencies, provider history deletion, and downstream migrations are outside this plan.

## Sequence

1. Confirm candidate wire behavior under its route's qualified text policy and resolve the open session design questions.
2. Complete the shared capability, session admission, and terminal handling paths. Add deterministic contract coverage.
3. Implement each qualified route behind the capability gate. Exercise it with scripted peers and opt-in public-API live checks.
4. Publish the supported scope and sanitized evidence, run the Cargo gate, and hand the compatibility matrix to P1-M8.

## Completion checklist

- [ ] Session design decisions are recorded, each enabled route has completed its prerequisite text qualification, and every candidate has a documented result or open blocker.
- [ ] Readiness and request admission agree on capability scope. Missing, stale, mismatched, or unsupported evidence blocks the applicable request before dispatch, including requests with a model override or an unqualified combination of capabilities.
- [ ] Public-API tests cover session scope and retention checks, fresh start and clear, wrong native IDs, resume after provider process restart where supported, and serialized mutations across two handles. An unrelated session can progress independently. A cancelled queued send dispatches nothing.
- [ ] Session and compaction tests cover correlated success, failed and missing terminals, cancellation races, dropped operations, and bounded cleanup. Uncertain mutations are surfaced to the caller without automatic replay.
- [ ] Structured output tests cover the provider's final value, local schema validation, malformed and oversized results, and streaming reconciliation. Image tests verify actual pixels in a live response and cover unsupported media, encoding bounds, and pre-dispatch rejection offline.
- [ ] Every enabled mode passes a live public-API check under its recorded version, route, model, and profile constraints. Results include retention, policy checks on resume, and cancellation or process cleanup where relevant. Unqualified candidates stay disabled in code and are listed in the evidence.
- [ ] Rustdoc, README, architecture, evidence matrix, and fixture inventory match the implemented scope. P1-M8 receives the exact qualified combinations and unresolved provider limitations.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes without provider access.
