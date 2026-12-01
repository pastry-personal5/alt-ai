# Connector architecture plan

Status: Active

Record P1-M2's transport choices, dependency candidates, and verification handoff for 1.0.0. The shared library contract is specified in the [software architecture](../architecture.md).

## Decision rules

- A provider capability is **verified** only when a passing live check records the provider, transport, version, model (when applicable), profile, and workspace. Deterministic fixtures verify library behavior against the recorded contract. Advertised or protocol-declared capabilities remain `unknown` until exercised.
- A provider failure after request acceptance is not a successful cancellation. Preserve the terminal state as `cancelled`, `failed`, or `uncertain` according to the evidence available to the adapter.
- Unknown additive fields and events are tolerated; missing or contradictory request IDs, terminal status, or required output fields are protocol failures.
- Version eligibility is a routing policy, not compatibility proof. The installed current major and later releases may be probed, but each supported transport and capability must retain version-pinned evidence, except for [Qwen and Claude tool limits](../architecture.md#execution-and-data-boundaries).
- Dependency candidates are listed below with their intended responsibilities and license requirements. Adoption requires license evidence and an update to the lockfile and affected documentation.

## Public API and module responsibilities

The implementation-facing contract is intentionally provider-neutral:

| Rust surface | Behavior |
|---|---|
| `Connector::check(&Profile)` | Returns version, readiness, transport, and capability evidence scoped to the profile. |
| `Connector::run_once(Profile, Request)` | Returns an `Operation` with ordered provisional events and one idempotent final outcome. |
| `Operation::events()` | Gives the caller one bounded provisional stream. Overflow ends provisional delivery and appears in the final diagnostics. |
| `Operation::cancel()` | Requests cancellation and waits for reconciliation. Removal before dispatch is `cancelled`. After dispatch, local abort may leave an `uncertain` outcome. |
| `Operation::result()` | Idempotently returns the final outcome and provenance after terminal reconciliation. |
| `Session::send(Request)` | Serializes turns within a caller-owned session and preserves the provider-bound session handle. |
| `Connector::resume_session(Profile, SessionHandle)` | Reopens only when provider, transport, resolved profile scope, and native reference match. |

`Request` contains common content, an output mode, cancellation/cleanup deadlines, and typed provider options. Capability failures are returned before dispatch when locally knowable. `Profile` owns executable/endpoint selection, permissions, credential references, and revision identity; callers own message history. Operation IDs are opaque and operation-scoped. Session handles are opaque and persistable only when the provider record and workspace policy explicitly allow it.

| Area | Design to specify |
|------|-------------------|
| Requests and profiles | Use common request types with typed provider options. Bind requests to a caller-selected profile revision. Validate input and capability requirements internally before dispatch. Defer a public request preview API. Use connector profiles for CLI tool permissions. |
| Async operations | Provide one-shot text and ordered streaming on all four connectors. Define an async operation handle with provisional events, explicit cancellation, and access to one final outcome. |
| Sessions and capabilities | Expose structured output, image input, and native session continuation where verified. Distinguish provider schema enforcement from local validation. Callers own message history. Bind native session references to provider, transport, and resolved profile scope. Serialize mutations within a session. A fresh start creates a new conversation. Expose compaction only with evidence of completion. |
| Runtime and supervision | Bound provisional events by count and bytes per operation. Allow [adjacent events of the same type](../architecture.md#operation-handle) to coalesce, preserving order and text content. Signal overflow explicitly and keep cancellation and terminal outcome retrieval independent of the provisional queue. Define reader-drop behavior, cleanup deadlines, and process or HTTP supervision. |
| Results and diagnostics | Distinguish rejection, refusal, incomplete output, cancellation, and uncertain provider state. Return a connector operation ID, profile revision, requested and reported model where available, and scoped provider IDs. Log connector timings, observed waits, and outcomes without prompt content or credentials. Surface rate limits and leave retry scheduling to callers. |
| Provider adapters | Own wire framing, configuration mapping, capability evidence, terminal interpretation, and transport-specific cancellation. Keep provider-native payloads inside the adapters except for typed options and bounded diagnostic details. |

The [caller-supplied configuration contract](../architecture.md#caller-supplied-configuration) specifies Codex home selection and precedence. The profile layer validates and resolves the home, captures the launch settings, and includes the selection in profile scope. The Codex adapter maps that snapshot into the child environment for readiness probes and App Server. Use the same snapshot for session identity checks before issuing a resume request.

The [request lifecycle](../architecture.md#request-lifecycle) covers validation, adapter selection, dispatch, stream decoding, and terminal reconciliation. The table below pins the adapter-specific acceptance and terminal boundaries to the selected routes. See also the [failure research](../research/connector-error-handling-research.md) and [security research](../research/connector-security-research.md).

The [public contract](../architecture.md#public-contract) defines operation ownership, the single provisional consumer, idempotent result retrieval, cancellation and cleanup deadlines, overflow behavior, and persistence rules. The handoff records acceptance tests for these decisions.

## Selected transports

Use one transport per CLI provider. The [live evidence matrix](evidence/README.md) records baseline outcomes and enabled optional capabilities.

| Provider | Selected transport | Adapter responsibilities |
|----------|--------------------|---------------------|
| Qwen Code | ACP over stdio | Correlate prompts, updates, and terminal stop reasons. Verify cancellation, explicit session load, and compaction through correlated protocol records. |
| Claude Code | Print-mode stream JSON | Decode provisional deltas, reconcile the terminal result and process exit, and support supervised interruption, explicit resume, and schema output. |
| Codex | App Server over stdio | Apply the profile's Codex home at launch. Correlate thread and turn IDs for results, interruption, and compaction. Support explicit thread resume, schema output, and image input. |
| Ollama | Native HTTP chat with NDJSON | Interpret terminal frames and errors after HTTP success, stop local delivery on abort, and send caller-owned history. The reference endpoint rejected schema and image probes. |

For each route, document request framing, cleanup, and capability evidence for the tested version and model. Keep optional capabilities disabled where evidence is missing. Use the [compatibility research](../research/connector-compatibility-research.md) for CLI version eligibility and verification scope.

| Route | Dispatch and progress evidence | Terminal reconciliation |
|---|---|---|
| Qwen ACP | Send a newline-delimited JSON-RPC `session/prompt`. A scoped `session/update` establishes progress. | Correlate the response ID with the active prompt and validate its stop reason. Send `session/cancel` for the active session and await the prompt response. Request write or notification delivery alone cannot confirm cancellation. |
| Claude print mode | Decode newline-delimited JSON. The init record identifies the session and model. Assistant activity establishes prompt progress. | Match the result to the invocation and session, then reconcile with process exit. A supervised interrupt with `aborted_streaming` confirms interruption. Missing terminal evidence after the interrupt leaves an accepted turn uncertain. |
| Codex App Server | Use newline-delimited JSON-RPC over stdio. A successful `turn/start` response identifies the accepted turn. | Match deltas and `turn/completed` by thread and turn. Send `turn/interrupt` with both IDs and wait for the correlated terminal status. |
| Ollama native chat | Successful HTTP status opens the response body. Scoped output establishes generation progress. All requests use NDJSON (see the [P1-M4 decision](milestone-04-ollama-architecture.md#approaches)). | Require a qualifying `done: true` reply, interpret the stop reason, and preserve error frames after HTTP success. Client abort without a provider terminal leaves provider state uncertain. |

## Dependency candidates

| Candidate | Features and tradeoff | Upstream license |
|---|---|---|
| `tokio` | `rt`, `process`, `io-util`, `sync`, and `time` for supervised children, framing, channels, and deadlines. Use `test-util` in tests for a controlled clock. This adds a Tokio runtime requirement for operations. | MIT ([manifest](https://github.com/tokio-rs/tokio/blob/master/tokio/Cargo.toml)) |
| `serde`, `serde_json` | `serde/derive` for typed wire records and `serde_json` with its standard features for messages and dynamic schemas. Keep dynamic values at protocol and schema boundaries. | MIT or Apache-2.0 ([serde](https://github.com/serde-rs/serde/blob/master/serde/Cargo.toml), [serde_json](https://github.com/serde-rs/json/blob/master/Cargo.toml)) |
| `thiserror` | Standard features for typed public errors. Derives reduce repetitive error implementations at the cost of an additional procedural macro. | MIT or Apache-2.0 ([manifest](https://github.com/dtolnay/thiserror/blob/master/Cargo.toml)) |
| `reqwest` | `json` and `stream` with defaults disabled for native Ollama. TLS is [deferred until after 1.0.0](../product-scope.md#decided--ask-before-changing). P1-M4 uses [neither optional feature](milestone-04-ollama-architecture.md#affected-code). Explicit redirect and proxy policy keeps the destination under profile control. The HTTP client adds dependencies but gives bounded incremental reads and connection reuse. | MIT or Apache-2.0 ([manifest](https://github.com/seanmonstar/reqwest/blob/master/Cargo.toml)) |
| `jsonschema` | Disable defaults and avoid file and HTTP reference resolution. Compile and reuse validators within limits. Local validation adds work even for providers that enforce a subset of JSON Schema. | MIT ([features and license](https://github.com/Stranger6667/jsonschema#cargo-features)) |
| `tracing` | Standard features for timing spans and sanitized outcome events consumed by the application's subscriber. Keep subscriber setup in the application. | MIT ([upstream project](https://github.com/tokio-rs/tracing#license)) |

The direct licenses are compatible with Apache-2.0. Review the resolved transitive licenses, exact versions, and features with the lockfile when adopting these candidates.

## Prior art: BU Ollama adapter

The existing `buddi-ollama` adapter at `~/work/bu/crates/buddi-ollama/src` provides useful local precedent without defining this package's public API. Its wire layer builds `/api/chat` bodies with model, caller-owned messages, image inputs, `think`, `keep_alive`, context, prediction, and temperature settings. It requires `done: true`, rejects provider error envelopes, records `eval_count`, distinguishes remote execution, and validates structured content rather than accepting arbitrary text. Its runtime uses separate connect and total deadlines, caps response bytes, maps missing-model responses explicitly, logs status/elapsed time/counts without prompt or model text, and uses deterministic stub tests plus an ignored local live test.

These patterns carry forward as requirements: bounded body reads, explicit terminal validation, model provenance, image payload typing, separate connection/operation deadlines, sanitized diagnostics, and deterministic HTTP fixtures. The new async connector should replace the adapter's worker/sink and synchronous `ureq` boundary with the common operation handle and streaming contract; application-specific caption YAML, roleplays, and photo-describer callbacks remain out of scope.

## Evidence and handoff

- **Offline.** Use sanitized fixtures or disposable probes for split records, unknown events, missing terminals, and schema failures. Exercise overflow while another session progresses, cancellation races, profile and workspace mismatches, and bounded cleanup. Confirm diagnostic output omits synthetic content and credential markers.
- **Live.** On the reference Mac, use synthetic input, isolated workspaces, and authorized profiles or endpoints. Run a one-shot text request, streamed completion, and cancellation on every route. Record whether the provider confirmed cancellation or only local delivery stopped. For each claimed optional capability, check schema output against a known schema, images against a visible synthetic fact, native resume across a restart, or compaction against its qualifying terminal signal, as applicable.
- **Handoff.** Record exact CLI or server versions, the model, observed behavior, and sanitized evidence. Use the record to define the next implementation increment's fixtures and acceptance tests. Keep unsupported capabilities disabled while required live evidence is blocked.

Store the reviewable evidence as a small index under the evidence directory (one record per provider plus an offline-fixture index). Each record should include the command or endpoint, effective profile revision, workspace class, version, model, expected invariant, observed terminal state, and a sanitized trace or fixture reference. Never store credentials, raw prompts, model output, or provider home contents. The implementation handoff must link to this index and list the fixture names, acceptance-test names, and any explicitly unsupported capability.

The [evidence index](evidence/README.md) records the release capability scope. Use the [fixture and acceptance inventory](evidence/offline-fixtures.md) for P1-M3 scaffolding.

## Downstream migration

Use the [product scope](../product-scope.md#decided--ask-before-changing) to guide adoption after implementation. Keep application migration requirements out of the public API design.
