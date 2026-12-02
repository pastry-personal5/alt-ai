# Feature brainstorm

Status: Archived

Explore what a Rust application should be able to delegate to `alt-ai`. The suggested priorities below start with the [CLI connector research](../phase-1/milestone-01-research-findings.md) and extend to other ways applications might communicate with AI endpoints.

The [operational research](connector-operational-research.md) compares profiles, readiness, limits, and offline tests across both connector families. The [token and context study](token-and-context-research.md) compares context controls and measurements.

The [model discovery, attachments, and batching study](model-discovery-attachments-and-batching.md) covers the capabilities that models advertise, how each transport accepts media, and how to queue independent requests.

The [additional connector feature research](additional-connector-feature-research.md) examines stream delivery, request preparation, result metadata, evaluation, and optional endpoint operations.

## AI connector feature scope

| Connector family | First-version connectors | Research |
|------------------|--------------------|----------|
| CLI-based connectors | Qwen Code, Claude Code, Codex | [CLI runtime and lifecycle](cli-connector-runtime-research.md) |
| API-based connectors | Ollama | [Local HTTP API interfaces](api-connector-research.md) |

LM Studio is deferred. See [product scope](../product-scope.md) for the release target.

## First release candidates

| Feature | What the application gains | Tradeoff to resolve |
|---------|----------------------------|---------------------|
| **Connector profiles and preflight** | Name a provider, executable, workspace, model, and configuration home. Check CLI version, available capabilities, and observable auth status before starting work. | Local readiness and endpoint readiness require different checks. A live check can consume quota. |
| **One-shot requests** | Submit a prompt and receive text or schema-constrained output with one terminal result. Useful for extraction, classification, and generation. | Providers differ in schema support. The result needs to distinguish provider enforcement from successful local validation. |
| **Streaming turns** | Display text as it arrives and receive ordered completion, cancellation, and error events. | Transport events vary in granularity. A consumer needs to know which output is provisional and which is final. |
| **Session and context controls** | Continue by explicit session ID, compact an idle session, and clear by starting fresh. | Capabilities differ by transport. A timeout after a state change may leave the session outcome unknown. |
| **Multiple isolated sessions** | Keep independent conversations open, run turns concurrently where supported, and cancel one without disturbing another. | Share a worker only where the wire protocol can address and isolate sessions. Bound workers and in-flight turns per profile. |
| **Token and context budgets** | Track usage, keep history manageable, and reduce prompt or tool overhead. | Providers report different measures. A meaningful comparison distinguishes context occupancy, usage, and cache hits. |
| **Execution limits and diagnostics** | Cancel requests, cap runtime and output, and distinguish missing CLIs, auth failures, rate limits, invalid output, and context limits. | Keep actionable provider details while avoiding credential or transcript leakage in diagnostics. |
| **Performance metrics logging** | Measure total latency, time to first text, and waits during queueing, startup, streaming, and cleanup. | Keep measured connector time separate from optional provider-reported timing. [Measurement scope](connector-operational-research.md#performance-metrics-and-delay-logging) |
| **Mock connector and replay fixtures** | Run consuming applications and regression tests with deterministic stream transcripts, cancellation, and failures. | Fixtures need representative version coverage and sanitization. A public mock API adds a compatibility surface. |

## Features to explore next

| Feature | Example use | Main design question |
|---------|-------------|----------------------|
| **Capability and model discovery** | Offer only the response formats, input types, tools, and models available to a profile. | Which capabilities come from a live probe, a versioned compatibility table, or caller configuration? |
| **Usage and context telemetry** | Show reported tokens, context occupancy, and compaction events. | How should the API represent missing or estimated usage and CLI subscription requests with no per-call price? |
| **Caller-provided attachments** | Pass an image or a text document with a request. | Which adapters accept inline data, references, or file paths, and who controls file access and size? |
| **Transcript and state inspection** | Retrieve a paginated session transcript, show current state, or export a history for debugging. | How much history does the provider preserve, and who owns retention and redaction? |
| **Tool and approval events** | A host receives a permission request and presents it to the user or declines it. | How can adapters preserve permission semantics and restrict which workspace paths or tools are available? |
| **Concurrency and batch requests** | Run independent extraction jobs with bounded parallelism and cancel each job separately. | Should admission and scheduling live in the library or in the host application? |
| **Opt-in retry and provider selection** | Try another healthy provider when a stateless request fails. Provider-directed rate-limit delays are deferred beyond 1.0.0. | Which errors are safe to retry, and how does the caller consent to sending input to another provider? |
| **Session branching and explicit handoff** | Explore a different approach from an existing session or start on another provider with a caller-approved summary. | Each provider owns its native history and IDs. What portable context can a caller inspect and transfer deliberately? |

## Additional feature candidates

| Feature | Example use | Main design question |
|---------|-------------|----------------------|
| **Bounded stream delivery** | A desktop client pauses rendering while a shared worker keeps serving other sessions. | Which events can coalesce, and how does the caller recover the terminal result after a delivery overflow? |
| **Request preview and strict requirements** | An extraction job checks its intended route and schema enforcement before dispatch. | Which settings can the connector establish before sending, and which can it only observe afterward? |
| **Result provenance** | A caller connects a saved result to its model, profile revision, and provider run during an upgrade investigation. | Which identifiers and settings are safe to return or log, and which are actually observable? |
| **Application evaluation runner** | Compare an extraction workflow across CLI upgrades using synthetic samples and exact checks. | What does a connector report, and what should the application measure with its own dataset and rubric? |
| **Ollama residency inspection and warmup** | Check whether a model is loaded before an interactive session, then measure the effect of preloading it. | Who controls memory residency when several applications share the daemon? |
| **Text embeddings** | Index local notes for semantic search using Ollama. | What identity, vector shape, and truncation guarantees can consumers rely on? |
| **Exact response reuse** | Reuse a previously validated classification for the same source and configuration. | Can the caller establish input equivalence, freshness, ownership, and the absence of side effects? |

## Suggested sequence

1. Prove two normal entry points across Qwen Code, Claude Code, and Codex. Run one structured extraction and hold one resumable conversation with streaming, cancellation, and a fresh-start operation. Expose confirmed compaction as a capability.
2. Give applications a small set of result and failure types, with provider diagnostics available when the common fields are insufficient. Use offline fixtures to exercise those contracts.
3. Use Ollama to exercise the shared request, streaming, and result interface with client-owned HTTP history.
4. Consider routing, batch scheduling, transcript storage, and tool mediation when an application needs them and ownership is clear.

## Questions for P1-M1

- Which first consumer should shape the interface, a chat application, a structured extraction pipeline, or an application that needs both?
- Who owns session persistence and transcripts, the provider and host application or a library-managed store?
- Should the first release support CLI agent tools under a host approval policy, or primarily serve supervised text and structured-output requests?
- How much provider-specific behavior should appear in the public API alongside the common request and event types?
