# Software architecture

Status: Active

This document specifies the `alt-ai` 1.0.0 library contract and the boundaries between callers, the runtime, and provider adapters. The recorded smoke tests establish provider behavior on the reference Mac. The Rust library implements native Ollama chat and exercises the shared connector contract with deterministic fixtures. See the [Phase 1 plan](phase-1/phase-1.md) and [provider evidence](phase-1/evidence/README.md).

## Architectural goals

`alt-ai` provides one asynchronous contract over Qwen Code, Claude Code, Codex, and Ollama.

- A small provider-neutral public API with typed options and outcomes.
- Live evidence for each advertised capability.
- Bounds on memory, time, processes, and response sizes.
- Cancellation and failure states grounded in transport evidence.
- Caller ownership of message history, with native provider sessions where verified.
- Isolated profiles and workspaces with least-privilege tool policies.
- Deterministic offline tests and live evidence scoped to version and model.

## System shape

```text
Caller
  └─ Public API
      └─ Runtime
          ├─ Profile resolution, validation, readiness and capability checks
          ├─ Admission, session serialization, deadlines and cleanup
          ├─ Provisional events, final outcome and sanitized diagnostics
          └─ Adapter
              ├─ Qwen Code   → ACP over stdio
              ├─ Claude Code → Print-mode stream JSON
              ├─ Codex       → App Server over stdio
              └─ Ollama      → Native HTTP chat
```

The runtime supervises operations and enforces the common lifecycle. Each adapter builds provider requests, interprets frames, correlates native IDs, and translates provider evidence into the public contract. Transport code supplies bounded process, stdio, and HTTP I/O. The public API exposes typed content, options, provenance, usage, and sanitized diagnostics.

## Module responsibilities

This table describes logical module boundaries. The first scaffold can use fewer files.

| Module | Responsibility |
|---|---|
| `api` | Public request, profile, session, operation, event, result, capability, usage, and error types. Public APIs carry rustdoc and avoid provider wire types. |
| `profile` | Resolve and snapshot executable/endpoint, workspace, provider configuration, credential reference, permissions, limits, and revision identity. Never serialize secret values. |
| `capability` | Represent scoped evidence and freshness for readiness, model, transport, structured output, images, sessions, compaction, and cancellation. Unknown is distinct from unsupported. |
| `runtime` | Validate requests, enforce admission and resource limits, serialize session mutations, create operation IDs, supervise tasks/processes, and reconcile terminal state. |
| `stream` | Deliver one bounded provisional event consumer, coalesce adjacent text deltas or adjacent progress events, signal overflow, and keep final-result retrieval independent of the event queue. |
| `session` | Bind opaque native handles to provider, transport, resolved profile scope, and persistence policy. Implement resume, clear, compact, and per-session serialization. |
| `adapters::{qwen,claude,codex,ollama}` | Translate typed requests to the selected transport, decode frames, map provider status, and expose only verified capabilities. |
| `transport` | Process/stdio supervision and HTTP request/response limits, deadlines, cancellation, and cleanup primitives. |
| `diagnostics` | Structured timing, wait-stage, outcome, and bounded error records. Exclude prompts, model output, credentials, raw bodies, and private workspace data. |
| `test_support` | Fake CLI/peer, recorded sanitized fixtures, controlled clocks, and contract-test helpers. Not part of the production API. |

## Public contract

These illustrative Rust signatures show how a caller checks a profile, starts an operation, and works with a native session.

```rust,ignore
trait Connector {
    async fn check(&self, profile: &Profile) -> CheckReport;
    async fn run_once(&self, profile: Profile, request: Request) -> Result<Operation, Error>;
    async fn start_session(&self, profile: Profile, options: SessionOptions)
        -> Result<Session, Error>;
    async fn resume_session(&self, profile: Profile, handle: SessionHandle)
        -> Result<Session, Error>;
}

impl Operation {
    fn events(&self) -> Result<EventStream, EventStreamTaken>;
    async fn cancel(&self) -> CancelReport;
    async fn result(&self) -> Outcome;
}

impl Session {
    async fn send(&self, request: Request) -> Result<Operation, Error>;
    async fn compact(&self, options: CompactOptions) -> Result<CompactOutcome, Error>;
    async fn clear(&self) -> Result<Self, Error>;
}
```

### Operation handle

