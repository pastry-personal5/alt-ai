# P1-M3 — Scaffolding architecture

Status: Active

Translate the [shared connector architecture](../architecture.md) into a Cargo library with a testable runtime. Scripted peers and sanitized wire fixtures exercise the same runtime that later adapters will use.

Implementation steps record the source layout and API at the time of this milestone. For the current modules and public contract, see [Software architecture](../architecture.md). For renamed APIs and selector changes, see [P1-M13](milestone-13-refactoring-architecture.md).

## Implementation sequence

1. **Crate and public surface.** Start with a single library crate. Define the [public contract](../architecture.md#public-contract) with typed provider options and opaque native handles. Keep wire types, adapter injection, and scripted responses private. Use typed errors for work the scaffold cannot dispatch and keep readiness reports scoped to observed stages. Inject optional-capability evidence in tests only. Follow repository approval and license rules for the [dependency candidates](milestone-02-architecture-architecture.md#dependency-candidates) and record resolved versions, features, and license evidence when adopting them.
2. **Preparation and identity.** Resolve an immutable profile snapshot before admission. Validate provider options, limits, and capability evidence in the scope of the requested model. Apply the typed Codex home selection to probe and worker child environments. Bind readiness reuse, worker reuse, and native session handles to resolved scope. Serialize mutations across handles that identify the same native session within that scope.
3. **Supervision and delivery.** Have the private adapter boundary accept prepared work and supply dispatch, progress, and terminal evidence. Keep admission, deadlines, cancellation reconciliation, cleanup coordination, and final outcome publication in the runtime. Separate the provisional queue from final outcomes. Bound it by count and bytes, coalesce only adjacent text (P1-M4 [adds adjacent progress](milestone-04-ollama-architecture.md#frame-mapping)), and detach provisional delivery on overflow or reader drop. Apply wire and result limits independently of provisional delivery. Capture sanitized timing, wait stages, and outcomes in the common runtime. See the [request lifecycle](../architecture.md#request-lifecycle).
4. **Offline verification.** Use scripted adapters and a controlled clock to exercise the public request, operation, readiness, and session paths. Replay split records against bounded framing primitives and use fixture-level mappings for provider-specific correlation and terminal evidence. Use fake children to exercise environment isolation, stderr limits, and cleanup. The [fixture inventory](evidence/offline-fixtures.md#p1-m3-cases) defines the expected outcomes.

## Handoff to P1-M4

Register native chat through the private `Connector` and `Exchange` interfaces in [connector contract](../../src/connector.rs). `Connector::check` supplies readiness and scoped evidence, and `Connector::open` prepares an exchange for the resolved profile and request. The runtime supervises dispatch, provisional events, terminal classification, and cleanup. Admission reserves active capacity across all applicable limits together and counts any work waiting for capacity against its profile queue. Active limits include one mutation per native session and per-client ceilings of 32 workers overall and eight exchanges per HTTP origin. P1-M4 introduces the production HTTP client and maps native chat NDJSON onto this boundary for all requests (see the [P1-M4 plan](milestone-04-ollama-architecture.md)).

Reuse the bounded readers in [transport](../../src/transport) and the contract cases for split records, missing terminals, and errors after HTTP success in the [offline fixture inventory](evidence/offline-fixtures.md#p1-m3-cases). Return framing, I/O, and exit-check failures as diagnostics from `Exchange::next`. Reserve clean EOF for an exchange whose transport checks passed. Map provider-declared errors to correlated terminal records. Use the [Ollama evidence](evidence/ollama.md) and [capability matrix](evidence/README.md) to scope optional features.

## Scaffold dependencies

The exact versions are in [Cargo.lock](../../Cargo.lock), with direct feature selection in [Cargo.toml](../../Cargo.toml). The resolved metadata lists license expressions for every package and an Apache-2.0-compatible option for each dependency.

| Dependency | Scaffold use | Upstream license |
|---|---|---|
| `tokio` | Async tasks, synchronization, process I/O, monotonic timers, and a paused clock for tests. | MIT |
| `serde_json` | JSON framing and schema values. | MIT or Apache-2.0 |
| `jsonschema` | Local validation with default features disabled to exclude external reference retrieval. | MIT |
| `tracing` | Sanitized structured operation diagnostics. | MIT |
| `libc` | Graceful and forced shutdown of an isolated Unix child process group. | MIT or Apache-2.0 |
