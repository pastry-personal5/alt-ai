# Connector architecture plan

Status: Active

Specify the shared API and transport behavior that each adapter must verify for 1.0.0. This document is the design baseline; it does not authorize connector implementation beyond the contracts described here.

## Decision rules

- A capability is **verified** only when the exact provider, transport, version, model (when applicable), profile, and workspace are recorded with a passing live or deterministic fixture test. Advertised or protocol-declared capabilities remain `unknown` until exercised.
- A provider failure after request acceptance is not a successful cancellation. Preserve the terminal state as `cancelled`, `failed`, or `uncertain` according to the evidence available to the adapter.
- Unknown additive fields and events are tolerated; missing or contradictory request IDs, terminal status, or required output fields are protocol failures.
- Version eligibility is a routing policy, not compatibility proof. The installed current major and later releases may be probed, but each supported transport and capability must retain version-pinned evidence.
- Dependency candidates are listed below with their intended responsibilities and license requirements. Adoption requires license evidence and an update to the lockfile and affected documentation.

## Public API and module responsibilities

The implementation-facing contract is intentionally provider-neutral:

| Rust surface | Behavior |
|---|---|
| `Connector::check(&Profile)` | Returns version, readiness, transport, and capability evidence scoped to the profile. |
| `Connector::run_once(Profile, Request)` | Returns an `Operation` with ordered provisional events and one idempotent final outcome. |
| `Operation::events()` | Creates the single consumer of bounded provisional events; overflow is an explicit terminal-adjacent diagnostic. |
| `Operation::cancel()` | Requests transport cancellation and waits for reconciliation; local-only abort is `uncertain`. |
| `Operation::result()` | Idempotently returns the final outcome and provenance after terminal reconciliation. |
| `Session::send(Request)` | Serializes turns within a caller-owned session and preserves the provider-bound session handle. |
| `Session::resume(SessionHandle)` | Reopens only when provider, transport, profile revision, workspace, and native reference match. |

`Request` contains common content, an output mode, cancellation/cleanup deadlines, and typed provider options. Capability failures are returned before dispatch when locally knowable. `Profile` owns executable/endpoint selection, permissions, credential references, and revision identity; callers own message history. Operation IDs are opaque and operation-scoped. Session handles are opaque and persistable only when the provider record and workspace policy explicitly allow it.

| Area | Design to specify |
|------|-------------------|
| Requests and profiles | Use common request types with typed provider options. Bind requests to a caller-selected profile revision. Validate input and capability requirements internally before dispatch. Defer a public request preview API. Use connector profiles for CLI tool permissions. |
| Async operations | Provide one-shot text and ordered streaming on all four connectors. Define an async operation handle with provisional events, explicit cancellation, and access to one final outcome. |
| Sessions and capabilities | Expose structured output, image input, and native session continuation where verified. Distinguish provider schema enforcement from local validation. Callers own message history. Bind native session references to provider, transport, profile revision, and workspace. Serialize mutations within a session. A fresh start creates a new conversation. Expose compaction only with evidence of completion. |
| Runtime and supervision | Bound provisional events by count and bytes per operation. Allow adjacent text deltas to coalesce while preserving their order and content. Signal overflow explicitly and keep cancellation and terminal outcome retrieval independent of the provisional queue. Define reader-drop behavior, cleanup deadlines, and process or HTTP supervision. |
| Results and diagnostics | Distinguish rejection, refusal, incomplete output, cancellation, and uncertain provider state. Return a connector operation ID, profile revision, requested and reported model where available, and scoped provider IDs. Log connector timings, observed waits, and outcomes without prompt content or credentials. Surface rate limits and leave retry scheduling to callers. |
| Provider adapters | Own wire framing, configuration mapping, capability evidence, terminal interpretation, and transport-specific cancellation. Keep provider-native payloads inside the adapters except for typed options and bounded diagnostic details. |

Specify how requests move through validation, adapter selection, dispatch, stream decoding, and terminal reconciliation. Document the point where each adapter can confirm acceptance, completion, and cancellation. See the [failure research](../research/connector-error-handling-research.md), [security research](../research/connector-security-research.md), and [additional feature research](../research/additional-connector-feature-research.md).

