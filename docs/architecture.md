# Software architecture

Status: Active

Describes the public library contract and the boundaries between callers, the runtime, and built-in connectors. See the [connector support matrix](phase-1/evidence/README.md) for tested versions and capability scopes.

## Architectural goals

`alt-ai` provides one asynchronous contract over Qwen Code, Claude Code, Codex, Ollama, and oMLX.

- A small provider-neutral public API with typed options and outcomes.
- Live evidence for each advertised capability.
- Bounds on memory, time, processes, and response sizes.
- Cancellation and failure states grounded in transport evidence.
- Caller ownership of message history, with native provider sessions where verified.
- Isolated profiles and workspaces with least-privilege tool policies.
- Deterministic offline tests and live evidence scoped to version and model.

## System shape

```text
Application
  └─ Client
      ├─ Profile resolution → connector configuration rules
      └─ Runtime
          ├─ Request preparation, readiness and capability checks
          ├─ Admission, session serialization, deadlines and cleanup
          ├─ Provisional events, final outcome and sanitized diagnostics
          └─ Built-in connector → connector exchange → transport I/O
```

The runtime supervises operations. The connector owns profile, request, launch, and protocol rules. It builds provider requests, interprets wire records, correlates native IDs, and sends connector events to the runtime. The transport supplies bounded process, stdio, and HTTP I/O. The public API exposes typed content, options, outcomes, and diagnostics. See the [glossary](glossary.md).

## Module responsibilities

| Module | Responsibility |
|---|---|
| [`src/client.rs`](../src/client.rs), [`src/session.rs`](../src/session.rs) | Public entry points, session handles, and session identity. |
| [`src/api/`](../src/api) | Public profile, request, outcome, readiness, and error types. |
| [`src/profile.rs`](../src/profile.rs) | Shared profile validation, resolved profiles, and scope identity. |
| [`src/runtime/`](../src/runtime) | Request preparation, admission, capability matching, support lookup, supervision, and final outcome publication. |
| [`src/operation.rs`](../src/operation.rs) | Bounded provisional delivery, cancellation, and final outcome access. |
| [`src/live.rs`](../src/live.rs) | File and live transcription settings, WAV validation, bounded microphone input, and cancellation on input drop. |
| [`src/connector.rs`](../src/connector.rs), [`src/connector/`](../src/connector) | Crate-private connector and exchange contracts, built-in registration, configuration dispatch, connector modules, and shared CLI rules. |
| [`src/transport/`](../src/transport) | Provider-neutral process launch and cleanup, pipes, wire record decoding, and bounded HTTP reads. |

## Public contract