- **Submission and result.** A submission failure before the caller receives an `Operation` returns `Error`. Once a handle exists, `result()` waits for the single final `Outcome`, including failures. Repeated calls return the same outcome independently of provisional delivery.
- **Provisional events.** The operation handle is non-clonable. `events()` can be taken once and returns `EventStreamTaken` on subsequent calls, including after reader drop. Events are ordered and bounded by count and bytes. Only adjacent events of the same type can be coalesced. Text deltas keep their content and order. `Progress` events carry no data, so only their count is lost.
- **Overflow and reader drop.** If the next event would exceed either queue limit after any allowed coalescing, end provisional delivery for that operation and record overflow in the final diagnostics. Dropping the reader also detaches delivery. In either case, supervision continues under the existing wire and time limits and the final outcome remains available.
- **Cancellation.** `cancel()` requests a stop and waits for reconciliation. Removing work from the queue before dispatch confirms cancellation. After dispatch, a correlated terminal determines the outcome when available, including a completion that wins the race. A cancellation acknowledgement confirms receipt of the stop request. Local abort leaves the outcome `uncertain` when provider state remains unresolved.
- **Stop and cleanup budgets.** A request may override the profile defaults for cancellation reconciliation and local cleanup up to the corresponding profile ceilings. Cleanup starts after reconciliation or expiry of the stop wait. These budgets are separate from the operation wall deadline and apply independently of event consumption.

### Request and capability types

`Request` carries ordered messages with typed roles and text or image parts, a text or JSON Schema output mode, typed provider options, and per-turn limits. A native session turn carries new input. A one-shot request can include caller-managed history where the route supports the requested roles and content. Reject requests whose required input or output semantics the selected route cannot represent. In structured mode, pass the schema through the verified provider mechanism, then validate the final value locally. Report provider enforcement and local validation as separate observations.

`ProviderOptions` is an enum with one variant per provider and a default variant. A provider-specific variant may hold typed model or generation overrides supported by that route. For example, Ollama options can carry its thinking flag and prediction limit, while Codex options can carry reasoning effort. A provider mismatch or an unsupported option fails before dispatch. Executable, endpoint, workspace, credentials, and tools remain profile settings.

