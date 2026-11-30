# Software architecture

Status: Active

This document is the consolidated architecture baseline for `alt-ai` 1.0.0. It turns the [product scope](product-scope.md), [P1-M1 findings](phase-1/milestone-01-research-findings.md), connector research, and [P1-M2 architecture plan](phase-1/milestone-02-architecture-architecture.md) into implementation boundaries and testable contracts. It describes the library architecture; application-specific prompts, roleplays, captioning, and migration work remain outside the package.

## Architectural goals

`alt-ai` provides one asynchronous contract over Qwen Code, Claude Code, Codex, and Ollama while preserving the important differences between their transports. The design optimizes for:

- a small provider-neutral public API with typed options and typed outcomes;
- explicit evidence before advertising a capability;
- bounded memory, time, process, and response resources;
- cancellation and failure states that do not claim more than the transport proves;
- caller ownership of message history, with native provider sessions available where verified;
- isolated connector profiles and workspaces with least-privilege tool policies;
- deterministic offline tests supplemented by version- and model-pinned live evidence.

The package does not hide provider behavior behind a lowest-common-denominator result. It normalizes the common lifecycle and preserves scoped provenance, usage, diagnostics, and uncertainty.

## System shape

```text
caller
  |
  v
public API ── validation/capability gate ── profile registry
  |                                             |
  v                                             v
operation/session supervisor                readiness evidence
  |
  +── event/result channels
  +── deadlines, limits, cancellation, cleanup
  +── metrics and sanitized diagnostics
  |
  +── Qwen adapter   ── ACP or verified headless route ── supervised CLI
  +── Claude adapter ── stream-json/headless             ── supervised CLI
  +── Codex adapter  ── app-server or exec               ── supervised CLI
  +── Ollama adapter ── native HTTP chat + NDJSON        ── HTTP endpoint
```

The core owns lifecycle semantics, admission, limits, identity checks, and public types. An adapter owns provider framing, argument/body construction, protocol decoding, provider-specific capability evidence, terminal interpretation, and transport cancellation. Provider-native payloads do not cross the public boundary except through typed options, provenance, usage, and bounded diagnostic details.

## Module responsibilities

The implementation should keep these responsibilities separable even if the first scaffold uses fewer files:

| Module | Responsibility |
|---|---|
| `api` | Public request, profile, session, operation, event, result, capability, usage, and error types. Public APIs carry rustdoc and avoid provider wire types. |
| `profile` | Resolve and snapshot executable/endpoint, workspace, provider configuration, credential reference, permissions, limits, and revision identity. Never serialize secret values. |
| `capability` | Represent scoped evidence and freshness for readiness, model, transport, structured output, images, sessions, compaction, and cancellation. Unknown is distinct from unsupported. |
| `runtime` | Validate requests, enforce admission and resource limits, serialize session mutations, create operation IDs, supervise tasks/processes, and reconcile terminal state. |
| `stream` | Deliver one bounded provisional event consumer, coalesce adjacent text deltas when safe, signal overflow, and keep final-result retrieval independent of the event queue. |
| `session` | Bind opaque native handles to provider, transport, profile revision, workspace, and persistence policy. Implement resume, clear, compact, and per-session serialization. |
| `adapters::{qwen,claude,codex,ollama}` | Translate typed requests to the selected transport, decode frames, map provider status, and expose only verified capabilities. |
| `transport` | Process/stdio supervision and HTTP request/response limits, deadlines, cancellation, and cleanup primitives. |
| `diagnostics` | Structured timing, wait-stage, outcome, and bounded error records. Exclude prompts, model output, credentials, raw bodies, and private workspace data. |
| `test_support` | Fake CLI/peer, recorded sanitized fixtures, controlled clocks, and contract-test helpers. Not part of the production API. |

## Public contract

The following is the behavioral contract rather than a required final spelling of every Rust type:

```rust
trait Connector {
    async fn check(&self, profile: &Profile) -> CheckReport;
    async fn run_once(&self, profile: Profile, request: Request) -> Result<Operation, Error>;
    async fn start_session(&self, profile: Profile, options: SessionOptions)
        -> Result<Session, Error>;
}

impl Operation {
    fn events(&self) -> EventStream;       // one consumer, bounded provisional events
    async fn cancel(&self) -> CancelReport; // transport reconciliation, not local abort only
    async fn result(&self) -> Result<Outcome, Error>; // idempotent after reconciliation
}

impl Session {
    async fn send(&self, request: Request) -> Result<Operation, Error>;
    async fn resume(connector: &Connector, handle: SessionHandle)
        -> Result<Self, Error>;
    async fn compact(&self, options: CompactOptions) -> Result<CompactOutcome, Error>;
    async fn clear(&self) -> Result<Self, Error>;
}
```

