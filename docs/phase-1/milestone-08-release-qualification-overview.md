# P1-M8 — 1.0.0 release qualification

Status: Planned

Qualify a single `alt-ai` 1.0.0 package candidate on the reference Mac and hand its revision, supported configurations, and evidence to P1-M9. See the [architecture plan](milestone-08-release-qualification-architecture.md) for acceptance cases and the release evidence format.

## Prerequisites

- Complete P1-M5, P1-M6, P1-M7, P1-M11, P1-M12, P1-M13, and P1-M14 in [Phase 1 order](phase-1.md#milestones). Use the P1-M6 tool-policy evidence, the [P1-M12 Claude text-only handoff](milestone-12-cli-tool-qualification-overview.md#release-handoff), the [P1-M13 API and documentation handoff](milestone-13-refactoring-architecture.md#task-9--update-documentation-and-handoffs), the [P1-M14 opt-in profile evidence](milestone-14-claude-managed-tools-overview.md#completion-checklist), and the [P1-M7 capability handoff](evidence/optional-capabilities.md#release-handoff).
- Identify the installed CLI versions, reference Ollama endpoint, effective models, isolated workspaces, authorized profiles, and permitted live test budgets before running live checks.

## Scope

- Verify the public Rust API, offline contract, and live one-shot text and streaming for Qwen Code, Claude Code, Codex, and Ollama. Reconcile every enabled optional capability and tool policy with its qualified scope and check cancellation and cleanup against the documented semantics of each route.
- Verify structured operation timings, observed waits, and outcomes on all four routes. Address release-blocking gaps within the approved product scope.
- Verify the assembled 1.0.0 Cargo package and a downstream-style build from its unpacked contents. Update supported configurations, setup instructions, and known limitations. Registry publication, GU cutover, and BU migration are outside P1-M8.

## Sequence

1. Build the candidate matrix from the prerequisite evidence and identify gaps in the public contract, observability, and package contents.
2. Close release-blocking gaps. Run the offline gate, verify the package, and exercise an independent consumer.
3. Run the opt-in live public-API matrix on the reference Mac. Record results and reconcile the supported scope with readiness and request admission.
4. Record the qualified candidate and give P1-M9 the integration instructions and known connector limitations.

## Completion checklist

- [ ] Prerequisite milestones are complete and the qualification record identifies the candidate revision, Cargo and Rust versions, host, and tested connector configurations.
- [ ] One-shot text and streaming pass through the public API on all four routes. Results record correlated terminals and route-specific cancellation and cleanup. Every enabled optional capability and tool has applicable live evidence. Unverified combinations stay disabled.
- [ ] Offline contract coverage verifies release-critical failure, isolation, and lifecycle behavior. Readiness, admission, and the support matrix agree.
- [ ] Each connector emits sanitized timings and terminal outcomes for the observable stages. Controlled offline cases verify wait boundaries, missing observations, and rate-limit handling.
- [ ] The `1.0.0` package passes Cargo's package verification. A separate Cargo consumer builds against the unpacked artifact, and its setup example uses only public APIs.
- [ ] README, Rustdoc, architecture, and the evidence index reflect the candidate. P1-M9 receives the qualified revision or artifact reference, public integration examples, and known limitations.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes without provider access.
