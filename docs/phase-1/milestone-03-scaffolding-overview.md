# P1-M3 — Scaffolding overview

Status: Done

Create the Rust library scaffold and verify the shared connector contract offline. Give P1-M4 a tested entry point for the first live connector.

## Scope and sequence

1. Establish the Cargo library and prove one successful `run_once` with a private scripted adapter, from a caller-supplied profile through provisional text and the final outcome.
2. Extend that path with readiness and capability checks, admission, bounded streaming, terminal reconciliation, session scope, and cleanup. Exercise the public entry points with scripted responses and controlled timing.
3. Verify framing and process boundaries with synthetic wire replays and fake child processes. Use the [fixture inventory](evidence/offline-fixtures.md#p1-m3-cases) as the acceptance list and the [scaffolding architecture plan](milestone-03-scaffolding-architecture.md) for implementation boundaries.
4. Document the verified scaffold and hand the request, event, and terminal boundaries to P1-M4 for live Ollama integration. Provider adapters, live capability qualification, and downstream migrations belong to later milestones.

## Completion checklist

- [x] The Cargo library builds, and its public API has rustdoc for profiles, requests, operations, sessions, and outcomes.
- [x] A scripted one-shot request exercises submission, ordered events, and a completed result with provenance. Pre-submission errors and failures after a handle is returned follow the public contract.
- [x] Offline tests cover framing, readiness and capability scope, terminal correlation, partial failures, schema validation, and rate-limit failures.
- [x] Offline tests verify ordered bounded streams, count and byte overflow, reader drop, independent session progress, and repeatable final outcomes.
- [x] Offline tests verify queued cancellation, terminal reconciliation, local abort uncertainty, and bounded child cleanup.
- [x] Offline tests verify queue and operation deadlines, independent stop and cleanup budgets, and bounded wire, result, and stderr handling.
- [x] Offline tests verify native session scope and serialization, Codex home selection and reuse, tool-policy denial, and diagnostic redaction.
- [x] The fixture inventory links to the implemented tests, and the README and architecture describe the offline scaffold and its current availability. The P1-M4 handoff identifies the private boundary and the Ollama cases to carry forward.
- [x] `cargo fmt --all -- --check` passes.
- [x] `cargo clippy --all-targets -- -D warnings` passes.
- [x] `cargo test` passes without access to provider accounts or endpoints.

## Review checklist

- [x] Enforce the profile queue cap when origin, connector-wide worker, or session capacity blocks admission. Verify that eligible work can use available capacity and that releasing a worker admits waiting work.
- [x] Preserve exchange read failures and reconcile them alongside provider and cleanup evidence.
- [x] Rerun `cargo build` and the standard Cargo gate. All 31 offline tests pass.

See the [acceptance evidence](evidence/offline-fixtures.md#p1-m3-cases) and the [P1-M4 handoff](milestone-03-scaffolding-architecture.md#handoff-to-p1-m4).