The public contract must also define: whether an operation handle is single-consumer or clonable; whether final-result retrieval is idempotent; which cancellation and cleanup deadlines are configurable; how backpressure and queue overflow are reported; and which identifiers are opaque, stable only for an operation, or safe to persist. These choices belong in the downstream acceptance tests.

## Transport candidates

Use one transport per CLI provider. Resolve any candidate that fails the common text and streaming contract before adopting it.

| Provider | Starting transport | Evidence to capture |
|----------|--------------------|---------------------|
| Qwen Code | ACP over stdio | Prompt and update correlation, terminal stop reason, cancel confirmation, explicit session load, and compaction marker. Verify structured output and media on ACP before claiming them. |
| Claude Code | Print-mode stream JSON | Provisional deltas, terminal result and exit status, supervised process cancellation, explicit resume, and schema output. Verify image input and compaction on this route before claiming them. |
| Codex | App Server over stdio | Thread and turn correlation, terminal status, interrupt confirmation, explicit thread resume, schema output, image input, and compaction completion. |
| Ollama | Native HTTP chat with NDJSON | Terminal frame, errors after HTTP success, local abort behavior, caller-supplied history, schema output, and model-specific image input. |

For each route, document request framing, cleanup, and capability evidence for the tested version and model. Keep optional capabilities disabled where evidence is missing. Use the [compatibility research](../research/connector-compatibility-research.md) for CLI version eligibility and verification scope.

## Dependency candidates

The first implementation may use Tokio for async process and HTTP supervision, `serde` and `serde_json` for typed protocol records, `thiserror` for public error enums, `reqwest` for Ollama HTTP, and `tracing` for timing/outcome diagnostics. These projects are Apache-2.0 or MIT/Apache-2.0 dual licensed and compatible with this package's Apache-2.0 license. Dependency versions and feature flags remain an implementation decision and must be captured in the lockfile and validation record when adopted.

## Prior art: BU Ollama adapter

The existing `buddi-ollama` adapter at `~/work/bu/crates/buddi-ollama/src` provides useful local precedent without defining this package's public API. Its wire layer builds `/api/chat` bodies with model, caller-owned messages, image inputs, `think`, `keep_alive`, context, prediction, and temperature settings. It requires `done: true`, rejects provider error envelopes, records `eval_count`, distinguishes remote execution, and validates structured content rather than accepting arbitrary text. Its runtime uses separate connect and total deadlines, caps response bytes, maps missing-model responses explicitly, logs status/elapsed time/counts without prompt or model text, and uses deterministic stub tests plus an ignored local live test.

These patterns carry forward as requirements: bounded body reads, explicit terminal validation, model provenance, image payload typing, separate connection/operation deadlines, sanitized diagnostics, and deterministic HTTP fixtures. The new async connector should replace the adapter's worker/sink and synchronous `ureq` boundary with the common operation handle and streaming contract; application-specific caption YAML, roleplays, and photo-describer callbacks remain out of scope.

## Evidence and handoff

- **Offline.** Use sanitized fixtures or disposable probes for split records, unknown events, missing terminals, and schema failures. Exercise overflow while another session progresses, cancellation races, profile and workspace mismatches, and bounded cleanup. Confirm diagnostic output omits synthetic content and credential markers.
- **Live.** On the reference Mac, use synthetic input, isolated workspaces, and authorized profiles or endpoints. Run a one-shot text request, streamed completion, and cancellation on every route. Record whether the provider confirmed cancellation or only local delivery stopped. For each claimed optional capability, check schema output against a known schema, images against a visible synthetic fact, native resume across a restart, or compaction against its qualifying terminal signal, as applicable.
- **Handoff.** Record exact CLI or server versions, the model, observed behavior, and sanitized evidence. Use the record to define the next implementation increment's fixtures and acceptance tests. Keep unsupported capabilities disabled while required live evidence is blocked.

Store the reviewable evidence as a small index under the evidence directory (one record per provider plus an offline-fixture index). Each record should include the command or endpoint, effective profile revision, workspace class, version, model, expected invariant, observed terminal state, and a sanitized trace or fixture reference. Never store credentials, raw prompts, model output, or provider home contents. The implementation handoff must link to this index and list the fixture names, acceptance-test names, and any explicitly unsupported capability.

## Downstream migration

Use the [product scope](../product-scope.md#decided--ask-before-changing) to guide adoption after implementation. Keep application migration requirements out of the public API design.