Required semantics:

- `Request` contains common content, output mode, typed provider options, limits, and cancellation/cleanup deadlines. It does not select an arbitrary executable, endpoint, credential, workspace, or permission policy.
- `Profile` is caller-selected and revisioned. A request is bound to the selected revision before dispatch. Profile changes cannot silently reuse a worker or native session.
- `Operation` has one final outcome. Provisional events are ordered, bounded by count and bytes, and may be coalesced only for adjacent text without changing content or order. Overflow is an explicit diagnostic; it cannot prevent final-result retrieval.
- `events()` is single-consumer unless a later implementation adds a documented broadcast mode. Final result retrieval is idempotent and independent of whether the event consumer is slow or dropped.
- `cancel()` requests transport cancellation and waits for reconciliation. A local task abort or HTTP body drop alone yields `uncertain` when provider completion cannot be established.
- Session mutations are serialized. `resume` requires matching provider, transport, profile revision, workspace, and native reference. A fresh `clear` creates a replacement handle only after creation succeeds and leaves the previous handle subject to its persistence policy.
- Callers own message history. Native continuation is an optimization and capability, not a reason to make the library's transcript authoritative.

### Outcomes and provenance

The final outcome must distinguish at least `completed`, `rejected`, `refused`, `incomplete`, `cancelled`, `failed`, and `uncertain`. A provider error after request acceptance is not successful cancellation. Missing or contradictory terminal records, an early EOF, or an unresolved accepted state become protocol failure or uncertainty according to available evidence.

Every outcome carries an operation ID, provider and transport, profile revision, requested model, reported/effective model when available, scoped provider IDs, terminal status, and sanitized diagnostics. `Usage` and `ContextSnapshot` remain separate because providers report different scopes and estimates. Unknown fields stay unknown rather than being inferred from another provider's accounting.

## Request lifecycle

1. The caller selects a profile and supplies a request. The profile snapshot captures endpoint or executable, workspace, provider state directory, credential reference, permission policy, limits, and revision.
2. The core validates content, output mode, provider options, limits, and locally known capability requirements. Invalid requests fail before dispatch.
3. Admission applies queue, active-worker, per-endpoint, per-profile, and one-mutating-operation-per-session limits. Queued cancellation never dispatches.
4. The adapter performs the scoped preflight or handshake needed for the selected transport. Readiness is reported by stage: local configuration, compatibility, authentication, model, and inference. Each stage can be pass, fail, unknown, or not applicable.
5. The supervisor dispatches the request, records the acceptance boundary when observable, decodes provisional frames, and publishes bounded events.
6. The adapter validates the terminal protocol record, process exit or HTTP response behavior, schema/output mode, and provider IDs. It reports completion only when the required terminal evidence is present.
7. Cancellation, timeout, disconnect, overflow, or protocol failure enters reconciliation. The supervisor performs bounded cleanup, drains what is safe, and classifies the final state without retrying automatically.
8. The core returns the idempotent final outcome and structured timings. Rate-limit failures and provider retry hints are surfaced; retry scheduling belongs to the caller.

Limits are layered: admission, startup/connect, wall time, no-progress where meaningful, record/event bytes, total wire bytes, stderr tail, final-result bytes, and cleanup grace. Monotonic deadlines distinguish queue wait, startup, first output, running time, finalization, and cleanup. A provider token limit is reported separately from library byte and time enforcement.

## Profiles, sessions, and trust boundaries

A profile is a capability and security boundary, not just configuration convenience. CLI profiles control executable resolution, captured `PATH`, provider configuration directory, workspace, environment allowlist, persistence, tool permissions, and process limits. HTTP profiles control explicit origin/API flavor, model, credential source, redirects/proxy policy, and request/response limits. Workspace, provider state, and connector scratch space remain distinct.

The connector treats prompts, attachments, model output, and provider frames as untrusted data. It constructs commands and requests only from typed profile fields, scopes credentials to the selected origin, does not forward credentials across redirects, and never enables tools beyond the profile policy. Native sessions and continuation IDs are opaque and persistable only when the provider and workspace policy allow it. A session mismatch fails before resume.

Default diagnostics and metrics omit prompt text, model output, credentials, raw error bodies, account identifiers, and private paths. Fixtures replace IDs and paths with stable placeholders and contain no real user content.

## Adapter and transport mapping