The public entry points below require a Tokio runtime with I/O and time enabled. The session methods require connector-specific evidence. See [optional capability support](phase-1/evidence/README.md#optional-capability-evidence).

```rust,ignore
impl Client {
    fn new() -> Self;
    fn with_credentials(resolver: std::sync::Arc<dyn CredentialResolver>) -> Self;
    async fn check(&self, profile: &Profile) -> CheckReport;
    async fn list_models(&self, profile: &Profile) -> Result<Vec<ModelInfo>, Error>;
    async fn capabilities(&self, profile: &Profile, model: Option<&str>)
        -> Result<CapabilityReport, Error>;
    async fn run(&self, profile: Profile, request: Request) -> Result<Operation, Error>;
    async fn transcribe_file(&self, profile: Profile, wav: Vec<u8>, options: FileTranscriptionOptions)
        -> Result<Operation, Error>;
    async fn transcribe_live(&self, profile: Profile, options: LiveTranscriptionOptions)
        -> Result<(AudioInput, Operation), Error>;
    async fn start_session(&self, profile: Profile, options: SessionOptions)
        -> Result<Session, Error>;
    async fn resume_session(&self, profile: Profile, handle: SessionHandle)
        -> Result<Session, Error>;
}

impl AudioInput {
    async fn send(&self, samples: Vec<i16>) -> Result<(), Error>;
    fn finish(self);
}

impl Profile {
    fn access(&self) -> Result<AccessReport, Error>;
}

impl CapabilityReport {
    fn support(&self, shape: &RequestShape) -> Result<Support, Error>;
    fn is_expired(&self) -> bool;
}

impl Operation {
    fn events(&self) -> Result<EventStream, EventStreamTaken>;
    async fn cancel(&self) -> CancelReport;
    async fn result(&self) -> Outcome;
}

impl Session {
    fn handle(&self) -> Option<SessionHandle>;
    async fn run(&self, request: Request) -> Result<Operation, Error>;
    async fn compact(&self, options: CompactOptions) -> Result<CompactOutcome, Error>;
    async fn clear(&self) -> Result<Self, Error>;
}
```

For renamed public symbols and external enum matching, see the [API migration table](user-guide.md#api-migration).

After taking the event stream, call `EventStream::recv().await` until it returns `None`. Retrieve the final outcome with `Operation::result().await`. See the [public API in the Ollama integration test](../tests/ollama_live.rs).

### Operation handle

- **Submission and result.** A submission failure before the caller receives an `Operation` returns `Error`. Once a handle exists, `result()` waits for the single final `Outcome`, including failures. Repeated calls return the same outcome independently of provisional delivery.
- **Provisional events.** The operation handle is non-clonable. `events()` can be taken once and returns `EventStreamTaken` on subsequent calls, including after reader drop. Events are ordered and bounded by count and bytes. Only adjacent events of the same type can be coalesced. Text deltas keep their content and order. `Progress` events carry no data, so only their count is lost.
- **Overflow and reader drop.** If the next event would exceed either queue limit after any allowed coalescing, end provisional delivery for that operation and record overflow in the final diagnostics. Dropping the reader also detaches delivery. In either case, supervision continues under the existing wire and time limits and the final outcome remains available.
- **Cancellation.** `cancel()` requests a stop and waits for reconciliation. Removing a request from the queue before dispatch confirms cancellation. After dispatch, a correlated terminal determines the outcome when available, including a completion that wins the race. A cancellation acknowledgement confirms receipt of the stop request. Local abort leaves the outcome `uncertain` when provider state remains unresolved.
- **Stop and cleanup budgets.** A request may override the profile defaults for cancellation reconciliation and local cleanup up to the corresponding profile ceilings. Cleanup starts after reconciliation or expiry of the stop wait. These budgets are separate from the operation wall deadline and apply independently of event consumption.

### Request and capability types

`Request` carries ordered messages with typed roles and text or image parts, a text or JSON Schema output mode, typed provider options, and per-request limits. A native session turn carries new input. A one-shot request can include caller-managed history where the connector supports the requested roles and content. Reject requests whose required input or output semantics the selected connector cannot represent. In structured mode, pass the schema through the verified provider mechanism, then validate the final value locally. Report provider enforcement and local validation as separate observations.

Use `Request::model` to select a model or omit it to use the session pin or profile default. `ProviderOptions` holds typed generation settings supported by the connector. For example, Ollama options can carry its thinking flag and prediction limit, while Codex options can carry reasoning effort. A provider mismatch or an unsupported option fails before dispatch. Executable, endpoint, workspace, credentials, and tools remain profile settings.

`CheckReport` records readiness by stage and capability evidence by scope. Readiness stages are local configuration, transport compatibility, authentication, model, inference, and tools. Each stage can pass, fail, be unknown, or be inapplicable. A handshake can establish compatibility while inference remains unknown. Live inference checks use explicit probes. See the [readiness research](research/connector-operational-research.md#readiness-checks).

Capability evidence binds the observed provider version, resolved profile scope, model, operation mode, and exact feature combination. The runtime rechecks it after admission and connectors verify the effective policy before dispatch. `verified` means a qualifying live probe passed in that scope. `unsupported` means the connector lacks the operation or the tested combination rejected its support. `unknown` covers absent, stale, or out-of-scope evidence. Reject requests that require optional capabilities before dispatch unless the evidence verifies them in the applicable scope. Apply the capability gate to model overrides as well as to profile defaults.

`CapabilityReport` answers for a whole request shape. The lookup validates placeholder content with submission's own validators, applies each connector's fixed restrictions, and then matches evidence with the submission matcher. It sends no content, and submission still decides for itself. See the [support rules](archive/phases/phase-2/milestone-03-backend-capabilities-architecture.md#decide-support).

### Outcomes and provenance

An operation's final status describes the caller-visible result. Record the provider's terminal status, local failure stage, execution evidence, and cleanup result separately when available.

| Final status | Evidence |
|---|---|
| `completed` | The correlated provider terminal, final output, and required transport checks satisfy the request. |
| `rejected` | Local or provider evidence establishes that the request was rejected before execution. |
| `refused` | The provider explicitly refused the input or requested response. |
| `incomplete` | The provider ended generation at a known limit or reported a partial result that falls short of the output contract. |
| `cancelled` | The runtime removed the request before dispatch, or the provider confirmed interruption of the matching turn. |
| `failed` | A known failure prevented the contract from completing, such as an explicit provider error or a schema-invalid value after confirmed completion. |
| `uncertain` | The request may have executed, and the available evidence leaves its provider outcome unresolved. |

A malformed or missing terminal always prevents success. For example, EOF after Codex accepts a turn leaves its outcome uncertain, with the transport failure and turn ID recorded. An Ollama error wire record after HTTP success and partial text establishes a provider failure. A cleanup error is reported alongside the primary result and prevents success if it compromises isolation or output integrity. Cancellation and failure can leave provider state or external effects in place. See the [failure research](research/connector-error-handling-research.md#terminal-handling-and-cancellation).

An outcome identifies the operation, provider, connector, profile revision, and requested model. It also records final status and sanitized diagnostics. Record model observations as they arrive so an interrupted turn retains the last reported identity. A model mismatch on a qualified turn prevents completion even if a later frame reports the requested model again. Connectors use native IDs for correlation. Preserve partial usage and provider status where available, including on failures.

## Request lifecycle

1. **Prepare.** Resolve the caller's revisioned profile into an immutable launch snapshot. Validate content, output mode, provider options, limits, and locally knowable capability requirements before admission.
2. **Admit.** Reserve active capacity across the worker, endpoint, profile, and session limits together. A request waiting on any active limit counts against the profile's queue. A cancellation that removes a queued request prevents dispatch.
3. **Check and dispatch.** Run the bounded connector-specific preflight or handshake when required and resolve remaining capability checks against the selected model and ordered request shape before sending the turn. Immediately admitted operations can reuse a current observation. Queued operations obtain a fresh observation under the startup and wall deadlines. Connectors may prepare an exchange, but must not send the turn until the runtime [first polls it](phase-1/milestone-04-ollama-architecture.md#exchange-lifecycle). Record dispatch and any stronger acceptance or progress evidence separately.
4. **Stream.** Decode bounded wire records and correlate them by validated IDs. Ignore additive fields and unrelated events while preserving correlation. Queue overflow affects provisional delivery only. An exceeded wire, record, final-output, or operation limit can trigger a stop.
5. **Reconcile.** Evaluate the matching terminal, applicable process exit or HTTP response checks, and final output. On cancellation, timeout, disconnect, or protocol failure, use the strongest available terminal evidence and preserve unresolved provider state.
6. **Finalize.** Perform bounded local cleanup where required and publish one immutable outcome. Surface rate limits without waiting for provider retry delays. The caller schedules any new attempt.

Enforce request, record, total wire, event queue, stderr tail, and final-result limits at their respective boundaries. Use monotonic deadlines for queue wait, startup or connection, operation wall time, no-progress where meaningful, and cleanup. A no-progress deadline tracks meaningful protocol or model progress. Record provider generation limits separately from library byte and time enforcement. See the [execution limits research](research/connector-operational-research.md#execution-limits).

When the next text fragment would exceed the result limit, retain the text collected so far. Reconciliation can still record the provider terminal.

## Profiles, sessions, and trust boundaries

A profile is a capability and security boundary. CLI profiles control executable resolution, captured `PATH`, provider configuration directory, workspace, environment allowlist, persistence, tool permissions, and process limits. HTTP profiles control explicit origin/API flavor, model, credential source, redirects/proxy policy, and request/response limits. Workspace, provider state, and connector scratch space remain distinct.

### Caller-supplied configuration

Applications construct a `Profile` with a typed `ConnectorConfig` and can load those settings from their own configuration sources. Per-request model choices belong in `Request::model` and generation overrides in `ProviderOptions`. Credentialed Ollama and oMLX profiles require an application-supplied resolver via `Client::with_credentials`. CLI profiles use the CLI's own login.

For Codex, set `CodexConfig::home` to an absolute path to an existing configuration and state directory. Without an override, Codex uses `~/.codex` under the captured login home. Set the home through the typed field. When editing configuration in place, supply a new profile revision to avoid reusing an existing worker. See the [Codex profile settings](phase-1/milestone-06-codex-app-server-architecture.md#public-api-and-profile-scope) and the [public profile types](../src/api/profile.rs).

The runtime resolves each profile into a scope for worker reuse and session or capability checks. The scope includes the profile ID and revision, connector ID, executable or endpoint, applicable workspace and configuration directories, credential reference, and policy.

### Session identity and history

Session options can pin a model at creation. The handle binds the original profile default independently of the selected model, so the same profile and client can resume an overridden model. Session turns, compaction and clear inherit the pin.

- **Start and run.** A one-shot call uses a fresh provider conversation when the connector uses native sessions. A session turn sends new input to the bound conversation. Serialize mutations by session identity and resolved scope across the originating client and its clones. Handle lifetimes follow [the P1-M7 contract](phase-1/milestone-07-native-sessions-architecture.md#decisions-before-session-implementation).
- **Resume.** A retained session exposes an opaque in-memory handle for continuation. Before issuing a resume request, match the originating client, resolved profile scope, and original profile default. During resume, validate the returned native reference and effective policy before permitting a turn.
- **Persistence and clear.** Provider retention requires profile and session opt-in. `clear` returns a replacement session with a fresh identity. Codex creates the replacement thread on the first request. The previous conversation remains subject to its provider retention policy.
- **History and compaction.** The caller owns the transcript and prepares the history it sends to stateless connectors. Native history belongs to the provider. `compact` is an idle-session mutation and succeeds only on correlated completion evidence. Report automatic compaction when its event is identifiable. See the [context policy research](research/token-and-context-research.md#context-policies-by-owner).

### Execution and data boundaries

- **CLI launch.** Launch the resolved binary with explicit arguments, working directory, and a cleared child environment populated from the profile's explicit additions and connector settings. Treat prompts and attachments as data. Enforce the profile's effective tool and approval policy, including on resume. Deny approval requests outside policy or whose method is unknown.
- **CLI tools.** Qwen ACP uses the stock CLI’s built-in tool policy in default approval mode. The [P1-M11 plan](phase-1/milestone-11-qwen-acp-text-architecture.md#launch-and-tool-policy) defines its startup checks and client permission handling. Claude Code runs text with tools off by default. The `managed_tools` opt-in lets Claude's managed policy choose tools and hooks. [P1-M12 disposition](phase-1/milestone-12-cli-tool-qualification-overview.md) · [P1-M14 opt-in](phase-1/milestone-14-claude-managed-tools-overview.md). Runtime tool events expose names and stages. Denials allow the turn to continue with a `ToolDenied` diagnostic. Evidence of execution disallowed by an alt-ai-managed tool policy stops the turn with `ToolViolation`.
- **Codex processes and MCP.** The connector uses a small warm pool keyed by resolved profile scope and model, with one new ephemeral thread per one-shot turn. It checks policy before dispatch, including configured MCP servers, apps, plugins, hooks, and remote control. A thread can trigger Codex's warm-up before the first poll without sending user input. See the [Codex policy](phase-1/milestone-06-codex-app-server-architecture.md#policy-preparation) for cached web search and the scope of opt-in filesystem access.
- **HTTP destination.** Ollama uses plain HTTP and sends credentials only to literal loopback IPs. The local-only profile requires a literal loopback origin and has no credential field. See the [endpoint policy](phase-1/milestone-04-ollama-architecture.md#endpoint-and-http-policy). Normalize the destination before admission and use it for all requests. The oMLX profile requires a literal loopback origin. Both HTTP connectors disable redirects and environment proxies. Resolve a bearer credential once per admitted credentialed operation and once per credentialed readiness check, capability inspection, or model listing. Backend routing and retention require separate evidence from the deployment.
- **Provider data.** Treat frames, model output, and error text as untrusted. Validate correlation and size before routing records. Default diagnostics and metrics omit prompt text, model output, credentials, raw error bodies, account identifiers, and private paths. Use synthetic fixture content and replace sensitive IDs and paths with stable placeholders.

See the [connector security research](research/connector-security-research.md).

## Connectors and transports

| Connector | Protocol | Terminal and policy checks |
|---|---|---|
| Qwen Code ACP | ACP over stdio | Correlate session updates and the original `session/prompt` response. Cancellation is confirmed by that response's stop reason. |
| Claude Code | Print-mode `stream-json` | Reconcile the matching terminal result with process exit. The built-in connector confirmed a live text interrupt through `aborted_streaming`. A matching local unavailable-command record and zero-turn result can establish rejection for a slash prompt with `prompt_commands`. |
| Codex | App Server over stdio | Record acceptance from `turn/start` and reconcile using `turn/completed` for the same thread and turn. |
| Qwen Code headless | Patched headless CLI over stdio | Require the pinned literal build and reconcile its one-shot structured or text output. |
| oMLX | Loopback HTTP and WebSocket | Check the visible model and tools-off server version before chat. Read health, catalog, version, and load replies under a fixed 1 MiB limit. Warm-up uses the model load route and sends no prompt. Correlate chat SSE chunks through the finish reason, `[DONE]`, and clean response end. [File transcription](phase-6/milestone-04-omlx-file-transcription-architecture.md) uploads a WAV as multipart and reads SSE. [Live transcription](phase-6/milestone-03-omlx-live-transcription-architecture.md) streams audio over WebSocket. A local abort leaves provider state uncertain without server evidence. |
| Ollama chat | Native `/api/chat` over HTTP | Read NDJSON even when the caller skips the event stream. Check for a qualifying `done: true` record and errors after HTTP success. A local abort leaves provider state uncertain without server evidence. |
| Ollama local-only | Native `/api/chat` over HTTP | Use non-streaming JSON for warm-up and generation. Validate the terminal, selected model, and local execution fields before completing. |

The [product scope](product-scope.md) defines CLI version eligibility and the same-major exception for proven tool limits. Connector and capability qualification use versioned evidence. See the [connector-specific acceptance and terminal rules](phase-1/milestone-02-architecture-architecture.md#selected-transports).

## Capabilities and context

The 1.0.0 baseline requires one-shot text and streaming on all four connectors. Structured output, image input, native continuation, and compaction are optional and gated by live evidence. The reference Ollama endpoint qualifies single-PNG input and rejects schema requests in the tested profile. See the [capability matrix](phase-1/evidence/README.md) and [Ollama record](phase-1/evidence/ollama.md).

`Outcome::usage` carries provider-reported input and output token counts when observed. The [context research](research/token-and-context-research.md) describes richer context accounting and candidate controls.

## Observability and evidence

Record sanitized measurements for each observed stage from validation through cleanup. Measure time to the first protocol event and to the first user-visible text separately. Measure end-to-end duration directly because stage timings can overlap. Preserve the last known stage for unexplained waits, leave unobserved timings absent, and distinguish library durations from provider-reported timings and usage. See the [metrics requirements](research/connector-operational-research.md#performance-metrics-and-delay-logging).

The runtime records dispatch-to-terminal and terminal-to-finalization in `Outcome::timings`. It records the longest interval without progress with the last known stage at the start of that interval. Progress deadlines also log the interval that expired. Finalization traces correlate runtime, operation, and dispatch attempt, and report duration fields in milliseconds. For Ollama, the connector reads provider durations from the chat terminal in nanoseconds and exposes them separately in `Outcome::provider_timings`.

The contract has three offline verification layers.

1. Recorded wire replays for split records, unknown additive events, malformed frames, missing/duplicate terminals, schema failures, post-HTTP errors, and version-pinned provider traces.
2. Scripted fake CLIs and HTTP peers for environment isolation, stderr flooding, byte/event overflow, slow consumers, deadlines, cancellation races, cleanup, and profile/workspace mismatch.
3. Application-facing contract tests covering one terminal per operation, ordered events, idempotent results, queued cancellation, independent session progress, and explicit uncertain states on all public connectors.

Live smoke tests on the reference Mac establish provider behavior for the recorded scope. They use synthetic input, isolated workspaces, authorized profiles and endpoints, and sanitized records. Use the [fixture inventory](phase-1/evidence/offline-fixtures.md) for deterministic library acceptance cases.

## Dependencies and release scope

Follow the [dependency approval and license rules](../AGENTS.md#dependencies). See the [Ollama dependency record](phase-1/evidence/ollama-dependencies.md) for the approved feature selection. The [product scope](product-scope.md) defines release requirements and downstream migration order. Built-in model discovery is connector-specific. Provider-hosted batching, embeddings, and response reuse remain research topics.

## Source documents

- [Product scope](product-scope.md)
- [P1-M1 research findings](phase-1/milestone-01-research-findings.md)
- [P1-M2 architecture plan](phase-1/milestone-02-architecture-architecture.md)
- [Connector operational research](research/connector-operational-research.md)
- [Connector security research](research/connector-security-research.md)
- [Connector error handling research](research/connector-error-handling-research.md)
- [Token and context research](research/token-and-context-research.md)
- [Model discovery, attachments, and batching](research/model-discovery-attachments-and-batching.md)
