# P1-M8 — 1.0.0 release qualification

Status: Active

Qualify a single private `alt-ai` 1.0.0 Cargo package on the reference Mac. Give P1-M9 the artifact, the tested connector configurations, and the evidence needed to start GU parity work. See the [architecture plan](milestone-08-release-qualification-architecture.md) for execution and acceptance criteria.

## Prerequisites

- P1-M14 is complete. Take the qualified Claude profile scopes, exact regression commands, and managed-hook authorization conditions from its [release handoff](milestone-14-claude-managed-tools-overview.md#release-handoff).
- Use the [connector support matrix](evidence/README.md), [P1-M7 capability handoff](evidence/optional-capabilities.md#release-handoff), and [P1-M13 API handoff](milestone-13-refactoring-architecture.md#task-9--update-documentation-and-handoffs) to build the candidate matrix. Confirm installed versions, endpoint, model, policy, disposable workspaces, and campaign authorization before any live dispatch.
- The owner authorized up to 16 Claude, 12 Qwen, 40 Codex, and 16 Ollama requests on 2026-12-02, including retries, with synthetic inputs and disposable workspaces. The authorization covers the existing reference logins and Ollama endpoint, Claude's managed hooks, and the pinned Codex filesystem helper.

## Scope

- Verify readiness, one-shot text, streaming, cancellation, and cleanup through the public Rust API on Qwen Code, Claude Code, Codex, and Ollama. Reconcile each enabled optional capability and tool policy with its qualified scope.
- Verify structured operation timings, observed waits, and outcomes on all four connectors. Address release-blocking gaps within the approved product scope.
- Verify the package from a clean candidate revision and exercise a downstream consumer against the unpacked artifact. Update supported configurations, setup instructions, and known limitations. P1-M9 owns GU parity and cutover. P1-M10 owns BU migration. Registry publication is outside Phase 1 release qualification.

## Sequence

1. Review prerequisite evidence, map the supported profiles and modes to acceptance cases, and identify gaps in observability, offline coverage, or packaging.
2. Close release-blocking gaps and freeze the candidate. Run the standard Cargo gate, verify the package and embedded fixtures, and exercise an independent consumer.
3. Run the opt-in live matrix against the candidate on the reference Mac. Record what ran, which scoped evidence applies, and any failed or blocked rows.
4. Reconcile the matrix with the public docs, readiness, and admission. Any change to shipped contents requires a new artifact and re-verification. Record the qualified candidate and hand it to P1-M9.

## Completion checklist

- [ ] P1-M14 is complete. The qualification record identifies the clean source revision, artifact SHA-256, toolchain, reference host, and live campaign authorization.
- [ ] Readiness, one-shot text, streaming, and in-flight cancellation pass on all four public connectors. Each row records reconciliation and local cleanup under that connector's contract.
- [ ] Every enabled tool policy and optional feature combination, including each exposed Claude opt-in, has applicable live evidence. The support matrix, readiness, and pre-dispatch admission agree. Requests requiring an unverified combination fail before dispatch.
- [ ] Offline evidence covers release-critical failure, resource limits, isolation, lifecycle, and rate-limit handling. Controlled cases verify timing boundaries, absent observations, and last-known stage on unexplained waits. Sanitized live operation records cover all four connectors.
- [ ] Cargo verifies the private `1.0.0` package. The unpacked archive passes its offline tests. An independent path-dependency consumer compiles the public setup examples and passes readiness, streaming, and final-result checks against a local fake peer.
- [ ] README, rustdoc, user and troubleshooting guides, architecture, and the support matrix reflect the qualified scope. The evidence index links the exact candidate and artifacts. P1-M9 has the integration examples, setup requirements, and connector limitations.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes without provider access.
