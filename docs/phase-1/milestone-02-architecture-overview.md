# P1-M2 — Architecture overview

Status: Done

Define the `alt-ai` 1.0.0 Rust API and connector architecture, and verify the common connector contract on the reference Mac. Hand P1-M3 the public signatures, provider mappings, and acceptance tests it needs for scaffolding and subsequent implementation.

## Scope and sequence

1. Use the [owner decisions](../product-scope.md#decided--ask-before-changing) and [P1-M1 findings](milestone-01-research-findings.md) as the design inputs.
2. Specify the common async contract, capability-specific operations, profile and session boundaries, provider adapters, and failure semantics. Use the [architecture plan](milestone-02-architecture-architecture.md) to track these decisions.
3. Propose dependencies for async execution, HTTP, serialization, JSON Schema validation, and logging. Record the necessary features, tradeoffs, and Apache-2.0 license compatibility. Request separate approval before adopting dependencies; proposals alone do not change `Cargo.toml` or the lockfile.
4. Gather offline protocol evidence, then run synthetic live smoke tests on all four connectors. Record the evidence and resolve any transport choice that fails the common baseline.
5. Finalize the architecture specification and derive the P1-M3 fixture and acceptance test list from the recorded evidence.

Connector implementation, dependency adoption, and application migrations belong to later work. The [Phase 1 plan](phase-1.md) exempts P1-M2 from the standard Cargo gate.

## Completion checklist

- [x] Document [public Rust signatures](../architecture.md#public-contract) and their behavior, including operation handles, capability checks, session ownership, and typed provider options.
- [x] Document [module responsibilities, data flow, and trust boundaries](../architecture.md#module-responsibilities), [provider mappings](milestone-02-architecture-architecture.md#selected-transports), and [dependency candidates with license evidence](milestone-02-architecture-architecture.md#dependency-candidates).
- [x] Record installed versions, protocol evidence, and sanitized offline results for framing, terminal status, cancellation, overflow, isolation, and cleanup. See the [evidence index](evidence/README.md) and [fixture inventory](evidence/offline-fixtures.md).
- [x] Record [direct one-shot text, streaming, and cancellation probes](milestone-02-architecture-architecture.md#selected-transports) for Qwen Code, Claude Code, Codex, and Ollama on the reference Mac.
- [x] Verify each optional capability claimed in the [provider probe records](evidence/README.md#optional-capability-evidence) for the tested version, transport, and applicable model.
- [x] Document the [implementation handoff](milestone-02-architecture-architecture.md#evidence-and-handoff), verify local documentation links, and update the available evidence records.
- [x] Publish the consolidated architecture reference and link it from the documentation index. See [architecture.md](../architecture.md).
- [x] Specify [caller-supplied connector configuration](../architecture.md#caller-supplied-configuration), including Codex home selection, profile identity, and launch behavior. Link the [implementation acceptance cases](evidence/offline-fixtures.md#p1-m3-cases) and verify the revised documentation links.

Evidence for a checked item must be linked from the architecture plan or the provider evidence index. A design statement without a fixture, trace, command result, or owner decision is not completion evidence.

The checked items refer to direct transport probes used to select the routes. Later implementation milestones qualify the public connector.

## Architecture review checklist

- [x] Align validation, provisional delivery, cancellation, terminal outcomes, and cleanup in the [public contract](../architecture.md#public-contract) and [request lifecycle](../architecture.md#request-lifecycle).
- [x] Document release targets, scoped provider evidence, and caller responsibilities in the [capability contract](../architecture.md#request-and-capability-types), [transport mapping](../architecture.md#adapter-and-transport-mapping), and [session contract](../architecture.md#session-identity-and-history).
- [x] Update the [scaffolding acceptance cases](evidence/offline-fixtures.md#p1-m3-cases) and verify local Markdown links and anchors.