| Provider | 1.0.0 route | Adapter obligations |
|---|---|---|
| Qwen Code | ACP over stdio, or a separately verified headless route | Correlate session/prompt/update messages, terminal stop, cancellation, session load, and compaction completion. Keep structured output and media disabled until exercised on the selected route. |
| Claude Code | Print-mode `stream-json` with supervised process | Decode init/session and result records, correlate provisional output, validate exit plus terminal status, support explicit resume, schema output, and verified interruption. |
| Codex | App Server over stdio; exec is a one-shot compatibility route | Correlate thread and turn IDs, item deltas, completion and interrupt status, resume threads, and validate schema/image/compaction evidence per route. |
| Ollama | Native `/api/chat` HTTP with NDJSON | Send caller-owned history, validate terminal `done` frame and post-HTTP errors, bound body reads, map local abort as uncertain unless server evidence exists, and verify model-specific images/schema. |

The supported CLI version policy targets the installed current major and later releases, but eligibility is not compatibility proof. Evidence is pinned to provider, version, transport, model where relevant, profile, workspace class, and invariant. An advertised or protocol-declared capability remains `unknown` until exercised.

## Capabilities and context

Capability checks are scoped to provider, version, transport, profile policy, workspace, and model. The first release may expose one-shot text and streaming everywhere while selectively exposing structured output, image input, native continuation, and compaction only with qualifying evidence. Provider schema enforcement is distinct from local validation.

`compact` is an idle-session mutation and requires a correlated completion signal, not merely an acknowledgement. `clear` starts a new conversation; it does not delete provider history. Automatic compaction is observable only when the adapter can identify its event. For client-owned HTTP history, deterministic pruning preserves current input, pinned facts, exact instructions, and paired tool calls before lossy summary; summaries carry covered ranges, provenance, and a context revision.

Usage records include unit, scope, model, and provenance. Context snapshots include capacity, occupancy when available, estimate quality, and policy outcome. No universal token conversion or cross-provider cost comparison is assumed.

## Observability and evidence

Each operation records sanitized structured measurements for validation, queue wait, startup/handshake or HTTP headers, first protocol event, first user-visible text, no-progress waits, terminal reconciliation, finalization, cleanup, and end-to-end outcome. Provider-reported timings and usage are labeled separately from library-observed durations.

The test/evidence strategy has three layers:

1. Recorded wire replays for split records, unknown additive events, malformed frames, missing/duplicate terminals, schema failures, post-HTTP errors, and version-pinned provider traces.
2. Scripted fake CLIs and HTTP peers for environment isolation, stderr flooding, byte/event overflow, slow consumers, deadlines, cancellation races, cleanup, and profile/workspace mismatch.
3. Application-facing contract tests for all public connectors: one terminal per operation, ordered events, idempotent results, queued cancellation, independent session progress, and explicit uncertain states.

Live smoke tests on the reference Mac remain the authority for current provider behavior. They use synthetic input, isolated workspaces, authorized profiles/endpoints, and sanitized records. No implementation should claim a capability merely because a fixture or documentation says the provider supports it.

## Dependency and implementation boundary

The planned dependency candidates are Tokio for async process/HTTP supervision, `serde` and `serde_json` for typed records, `thiserror` for public errors, `reqwest` for Ollama HTTP, and `tracing` for diagnostics. They are Apache-2.0 or MIT/Apache-2.0 dual licensed and compatible with the package license. Adoption requires separate approval, exact feature selection, lockfile evidence, and gate validation; this architecture document does not modify dependencies.

The next implementation increment should scaffold the public types, fake transports, profile identity, operation lifecycle, and fixture-driven contract tests before adding live provider behavior. Provider migrations and application-specific logic are later work.

## Explicit non-goals and open evidence

- LM Studio is deferred from 1.0.0.
- The connector does not schedule retries, own application transcripts, expose a public request-preview API, or delete provider history as part of `clear`.
- Embeddings, durable provider-hosted batch jobs, response reuse, and broad model discovery remain future capability work unless separately approved.
- Live one-shot, streaming, cancellation, and optional-capability verification for all four supported connectors is still open in P1-M2. Until those checks pass, affected capabilities remain unknown or disabled.

## Source documents

- [Product scope](product-scope.md)
- [P1-M1 research findings](phase-1/milestone-01-research-findings.md)
- [P1-M2 architecture plan](phase-1/milestone-02-architecture-architecture.md)
- [Connector operational research](research/connector-operational-research.md)
- [Connector security research](research/connector-security-research.md)
- [Connector error handling research](research/connector-error-handling-research.md)
- [Token and context research](research/token-and-context-research.md)
- [Model discovery, attachments, and batching](research/model-discovery-attachments-and-batching.md)