`CheckReport` records readiness by stage and capability evidence by scope. Readiness stages are local configuration, transport compatibility, authentication, model, and inference. Each stage can pass, fail, be unknown, or be inapplicable. A handshake can establish compatibility while inference remains unknown. Live inference checks use explicit probes. See the [readiness research](research/connector-operational-research.md#readiness-checks).

Capability evidence carries the tested provider version, transport, resolved profile scope, workspace class, applicable model, and freshness. `verified` means a qualifying live probe passed in that scope. `unsupported` means the route lacks the operation or the tested combination rejected its support. `unknown` covers absent, stale, or out-of-scope evidence. Reject requests that require optional capabilities before dispatch unless the evidence verifies them in the applicable scope. Apply the capability gate to model overrides as well as to profile defaults.

### Outcomes and provenance

An operation's final status describes the caller-visible result. Record the provider's terminal status, local failure stage, execution evidence, and cleanup result separately when available.

| Final status | Evidence |
|---|---|
| `completed` | The correlated provider terminal, final output, and required transport checks satisfy the request. |
| `rejected` | Local or provider evidence establishes that the work was rejected before execution. |
| `refused` | The provider explicitly refused the input or requested response. |
| `incomplete` | The provider ended generation at a known limit or reported a partial result that falls short of the output contract. |
| `cancelled` | The runtime removed the work before dispatch, or the provider confirmed interruption of the matching work. |
| `failed` | A known failure prevented the contract from completing, such as an explicit provider error or a schema-invalid value after confirmed completion. |
| `uncertain` | The work may have executed, and the available evidence leaves its provider outcome unresolved. |

A malformed or missing terminal always prevents success. For example, EOF after Codex accepts a turn leaves its outcome uncertain, with the transport failure and turn ID recorded. An Ollama error frame after HTTP success and partial text establishes a provider failure. A cleanup error is reported alongside the primary result and prevents success if it compromises isolation or output integrity. Cancellation and failure can leave provider state or external effects in place. See the [failure research](research/connector-error-handling-research.md#terminal-handling-and-cancellation).

Every outcome carries an operation ID, provider, transport, profile revision, requested model, final status, and sanitized diagnostics. Include the effective model and scoped provider IDs when observed. Preserve partial usage and provider status where available, including on failures.

## Request lifecycle

1. **Prepare.** Resolve the caller's revisioned profile into an immutable launch snapshot. Validate content, output mode, provider options, limits, and locally knowable capability requirements before admitting work.
2. **Admit.** Reserve active capacity across the worker, endpoint, profile, and session limits together. Work waiting on any active limit counts against the profile's queue. A cancellation that removes queued work prevents dispatch.
3. **Check and dispatch.** Run the bounded route-specific preflight or handshake when required and resolve remaining capability checks before sending the turn. Adapters may prepare an exchange, but must not send the turn until the runtime [first polls it](phase-1/milestone-04-ollama-architecture.md#exchange-lifecycle). Record dispatch and any stronger acceptance or progress evidence separately.
4. **Stream.** Decode bounded records and route them by validated IDs. Ignore additive fields and unrelated events while preserving correlation. Queue overflow affects provisional delivery only. An exceeded wire, record, final-output, or operation limit can trigger a stop.
5. **Reconcile.** Evaluate the matching terminal, applicable process exit or HTTP response checks, and final output. On cancellation, timeout, disconnect, or protocol failure, use the strongest available terminal evidence and preserve unresolved provider state.
6. **Finalize.** Perform bounded local cleanup where required and publish one immutable outcome. Surface rate limits without waiting for provider retry delays. The caller schedules any new attempt.

Enforce request, record, total wire, event queue, stderr tail, and final-result limits at their respective boundaries. Use monotonic deadlines for queue wait, startup or connection, operation wall time, no-progress where meaningful, and cleanup. A no-progress deadline tracks meaningful protocol or model progress. Record provider generation limits separately from library byte and time enforcement. See the [execution limits research](research/connector-operational-research.md#execution-limits).

When the next text fragment would exceed the result limit, retain the text collected so far. Reconciliation can still record the provider terminal.

## Profiles, sessions, and trust boundaries

A profile is a capability and security boundary. CLI profiles control executable resolution, captured `PATH`, provider configuration directory, workspace, environment allowlist, persistence, tool permissions, and process limits. HTTP profiles control explicit origin/API flavor, model, credential source, redirects/proxy policy, and request/response limits. Workspace, provider state, and connector scratch space remain distinct.

### Caller-supplied configuration

Applications construct profiles with typed Rust settings and can load those settings from their own configuration sources. The library uses the supplied profile directly. Provider-wide settings belong on the profile, while model and generation overrides for a turn belong in `ProviderOptions`. For example, the Codex profile variant carries the following setting (illustrative Rust API).

```rust
struct CodexProfileConfig {
    /// Absolute path to an existing Codex configuration and state directory.
    /// When omitted, use the Codex default for the profile's captured login home.
    home: Option<std::path::PathBuf>,
    /// Optional read-only filesystem MCP server and extra directories.
    filesystem: Option<CodexFilesystem>,
}
```

The resolved profile scope includes the caller's profile ID and revision, provider and transport, executable or endpoint, workspace where applicable, provider configuration selection, credential source reference, and permission and persistence policies. Compare the scope before reusing readiness evidence, a worker, or a native session. Apply version, model, and freshness checks to readiness evidence.

- **Explicit home.** During profile preparation, require an absolute path, resolve symlinks, and require an existing directory. Relative paths and shell-style expansions are invalid. Report invalid or inaccessible overrides as local configuration failures before spawning a child. The caller owns directory provisioning and credentials. Use the resolved path as the child process's `CODEX_HOME` for both readiness probes and App Server launches. An explicit path takes precedence over any inherited value.
- **Default home.** With the field omitted, remove `CODEX_HOME` from the child environment and set the child process's `HOME` to the captured login home. Codex then resolves its native default (`~/.codex`). Include the default directory in the profile identity, resolving symlinks when it exists. Reserve `CODEX_HOME` in the generic environment allowlist so it cannot bypass the typed setting. Apply environment changes to each child process.
- **Identity and reuse.** Include the home selection mode and resolved path in the profile scope checked by readiness caching, worker reuse, and session resume. Switching homes invalidates cached evidence and prevents reuse of workers or handles from the old scope even if the caller supplies the same revision. Existing operations and sessions keep their original resolved snapshot. After editing configuration in place, the caller supplies a new revision to refresh evidence and use a new worker. At a fixed path, Codex owns the on-disk state and may mutate it during execution.
- **Effective policy.** A Codex home selects user-level configuration and state. Workspace and managed settings can also affect execution, so validate effective sandbox and approval policy under the selected profile. Profiles that share a home can share provider state. Omit directory paths and contents from default diagnostics.

OpenAI shows how `CODEX_HOME` selects a configuration directory in the [Codex configuration example](https://developers.openai.com/cookbook/examples/partners/harness_aware_plugin_evals/harness_aware_plugin_evals).

### Session identity and history

- **Start and send.** A one-shot call uses a fresh provider conversation when the route uses native sessions. A session turn sends new input to the bound conversation. Serialize mutations by native session identity within its resolved scope, including calls through multiple local handles to the same session.
- **Resume.** A session exposes an opaque handle for continuation. Before issuing a resume request, match the provider, transport, and resolved profile scope. During resume, validate the returned native reference and effective policy before permitting a turn.
- **Persistence and clear.** Persisting a handle requires profile opt-in and permission under the provider and workspace policy. Report provider retention separately. `clear` returns a replacement session only after creating a fresh conversation successfully. The previous conversation remains subject to its provider retention policy.
- **History and compaction.** The caller owns the transcript and prepares the history it sends to stateless routes. Native history belongs to the provider. `compact` is an idle-session mutation and succeeds only on correlated completion evidence. Report automatic compaction when its event is identifiable. See the [context policy research](research/token-and-context-research.md#context-policies-by-owner).

### Execution and data boundaries

- **CLI launch.** Launch the resolved binary with explicit arguments, working directory, and a child environment built from the profile allowlist and typed settings. Treat prompts and attachments as data. Enforce the profile's effective tool and approval policy, including on resume. Deny approval requests outside policy or whose method is unknown.
- **Qwen and Claude tools.** Use each CLI's own controls, and enable a tool only after live tests prove its limits on that CLI. File access must stay in the workspace, tools must not reach logins, and commands get no network access. Trust a proven limit on later releases with the same major version, even though one could weaken it unnoticed. Refuse unproven tools before sending the prompt. If a call is denied, block it, report `ToolDenied`, and let the run continue. If a blocked tool runs anyway, stop the operation and don't report it as completed. Tool events show names and reported results, but not arguments or output. An app can explicitly opt a Qwen profile into commands without the network and login limits. Those commands have the user's full account access, so the profile's other tool limits can't contain them. See the [P1-M5 plan](phase-1/milestone-05-cli-connectors-architecture.md) for how these decisions will be implemented.
- **Codex processes and MCP.** Use a small warm pool of App Server processes. Each process handles one turn at a time and is reused only for the same resolved profile scope and model. Each one-shot turn gets a new thread. Stop any process that can't be confirmed safe to reuse. Where a profile enables filesystem MCP, each process gets its own read-only server for the workspace and any existing folders the profile lists by their full paths. Filesystem access is an opt-in to reading any file the server can access in those folders, including through MCP resources. Turn off Codex hooks and check that none are listed. Remote control must report `disabled`. Codex can send its warm-up request before the first poll, but no user input or system messages can be sent until then. Trust a proven Codex tool on later releases with the same major version. Keep MCP servers off unless the profile allows them, including servers from user configuration, apps, and plugins. Fail before sending the turn if the adapter can't confirm this. Don't rely on `-c mcp_servers={}`, which left configured servers running in the [startup tests](phase-1/evidence/codex.md#startup-and-mcp). Built-in web search is a hosted tool, not an MCP server, so this rule doesn't turn it off. It's still subject to the profile's tool policy.
- **HTTP destination.** Version 1.0.0 limits Ollama to HTTP and sends credentials only to literal loopback IPs (see the [endpoint policy](phase-1/milestone-04-ollama-architecture.md#endpoint-and-http-policy)). Normalize the destination before admission and use it for all requests. The Ollama client disables redirects and environment proxies. Resolve a bearer credential once per admitted credentialed operation and once per credentialed readiness check. Backend routing and retention require separate evidence from the deployment.
- **Provider data.** Treat frames, model output, and error text as untrusted. Validate correlation and size before routing records. Default diagnostics and metrics omit prompt text, model output, credentials, raw error bodies, account identifiers, and private paths. Use synthetic fixture content and replace sensitive IDs and paths with stable placeholders.

See the [connector security research](research/connector-security-research.md).

## Adapter and transport mapping

| Provider | 1.0.0 route | Adapter obligations |
|---|---|---|
| Qwen Code | ACP over stdio | Correlate session updates and the original `session/prompt` response. Cancellation is confirmed by that response's stop reason. |
| Claude Code | Print-mode `stream-json` | Reconcile the matching terminal result with process exit. The live interrupt probe confirmed interruption through `aborted_streaming`. |
| Codex | App Server over stdio | Record acceptance from `turn/start` and reconcile using `turn/completed` for the same thread and turn. |
| Ollama | Native `/api/chat` over HTTP | Use NDJSON for every request, whether or not the caller takes the event stream. Check for a qualifying `done: true` record and errors after HTTP success. A local abort leaves provider state uncertain without server evidence. |

The supported CLI version policy targets the installed current major and later releases. Each version still needs qualifying evidence for the selected route and capability, except for [Qwen and Claude tool limits](#execution-and-data-boundaries). See the [route-specific acceptance and terminal rules](phase-1/milestone-02-architecture-architecture.md#selected-transports).

## Capabilities and context

The 1.0.0 baseline requires one-shot text and streaming on all four routes. Structured output, image input, native continuation, and compaction are optional and gated by live evidence. The reference Ollama endpoint rejected schema and image requests in the tested profile, including an image request for a model that advertised vision. See the [capability matrix](phase-1/evidence/README.md) and [Ollama record](phase-1/evidence/ollama.md).

`Usage` records measured activity with its unit, scope, model, and provenance. `ContextSnapshot` describes available capacity and occupancy, estimate quality, and the observed effect of a context operation when reported. Leave unobserved fields unknown and preserve each provider's accounting scope.

## Observability and evidence

Record sanitized measurements for each observed stage from validation through cleanup. Measure time to the first protocol event and to the first user-visible text separately. Measure end-to-end duration directly because stage timings can overlap. Preserve the last known stage for unexplained waits, leave unobserved timings absent, and distinguish library durations from provider-reported timings and usage. See the [metrics requirements](research/connector-operational-research.md#performance-metrics-and-delay-logging).

The contract has three offline verification layers.

1. Recorded wire replays for split records, unknown additive events, malformed frames, missing/duplicate terminals, schema failures, post-HTTP errors, and version-pinned provider traces.
2. Scripted fake CLIs and HTTP peers for environment isolation, stderr flooding, byte/event overflow, slow consumers, deadlines, cancellation races, cleanup, and profile/workspace mismatch.
3. Application-facing contract tests covering one terminal per operation, ordered events, idempotent results, queued cancellation, independent session progress, and explicit uncertain states on all public connectors.

Live smoke tests on the reference Mac establish provider behavior for the recorded scope. They use synthetic input, isolated workspaces, authorized profiles and endpoints, and sanitized records. Use the [fixture inventory](phase-1/evidence/offline-fixtures.md) for deterministic library acceptance cases.

## Dependency and implementation boundary

Dependency adoption follows the repository approval and license rules. Record the exact feature selection and lockfile evidence and run the implementation gate. See the [dependency proposals](phase-1/milestone-02-architecture-architecture.md#dependency-candidates).

The built-in connector supports Ollama one-shot text, streaming, cancellation reconciliation, and metadata-only readiness through the shared runtime. Codex App Server uses a small warm pool, one ephemeral thread per turn, and a verified model and tool policy. See the [Codex implementation plan](phase-1/milestone-06-codex-app-server-architecture.md). Qwen and Claude profiles still report `AdapterUnavailable`. See the [Ollama implementation plan](phase-1/milestone-04-ollama-architecture.md), [dependency evidence](phase-1/evidence/ollama-dependencies.md), and [CLI handoff](phase-1/milestone-04-ollama-architecture.md#handoff-to-p1-m5).

## Release scope

Callers own application prompts, transcripts, and retry scheduling. The release defers LM Studio, HTTPS Ollama endpoints, a public request-preview API, embeddings, durable provider-hosted batch jobs, response reuse, and broad model discovery. Downstream migrations follow the order in the [product scope](product-scope.md).

## Source documents

- [Product scope](product-scope.md)
- [P1-M1 research findings](phase-1/milestone-01-research-findings.md)
- [P1-M2 architecture plan](phase-1/milestone-02-architecture-architecture.md)
- [Connector operational research](research/connector-operational-research.md)
- [Connector security research](research/connector-security-research.md)
- [Connector error handling research](research/connector-error-handling-research.md)
- [Token and context research](research/token-and-context-research.md)
- [Model discovery, attachments, and batching](research/model-discovery-attachments-and-batching.md)
