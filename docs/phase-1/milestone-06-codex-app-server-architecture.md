# P1-M6 — Codex App Server architecture

Status: Active

Add a Codex App Server adapter and warm process pool behind the existing `Adapter` and `Exchange` boundary. The runtime keeps control of admission, deadlines, limits, and final outcomes. The [overview](milestone-06-codex-app-server-overview.md) has the prerequisites and completion checklist.

Start implementation after the [overview prerequisites](milestone-06-codex-app-server-overview.md#prerequisites) are complete. Use the installed reference CLI to generate the App Server JSON Schema for offline fixtures. The generated schema describes the wire types for that release. The [official App Server guide](https://developers.openai.com/codex/app-server/) describes the lifecycle, and the [findings](milestone-06-codex-app-server-findings.md) record observed behavior.

Implementation steps record the source layout and API at the time of this milestone. For the current modules and public contract, see [Software architecture](../architecture.md). For renamed APIs and selector changes, see [P1-M13](milestone-13-refactoring-architecture.md).

## Global constraints

- Don't add or change dependencies or build tools.
- Codex can send its warm-up request before `next()` is first polled. Keep all caller messages local until that first poll. Queue `turn/start` only once per operation.
- Return an error from `open()` if the tool policy can't be confirmed.
- Each worker handles one turn at a time. Each one-shot turn gets a new ephemeral thread.
- Keep prompts, output, tool data, credentials, raw errors, account details, and private paths out of logs and public diagnostics.
- Support Codex CLI `0.172.0` and later within the [CLI version policy](../product-scope.md). Tool evidence follows the [same-major rule](#decisions).
- Run affected offline tests as each task lands, then run the standard gate at milestone exit. Ordinary tests never use a provider or the user's Codex home.
- Commit only if the owner has authorized commits for the implementation.

## Decisions

The project owner made these decisions. The [design notes](../archive/milestone-06-codex-app-server-design-notes.md#decisions) give the reasons and risks.

| Area | Decision |
|---|---|
| Warm-up | Codex can send its warm-up request before the first poll. User input and system messages can't be sent until then. |
| Login | Use the selected Codex home's own login. `alt-ai` passes no secrets to Codex. |
| Filesystem | Allow read-only tools in the workspace and any existing folder the profile lists by its full path, including the home folder and `/`. This wasn't the recommended option. |
| MCP resources | Filesystem access is off by default. To turn it on, a profile must set `filesystem` and allow both `read_text_file` and `read_media_file`. Codex can then read any file its server can access in the allowed folders, including through MCP resources. |
| Messages | Reject system messages. GU's current connectors don't send them. |
| Hooks | Always use `--disable hooks`, and reject the turn if `hooks/list` shows any hooks or errors. |
| Remote control | Reject the turn unless App Server reports that remote control is `disabled`. |
| Pool limits | Keep at most 2 idle processes per key and 4 per `Connector`. Stop each one after 5 idle minutes or 20 turns. |
| Speed check | If the median saving without filesystem MCP is below 250 ms, the owner must review the pool before P1-M6 is done. |
| Tool evidence | Once a tool passes its live test, trust it on that version and later releases with the same major version. This includes later Codex `0.x` releases. It wasn't the recommended option. |
| Live tests | Use the owner-selected Codex home and at most 190 reservations. Use `gpt-6.2-sol` at low effort, except in the test that checks `xhigh`. |
| Filesystem server | Use `@modelcontextprotocol/server-filesystem` `2.4.1`, installed separately for the tests. The owner has approved this version. |

## Other approved choices

The owner approved these as part of the plan.

| Choice | Decision | Reason |
|---|---|---|
| Login checks | Reject profiles that set `credential` or put `OPENAI_API_KEY`, `CODEX_API_KEY`, or `CODEX_ACCESS_TOKEN` in `environment`. Also reject P1-M5's code-loading variables. | This helps enforce the login decision. The list may not include every way to supply a key. |
| Full pool | Stop the oldest idle process. The limits are private constants, not public settings. | Old profile revisions can't hold on to every place in the pool. Four idle Codex processes would use about 456 MB based on the [earlier measurement](milestone-06-codex-app-server-findings.md#process-behavior), plus any helpers. |
| Starting processes | Start one only when a request needs it. | This uses no extra memory before the first request. The first turn and extra simultaneous turns can still be slow. |
| Reuse | Reuse a process only after a clean `Completed` turn with no server requests. | Other turns may leave work running. |
| Filesystem tools | Choose them with `allowed_tools`, and allow only the [known read-only tools](#public-api-and-profile-scope). | All tools use one list, as in P1-M5. The fixed set of known names doesn't rely on labels from the server. |
| Other MCP servers | Support only the adapter's filesystem server. Turn off all other servers, apps, and plugins. | Supporting only some of them needs a separate design. |
| Web search | Use `cached` if `allowed_tools` contains `web_search`. Otherwise, use `disabled`. | This uses the existing policy setting and doesn't depend on Codex's default. |
| File access and web search | Allow both in one profile. | Apps can use both, but private data could end up in search queries. See the [risks](#risks-to-verify). |
| Built-in tools | Turn off `shell_tool` and `unified_exec`. Use the `read-only` sandbox with approval policy `never`. Apply a connector-owned model catalog and turn off other built-in tools as described below. | The selected models activate built-in tools through their catalog metadata. |
| Assistant messages | Reject them. Accept one or more user messages. | Codex turns accept new user input. Sending earlier assistant messages needs a separate design. |

## Affected code

| File | Change |
|---|---|
| `src/codex.rs` (new) | The adapter, turn exchange, event mapping, and readiness checks. |
| `src/codex/worker.rs` (new) | JSON-RPC messages over P1-M5's CLI pipe, plus process startup and shutdown. |
| `src/codex/policy.rs` (new) | Launch arguments, thread settings, and policy checks. |
| `src/codex/pool.rs` (new) | Checking workers in and out, monitoring idle workers, and shutdown. |
| `src/codex/tests.rs` (new) | The scripted App Server and adapter tests, which use the public API where possible. |
| `tests/codex_live.rs` (new) | `#[ignore]` tests that use only the public API. |
| `src/profile.rs`, `src/lib.rs` | Add `CodexFilesystem` and its validation, export it, and declare the private Codex module. |
| `src/api.rs` | Update the `ToolUnavailable`, `ToolViolation`, and `CheckReport::tools` rustdoc to cover Codex. |
| `src/runtime.rs` | Check Codex message roles, add `stderr_bytes` to `WorkerKey`, and register the adapter. |
| `src/transport.rs` | Let each operation reset the CLI pipe's framing limits. Remove `allow(dead_code)` where the code is now used. |
| `src/runtime/tests.rs`, `src/transport/tests.rs` | Update Codex profile values and tests affected by the new adapter or role rules. Test `AdapterUnavailable` with an empty adapter list. |

The shared CLI pipe provides `CliPipe::spawn`, `scripted`, `queue_prompt`, `queue_control`, `next`, `buffered`, and `shutdown`, plus `RecordDecoder` and the shared approval, denial, and violation records. Use these from the [CLI pipe](../../src/transport/pipe.rs) and [connector contract](../../src/connector.rs). Reuse the child environment and typed `CODEX_HOME` handling. P1-M6 used the [shared cleanup evidence](evidence/offline-fixtures.md#p1-m5-cases) before P1-M5 live qualification.

## Public API and profile scope

```rust,ignore
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CodexFilesystem {
    /// Absolute path to a pinned server executable that supports the launch
    /// options in `@modelcontextprotocol/server-filesystem` 2.4.1.
    pub command: PathBuf,
    /// Turning on filesystem access lets Codex read any file this server can
    /// access in the workspace and extra folders. MCP resource reads don't
    /// appear in tool events.
    ///
    /// Extra folders the server can read, as absolute paths. Files read from
    /// them are sent to the model service. They can include login files.
    pub extra_folders: Vec<PathBuf>,
}

pub struct CodexProfileConfig {
    pub cli: CliConfig,
    pub home: Option<PathBuf>,
    pub filesystem: Option<CodexFilesystem>, // new
}
```

Resolving a profile converts `command` to its real path and requires an absolute path to an executable file. Each extra folder must be an absolute path to an existing, readable directory. Resolve symlinks, then sort the folders and remove duplicates and the workspace. Any folder that passes is allowed, including the home folder, Codex homes, and `/`. Profile resolution also applies the login and environment rules. `allowed_tools` can contain `web_search` and these filesystem tools:

`directory_tree`, `get_file_info`, `list_allowed_directories`, `list_directory`, `list_directory_with_sizes`, `read_file`, `read_media_file`, `read_multiple_files`, `read_text_file`, `search_files`

Invalid paths, credentials, or environment settings return `InvalidProfile` before a process starts. The resolved workspace, filesystem command, and extra folders must be valid UTF-8 because they travel as JSON strings. As in P1-M5, `open` checks the tool names, so `check` can report problems. These cases return `ToolUnavailable`:

- an unknown tool name
- a filesystem tool when `filesystem` isn't set
- `filesystem` is set, but `read_text_file` or `read_media_file` isn't allowed
- a tool that doesn't qualify under `PROVEN_TOOLS: &[(&str, &str)]`, which lists each exact tool name and the first Codex version that passed. Use P1-M5's [version rules](milestone-05-cli-connectors-architecture.md#proven-tools): the installed version must have the same major version and can't be older.

`PROVEN_TOOLS` starts empty. Task 8 adds a row only after that tool's live test passes. `read_text_file` and `read_media_file` also need the live resource test to pass. Codex's resource tool names aren't valid in `allowed_tools`, because the filesystem opt-in controls them. Keep production eligibility tied to this table. Offline policy tests can pass a small evidence table into the private eligibility function and exercise turn handling with a prepared thread. Parse the version from the `initialize` response's `userAgent` using a sanitized fixture from the actual CLI. An unreadable version leaves tools ineligible. A parsed CLI version below the supported minimum fails transport compatibility even for a text-only profile.

The resolved settings are part of `Scope`, so changing them prevents process and session reuse. This doesn't detect a server updated at the same path, so the caller must change the profile revision. The new public field requires updates to existing `CodexProfileConfig` values. The package isn't published yet.

P1-M5's [`ToolUnavailable`](milestone-05-cli-connectors-architecture.md#public-api-changes) means the adapter couldn't confirm the tool policy, so it didn't send the turn. `ToolViolation` means a tool or MCP server broke the policy during a turn. Neither diagnostic contains server names, tool names, or paths.

## Worker

`CliPipe` is this plan's name for P1-M5's shared pipe. Use the finished P1-M5 type and method names. It already owns `ChildPeer`, output framing, and unsent input. Its test constructor accepts in-memory streams.

```rust,ignore
// src/codex/worker.rs
pub(super) type Launch =
    Arc<dyn Fn(&ResolvedProfile, &[OsString]) -> io::Result<CliPipe> + Send + Sync>;

pub(super) enum Message {
    Response { id: u64, result: Result<Value, RpcError>, bytes: usize },
    Notification { method: String, params: Value, bytes: usize },
    Request { id: Value, method: String, bytes: usize },
}
pub(super) struct RpcError { pub(super) code: i64 }

impl Worker {
    pub(super) async fn start(pipe: CliPipe, limits: &Limits) -> Result<Self, Diagnostic>;
    pub(super) fn version(&self) -> Option<&str>;
    pub(super) fn remote_control_disabled(&self) -> bool;
    pub(super) fn begin(&mut self, limits: &Limits) -> Result<(), Diagnostic>;
    pub(super) fn request(&mut self, method: &str, params: Value) -> Result<u64, Diagnostic>;
    pub(super) fn deny(&mut self, id: Value) -> Result<(), Diagnostic>;
    pub(super) async fn recv(&mut self) -> Result<Option<Message>, Diagnostic>;
    pub(super) async fn call(&mut self, method: &str, params: Value)
        -> Result<Result<Value, RpcError>, Diagnostic>;
    pub(super) async fn shutdown(self, budget: Duration) -> bool;
}
```

- **Writing.** Use `queue_prompt` only for the single serialized `turn/start` frame, bounded by the validated request size and JSON escaping overhead. Send the other RPCs and error replies through `queue_control`, reserving its cancellation space for `turn/interrupt`. A queue failure or broken input makes the worker ineligible for reuse. Preserve already received output when input breaks so the caller can still reconcile an in-flight turn. Since `Exchange::approval` returns no result, retain any denial write error for the next exchange poll. `CliPipe::next` drives reads and writes together and retains partial write offsets.
- **Startup.** Send `initialize` with `clientInfo` identifying `alt-ai`, wait for its response, then queue the `initialized` notification without an ID. The required policy calls and notifications are present in the stable `0.172.0` schema. Dropping the future drops the process, and `ChildPeer` handles cleanup.
- **Calls.** Read directly from the pipe while waiting for a response. Drain kept notifications only when the caller consumes them, in arrival order. Track outstanding client request IDs separately from server request IDs. An unknown or duplicate response ID returns `InvalidTerminal`. Bound deferred notifications by the framing limits, and charge each received JSONL record exactly once, including its delimiter. A server request during startup, preparation, readiness, or unsubscribe aborts that call promptly and retires the worker. During a turn, service requests as they arrive, including before acceptance. Dropping an in-flight `call` retires the worker.
- **Errors:** invalid JSON or an invalid message is `InvalidTerminal`. I/O errors are `TransportFailed`, and framing limits keep their existing diagnostics. `RpcError` keeps only the numeric code, not the raw message.
- **Limits.** A fresh or checked-out worker gets one framing budget for initialization if needed, preparation, and turn output. Start a separate bounded budget when parking it. Changing phases preserves buffered input and partial records. Count bytes already consumed for an unfinished record against the new budget, and return a limit diagnostic if the new limit is smaller than that prefix. A completed old record consumes only its original budget. The runtime separately counts turn records. Before clearing any kept messages, inspect them for server requests, remote-control changes, hooks, and unexpected MCP activity.
- **Remote control.** Observe `remoteControl/status/changed` across startup, preparation, turns, cleanup, and idle monitoring. Require an observed `disabled` before dispatch. Any other status, including a malformed value, invalidates that worker even if a later message reports `disabled` again. Scope this signal to the process.
- **Stopping:** `shutdown` uses P1-M5's full pipe and process cleanup. It returns `false` if the process can't be reaped or cleanup fails. For a scripted peer, closing its streams is enough.

## Policy preparation

### Model tool policy

The connector takes the exact selected model entry from the Codex home's `models_cache.json`, with a fallback to the installed CLI's `debug models --bundled`. It rejects missing or ambiguous metadata when neither source can provide one entry, and verifies the override path reported by `config/read`. The worker owns a private temporary catalog until it is stopped. Each model entry uses direct tool mode, disables the model's patch and subagent tools and deferred tool discovery, and clears experimental tool capabilities. Launch settings disable command, image, collaboration, goal, plan, and user-input tooling. Cache or executable changes at the same path require a profile revision change for new work to stop using prior workers.

The reference binary's catalog request metadata establishes which tools the model was offered, including deferred tools. See the [qualification evidence](evidence/codex.md#p1-m6-connector-qualification).

```rust,ignore
// src/codex/policy.rs
pub(super) const FILESYSTEM_SERVER: &str = "alt_ai_filesystem";
pub(super) struct Thread { pub(super) id: String, pub(super) model: String }

pub(super) enum PrepareError {
    /// A worker I/O error or EOF before `thread/start` was acknowledged.
    BeforeThread,
    Rejected(Diagnostic),
}

pub(super) fn check_tools(profile: &ResolvedProfile, version: Option<&str>)
    -> Result<(), Diagnostic>;
pub(super) fn launch_args(profile: &ResolvedProfile) -> Vec<OsString>;
pub(super) async fn prepare(worker: &mut Worker, profile: &ResolvedProfile, model: &str)
    -> Result<Thread, PrepareError>;
```

`launch_args` returns these arguments in order. The search mode is `cached` or `disabled`, as set by the profile:

```text
app-server --listen stdio:// --disable shell_tool --disable unified_exec
--disable apps --disable plugins --disable hooks [built-in tool settings]
-c web_search="<mode>" -c model_catalog_json="<worker catalog>"
```

`check_tools` applies the [tool rules](#public-api-and-profile-scope). `open` and `check` both use it. `prepare` doesn't check `PROVEN_TOOLS`, so its offline tests don't need rows in that table. `prepare` follows these steps for every turn, including turns in reused processes:

1. Call `hooks/list` with `{"cwds": [<workspace>]}`. It must return one entry for that workspace, with no hooks or errors. Anything else fails the check. Then call `config/read` with `{"cwd": <workspace>, "includeLayers": false}`, then read the server names from `config.mcp_servers`. A missing or `null` value means there are no servers. Any other value that isn't an object fails the check. If a server is already named `alt_ai_filesystem`, reject the turn, even if filesystem MCP is off.
2. Call `thread/start` with the settings below. Build `config` as nested objects, because dotted keys don't work for every server name. Add `alt_ai_filesystem` only if the profile enables it.

   ```json
   {
     "cwd": "<workspace>", "model": "<model>", "ephemeral": true,
     "sandbox": "read-only", "approvalPolicy": "never",
     "config": { "mcp_servers": {
       "<each configured name>": { "enabled": false },
       "alt_ai_filesystem": {
         "command": "<command>", "args": ["--read-only", "--confine-roots", "--", "<workspace>", "<extra folders>"], "required": true,
         "enabled_tools": ["<allowed filesystem tools>"]
       }
     } }
   }
   ```

3. Check the response. Require a non-empty `thread.id`, `thread.ephemeral: true`, sandbox type `readOnly`, approval policy `never`, and the requested folder and model.
4. Read every page of `mcpServerStatus/list` with the thread ID and full detail. The tools-only response cannot confirm that other servers offer no resources. If filesystem MCP is on, its tools must exactly match the profile's allowed filesystem tools. Every other server must have empty tools, resources, and resource templates. Require the enabled filesystem entry exactly once. Reject malformed entries, duplicate server names, repeated cursors, and any cursor still present on page 10. This inventory check covers what the server reports. Direct resource tests are still required.
5. Check the kept messages. Reject a server request, a startup failure for the required filesystem server, or a `mcpServer/startupStatus/updated` event for any unexpected server with a matching or missing thread ID. Apply the same thread scoping to `hook/started` and disallowed `item/started` or `item/completed` tool events. Ignore thread-scoped events for an unrelated thread. Finally, `remote_control_disabled()` must return `true`. If there's no status yet, fail the check without waiting for one.

Report worker I/O errors and EOF before the `thread/start` response as `BeforeThread`. Before retrying, check kept policy notifications. Discard thread-scoped notifications for threads the worker already used and reject observed violations from the process or a thread that could be new. Report framing and malformed-message errors, at any stage, as `Rejected` with their own diagnostic. Report RPC errors, missing or wrongly typed fields, policy mismatches, and failures after the `thread/start` response as `Rejected(ToolUnavailable)`. Cover paths and tool names that need JSON escaping. The runtime's startup deadline covers all of these steps.

The filesystem server enforces its own folder limit. `--read-only` removes the server's write tools. `--confine-roots` stops MCP Roots from adding folders outside the ones passed at launch, and `--` ensures that later arguments are treated as folders. These options are based on version `2.4.1`. Another server may ignore them or treat them as folder names, and the tool list can't prove that they worked. Callers must use a compatible server.

`enabled_tools` doesn't block MCP resources. When filesystem access is on, allow only these Codex resource calls:

| Reported server | Allowed tools |
|---|---|
| `alt_ai_filesystem` | `list_mcp_resources`, `list_mcp_resource_templates`, `read_mcp_resource` |
| `codex` (used when a listing call doesn't name a server) | `list_mcp_resources`, `list_mcp_resource_templates` |

Any other resource call is outside the policy, as is every resource call when filesystem access is off. In the [offline checks](milestone-06-codex-app-server-findings.md#filesystem-server-241), Codex didn't offer resource tools when filesystem access was off. Don't set `default_tools_approval_mode`. In the [planning checks](milestone-06-codex-app-server-findings.md#planning-checks), `approve` let a write tool run despite the read-only sandbox and approval policy `never`. With the setting left out, the tool marked read-only ran without an approval request, and the write tool was blocked. This adds protection behind `enabled_tools`, but it relies on the server's labels, so it can't replace the fixed tool list. The live tests must confirm this with the real server. The server can read every file its account can access in the allowed folders. Files it reads become part of the conversation and are sent to the model service.

## Turn lifecycle

1. **Open.** Get a worker from the pool or start one. Initialize framing when spawning a worker and reset it once at checkout. Then call `check_tools` and `prepare`. If a reused worker returns `BeforeThread`, stop it and try one new worker. Don't use another idle worker for this retry. This is safe because `turn/start` hasn't been queued. A new worker's `BeforeThread` becomes `TransportFailed`. If startup fails or the future is dropped, the adapter still owns the worker, so it's stopped. Stay within the startup deadline, and keep all user input in the exchange.
2. **Dispatch.** On the first poll of `next()`, queue `turn/start` once. Send the thread ID, user text parts in order as `{"type":"text","text":...}` items, and the effort if set. Map `Low`, `Medium`, `High`, and `ExtraHigh` to `low`, `medium`, `high`, and `xhigh`. `model/list` included all four names in the planning check, but each model may support only some of them. Save the request ID before the first `.await`.
3. **Accept.** Keep ordinary turn notifications until the `turn/start` response arrives. Handle server requests and process-wide policy changes immediately, since the server can be waiting for a reply before sending acceptance. Save `turn.id` and return `Accepted`, then handle the kept events in order. The response and each event must add their bytes exactly once, even if one produces several records. If the response contains an RPC error, return a `Failed` terminal.
4. **Stream.** Match turn events by thread and turn ID. Count other turns' bytes as `Other`. Track agent messages by item ID. Stream `partial_answer` and `final_answer` as text and emit `Progress` for `commentary`. If the phase is missing, hold its deltas until `item/completed` resolves the phase. If still absent, use the completed message as the answer. Reject unknown phases and conflicts between explicit phases. Compare the completed text with collected deltas for that item and emit answer text exactly once, including any text held while its phase was unknown. Preserve answer order if later answer deltas arrive while an earlier item's phase is unresolved. A mismatch or an unfinished answer item at successful terminal returns `InvalidTerminal`.
5. **Track usage.** Use the latest valid `tokenUsage.total` snapshot from a matching `thread/tokenUsage/updated`, as the ephemeral thread has exactly one turn. Treat absent or invalid counts as unavailable, and never sum snapshots. `tokenUsage.last` represents the latest model response and can omit earlier responses in a tool-assisted turn. See the [versioned usage accounting](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/protocol/src/protocol.rs#L2458-L2492). Reasoning and other non-tool items become `Progress`, including item types the adapter doesn't recognize. Unknown notifications become `Other`. For allowed filesystem calls and web searches, return P1-M5 tool records with the exact tool name. `item/started` becomes `Started`. `item/completed` becomes `Finished`, with the reported result or `None`. [Allowed resource calls](#policy-preparation) become `Progress` and don't prevent process reuse. They aren't tool events, because P1-M5 allows only names from `allowed_tools` in those. Apps therefore can't use tool events to see every file read. An `error` notification doesn't end the turn, so wait for `turn/completed`.
6. **Handle requests and policy changes.** Return any server request as `Approval` with `eligible: false`, so the runtime denies it. `approval` always calls `deny`, even if it receives `true`. Under P1-M5's [denial rules](milestone-05-cli-connectors-architecture.md#denials-and-violations), this adds `ToolDenied` and the turn continues. These cases add `ToolViolation` and stop the turn: an unexpected MCP server or any hook starts for this thread or with no thread ID, remote control's status changes from `disabled`, or a known tool outside the policy starts or finishes. A reported decline adds `ToolDenied` when there is no evidence the tool ran. Known tool items include shell commands, file changes, subagents, dynamic tools, image generation, and all MCP calls except allowed filesystem and resource calls. A failed disallowed tool may still have run and is a violation. Treat `declined` as a version-specific event shape only where a fixture or probe establishes it. The reference schema reports `inProgress`, `completed`, and `failed` for `mcpToolCall.status`. All of these cases prevent process reuse.
7. **Finish.** A matching `turn/completed` returns one terminal record. After that, `next()` returns `Ok(None)` without waiting for App Server to exit. EOF before the terminal is `TransportFailed`.
8. **Stop.** `stop()` prevents process reuse and asks to interrupt the turn. If the turn ID isn't known yet, wait for the `turn/start` response. Queue `turn/interrupt` once with both IDs while the turn is still active, then let the runtime drain `next()` until the matching terminal or the stop deadline. A matching terminal already received before interrupt wins the race. The interrupt response alone doesn't confirm cancellation. If dispatch never began, send neither RPC.
9. **Clean up.** Follow the [pool rules](#worker-pool). The worker stays in the exchange until it's returned or stopped, so dropping `cleanup()` can't leave it running. Use the request's cleanup budget, or the profile's default if it isn't set.

### Terminal mapping

| Codex result | Outcome | Diagnostic |
|---|---|---|
| `completed` | `Completed` | None |
| `interrupted` | `Cancelled` | None |
| `failed`: `usageLimitExceeded` or `rateLimitExceeded` | `Failed` | `RateLimited` |
| `failed`: `unauthorized` | `Failed` | `AuthenticationFailed` |
| `failed`: `modelNotFound` | `Failed` | `ModelUnavailable` |
| `failed`: `cyberPolicy`, `bioPolicy`, or `misalignmentPolicyViolation` | `Refused` | None |
| `failed`: any other, unknown, or missing error information | `Failed` | None |
| RPC error response to `turn/start` | `Failed` | None |
| `inProgress`, or an unknown or wrongly typed status in `turn/completed` | No terminal, so `Uncertain` | `InvalidTerminal` |

Use the model from `thread/start` as the initial effective model and apply a valid, matching `model/rerouted.toModel` if reported. Match terminal errors by the supported wire discriminant, including object forms verified by the generated schema. Keep failure message text private.

## Worker pool

```rust,ignore
// src/codex/pool.rs
pub(super) const MAX_IDLE_PER_KEY: usize = 2;
pub(super) const MAX_IDLE: usize = 4;
pub(super) const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
pub(super) const MAX_TURNS: u32 = 20;

impl Pool {
    pub(super) async fn checkout(&self, key: &WorkerKey) -> Option<Worker>;
    pub(super) fn park(&self, key: WorkerKey, worker: Worker);
}
```

- **Key:** `WorkerKey` includes the resolved scope, model, and `stderr_bytes`, which can't be changed after the process starts. Apply the other limits to each turn. `MAX_ACTIVE_WORKERS` still limits active operations, so the total can be 32 active Codex operations plus 4 idle processes. Readiness checks and processes being stopped can briefly add to that total.
- **Who owns a worker:** either one exchange or one idle task owns each worker. The pool keeps a wake sender and the task handle, not the worker itself. It must never hold its mutex during an `.await`.
- **Checkout:** remove the newest match, wake its task, and wait for the worker. If the task has ended or failed, try the next match, then start a new process. If checkout is cancelled, dropping the result stops the worker.
- **Idle.** Reset the framing budget to the last turn's limits. Keep draining output and ignore only benign notifications. Retire the worker on remote control leaving `disabled`, unexpected MCP or hook activity, EOF, a protocol or transport error, a server request, a framing limit, or the idle deadline. At checkout, inspect already buffered records for the same retirement signals before preparing a new thread.
- **Return:** a worker can be returned only if all of these are true:
  - the turn's terminal was `completed`, and `next()` then returned `Ok(None)`
  - `stop()` wasn't called, and there were no server requests, denials, policy violations, or protocol errors
  - the worker has run fewer than `MAX_TURNS` turns, counting this one
  - `thread/unsubscribe` returns `unsubscribed` within one quarter of the cleanup budget and no retirement signal arrives while waiting. Unsubscribe removes the subscription. Use a new ephemeral thread ID on checkout because the old thread can remain loaded.
- **Otherwise:** stop the worker with half of the cleanup budget. `cleanup()` returns `true` only if the worker was returned or stopped cleanly.
- **Full pool:** before returning a worker, remove finished tasks. If its key is at the limit, stop that key's oldest idle worker. Then, if the pool is full, stop the oldest one overall. The pool no longer tracks a stopped worker, but its task owns it until cleanup finishes.
- **Shutdown:** dropping the pool closes each wake sender. Each idle task treats that as a request to stop its worker, with a 5-second limit. If the Tokio runtime closes first, dropping the task uses `ChildPeer`'s fallback. The pool must not hold a reference that keeps the connector alive.

Each `Connector` and its clones share one pool. Separate connectors don't share processes. For each opened exchange, log only the operation ID, whether the process was reused, its turn count, and the preparation time.

## Readiness

`check()` starts its own worker with the normal launch arguments. It never uses or joins the pool, starts a thread, or sends a turn. It always stops the worker, even if a check fails. Set an absolute probe deadline at three quarters of the startup budget. Use the remaining time for cleanup, capped at half the cleanup default, with enough margin to return the partial report before the outer runtime deadline. If the runtime drops the check, `ChildPeer` stops the process.

If a call encounters a protocol or transport failure, stop probing and return the stages already verified. A valid RPC error from `account/read` leaves authentication unknown and allows model discovery to continue.

| Check | Passed | Otherwise |
|---|---|---|
| Start App Server and send `initialize` | Transport compatibility passes | Transport compatibility fails, and later stages are unknown. |
| `account/read` with `refreshToken: false` | A valid account is present, or `requiresOpenaiAuth` is `false` | Authentication fails if an account is required but missing. Otherwise, it's unknown. |
| `model/list`, up to 10 pages | The profile's model is listed | Model status is unknown, because the list may not include every model. |
| Inference | Not tested | Unknown |
| Tools | `check_tools` passes | `Inapplicable` if no tools are allowed and `filesystem` isn't set. Otherwise, `Unknown` if the settings are valid, every requested tool has evidence, and the version is unreadable. Ineligible names, settings, or known versions return `Failed`. |

Get the provider version from the `initialize` response's `userAgent`. If it has no clear version, leave it unset. A passing check doesn't prove that a thread will meet the tool policy, so `prepare` still checks every turn. P1-M6 adds no optional capability evidence. Structured output, image, and session requests return `CapabilityUnavailable`. Persistent sessions return `SessionUnavailable` if the profile doesn't allow them. `Adapter::session` also returns `SessionUnavailable`, so it can't bypass that check.

## Implementation tasks

The phase uses the [overview checklist](milestone-06-codex-app-server-overview.md#completion-checklist) for milestone sign-off. The tasks below retain the implementation sequence and suggested test-first checkpoints. The [offline inventory](evidence/offline-fixtures.md#p1-m6-cases) lists the implemented coverage.

For each task, use the named cases to verify its behavior and run the affected offline tests. Run the [standard gate](../development-process.md#definition-of-done) at milestone exit. If commits are authorized, use the title shown and include the affected docs. Follow the [contribution guide](../contribution-guide.md#commit-messages), and add a body that explains why the change was made. Test snippets show the required checks. Use the existing fixture helpers for setup.

### Task 1: Profile settings and reuse key

**Files:** `src/profile.rs`, `src/lib.rs`, `src/runtime.rs`, `src/runtime/tests.rs`, `src/transport/tests.rs`

**Interfaces:** Uses P1-M5's environment rules. Produces `CodexFilesystem { command, extra_folders }`, `CodexProfileConfig::filesystem`, and `WorkerKey { scope, model, stderr_bytes }`. Later tasks get the key from `Work::worker_key()`.

- [ ] **Step 1:** Add `validates_codex_filesystem` in `src/profile.rs`. Cover relative, missing, unreadable, and file paths in `extra_folders`. Also cover symlinks, duplicates, the workspace, the home folder, and `/`. Cover commands that are relative, missing, or not executable, and non-UTF-8 paths that would enter JSON. Also cover `credential` and each rejected environment variable:

  ```rust,ignore
  for profile in invalid_profiles { assert!(matches!(resolve(profile), Err(Error::InvalidProfile))); }
  assert_eq!(resolve_fs(symlink).unwrap().command, real_command);
  assert_eq!(resolved.extra_folders, sorted_real_folders); // no duplicates or workspace
  for folder in [home, root] { assert!(resolve_with_folder(folder).is_ok()); }
  ```

- [ ] **Step 2:** Add `scopes_workers_to_process_settings` in `src/runtime/tests.rs`. Change the filesystem command, the extra folders, a filesystem tool in `allowed_tools`, `web_search` permission, revision, model, and `stderr_bytes` one at a time. Then change only `wire_bytes`:

  ```rust,ignore
  assert!(key(&changed_process_setting) != key(&base));
  assert!(key(&changed_wire_bytes) == key(&base));
  ```

- [ ] **Step 3:** Add `rejects_unsupported_codex_roles` in `src/runtime/tests.rs`. Codex isn't registered until Task 4, so `submit` must use the existing `connector(..., Some(Transport::CodexAppServer))` helper and its scripted adapter. Check that rejected requests don't open the adapter:

  ```rust,ignore
  for role in [Role::System, Role::Assistant] {
      assert!(matches!(submit(role).await, Err(Error::InvalidRequest)));
  }
  assert!(submit(Role::User).await.is_ok());
  ```

- [ ] **Step 4:** Run `cargo test --lib validates_codex_filesystem`, `cargo test --lib scopes_workers_to_process_settings`, and `cargo test --lib rejects_unsupported_codex_roles`. Expect them to fail because the settings, key field, and role check don't exist.
- [ ] **Step 5:** Add the profile types, validation, key field, and Codex role check in `Prepared::new`. Move the executable check out of `resolve_cli` so both can use it. Set `filesystem: None` in existing profiles, and add rustdoc for the new public items.
- [ ] **Step 6:** Run the three tests again. Expect the affected tests to pass. Commit message: `feat(codex): add filesystem profile settings`.

### Task 2: Worker and scripted App Server

**Files:** create `src/codex.rs`, `src/codex/worker.rs`, and `src/codex/tests.rs`; change `src/lib.rs`, `src/transport.rs`, and `src/transport/tests.rs`

**Interfaces:** Uses P1-M5's CLI pipe, cleanup, and fake CLI. Produces the [worker interface](#worker) and `Records::begin(&mut self, record_limit: usize, wire_limit: usize)`. Also produces these test helpers:

```rust,ignore
fn scripted() -> (Launch, mpsc::UnboundedReceiver<FakePeer>); // sends one peer per launch
impl FakePeer {
    async fn expect(&mut self, method: &str) -> Value; // fails on any other method
    async fn reply(&mut self, request: &Value, result: Value);
    async fn fail(&mut self, request: &Value, code: i64);
    async fn notify(&mut self, method: &str, params: Value);
    async fn raw(&mut self, bytes: &[u8]);
    async fn closed(&mut self); // waits for client EOF, failing on any message
}
```

`FakePeer` gives the pipe a 1 KiB `tokio::io::duplex` stream, so tests can cover partial writes. Use P1-M5's fake CLI for tests that need a real process.

- [ ] **Step 1:** Add `worker_writes_while_reading`. Queue a 1 MiB request while the peer sends 1 MiB of notifications before reading it. Drop and poll `recv` again several times:

  ```rust,ignore
  let seen = timeout(Duration::from_secs(5), peer_task).await.unwrap().unwrap();
  assert_eq!(seen.requests, 1);
  assert_eq!(seen.request["params"]["text"], large_text);
  assert_eq!(client_notifications, sent_notifications);
  ```

- [ ] **Step 2:** Add `worker_matches_calls_and_keeps_messages`. Send a notification before the response, then test an unknown response ID in a separate case:

  ```rust,ignore
  assert_eq!(worker.call("test", json!({})).await.unwrap().unwrap(), json!({"ok": true}));
  assert!(matches!(worker.recv().await, Ok(Some(Message::Notification { .. }))));
  assert!(matches!(unknown_id.await, Err(Diagnostic::InvalidTerminal)));
  ```

- [ ] **Step 3:** Add `record_limits_restart_without_losing_input` in `src/transport/tests.rs`. Cover buffered and partially decoded input. Reset between records, and then lower each limit below an already consumed partial record in separate tests. Assert a limit diagnostic without a panic and exact byte accounting for CRLF:

  ```rust,ignore
  assert_eq!(records.next().await.unwrap().unwrap(), b"first");
  records.begin(16, 16);
  assert_eq!(records.next().await.unwrap().unwrap(), b"second");
  ```

- [ ] **Step 4:** Add `worker_reports_bad_input`. Cover invalid JSON, a message with no method or ID, a partial record at EOF, and both framing limits. Also test real shutdown using a `/bin/sh` child that replies to `initialize`, then ignores SIGTERM:

  ```rust,ignore
  assert_eq!(recv_error(input).await, expected);
  assert!(worker.shutdown(Duration::from_millis(400)).await);
  assert!(!process_exists(pid));
  ```

- [ ] **Step 5:** Run `cargo test --lib worker_` and `cargo test --lib record_limits_restart`. Expect them to fail because the worker and `begin` don't exist.
- [ ] **Step 6:** Implement `Worker`, `Launch`, the framing reset and wire-length accounting on the shared pipe, and the scripted peer. Cover queue failure, duplicate responses, and a server request before an RPC response. The production `Launch` starts P1-M5's CLI pipe and passes no secrets. Put narrow `allow(dead_code)` attributes on code that later tasks will use, and remove each one when its code is used.
- [ ] **Step 7:** Run the tests again. Expect the affected tests to pass. Commit message: `feat(codex): add the app server worker`.

### Task 3: Thread preparation and policy checks

**Files:** create `src/codex/policy.rs`; change `src/codex.rs`, `src/codex/tests.rs`, and `src/api.rs`

**Interfaces:** Uses `Worker::call`, `CodexFilesystem`, and P1-M5's `ToolUnavailable`. Produces the [policy interface](#policy-preparation) and an empty `PROVEN_TOOLS` table.

- [ ] **Step 1:** Add `policy_builds_exact_settings`. Use configured servers named `a b` and `a.b`. Cover filesystem on and off, zero and two extra folders, both search modes, and workspace and folder paths with a quote and a space. The full JSON comparison must also show that `default_tools_approval_mode` isn't set:

  ```rust,ignore
  assert_eq!(launch_args(&profile), expected_args);
  assert_eq!(thread_start["params"], expected_params); // full nested JSON
  ```

- [ ] **Step 2:** Add `policy_rejects_unconfirmed_threads`. Cover these cases:
  - a server already named `alt_ai_filesystem`, with filesystem on and off
  - an RPC error or malformed response from each call
  - the wrong sandbox, approval policy, folder, or model, an empty thread ID, or a non-ephemeral thread
  - a missing or extra filesystem tool, failure of the required server, or any tools, resources, or templates from another server on page 2
  - a repeated cursor, and an 11th page
  - a listed hook, a hook-list error, or a missing or wrong workspace entry
  - a hook startup, with a matching or missing thread ID
  - a missing remote-control status, or one that is `connecting`, `connected`, `errored`, or unknown
  - a status that changes from `disabled` during preparation
  - a server request
  - an unexpected server startup, with a matching or missing thread ID

  ```rust,ignore
  assert!(matches!(result, Err(PrepareError::Rejected(Diagnostic::ToolUnavailable))));
  peer.closed().await; // no turn/start
  ```

- [ ] **Step 3:** Add `policy_accepts_confirmed_threads`. Cover disabled servers with no tools, a startup event from another thread, and the allowed filesystem server starting:

  ```rust,ignore
  let thread = prepare(&mut worker, &profile, "model").await.unwrap();
  assert_eq!((thread.id.as_str(), thread.model.as_str()), ("thread-1", "model"));
  ```

- [ ] **Step 4:** Add `policy_classifies_worker_failures`. Cover EOF before and after the `thread/start` response, and an oversized record:

  ```rust,ignore
  assert!(matches!(before, Err(PrepareError::BeforeThread)));
  assert!(matches!(after, Err(PrepareError::Rejected(Diagnostic::ToolUnavailable))));
  assert!(matches!(oversized, Err(PrepareError::Rejected(Diagnostic::RecordLimit))));
  ```

- [ ] **Step 5:** Add `policy_checks_tool_names_and_versions`. Cover the minimum transport version and each [`ToolUnavailable` case](#public-api-and-profile-scope), including each required file-reading tool missing on its own and resource tool names in `allowed_tools`. Also cover an unclear version and a text-only profile. With the empty table, every valid tool is still unproven. Use P1-M5's version helper directly to check that `0.172.0` allows `0.172.1` and `0.173.0`, but not `0.171.9`, `1.0.0`, or a prerelease:

  ```rust,ignore
  for (profile, version) in unavailable {
      assert_eq!(check_tools(&profile, version), Err(Diagnostic::ToolUnavailable));
  }
  assert_eq!(check_tools(&text_only, None), Ok(()));
  ```

- [ ] **Step 6:** Run `cargo test --lib policy_`. Expect it to fail because the policy code doesn't exist. Implement the settings, checks, and empty table. Update the rustdoc listed for `src/api.rs`.
- [ ] **Step 7:** Run `cargo test --lib policy_`. Expect the affected tests to pass. Commit message: `feat(codex): check the tool policy before turns`.

### Task 4: One complete text turn

**Files:** `src/codex.rs`, `src/codex/tests.rs`, `src/runtime.rs`, and any affected tests in `src/runtime/tests.rs`

**Interfaces:** Uses `Worker` and `prepare`. Produces `Codex::new() -> Codex` and `#[cfg(test)] Codex::with_launch(launch: Launch) -> Codex`, plus `Adapter` and `Exchange` implementations. Codex doesn't use the credential resolver. Until Task 6, each exchange starts and stops its own worker.

- [ ] **Step 1:** Add `codex_completes_text_through_connector`. Send commentary, two answer deltas, the matching completed message, two cumulative usage snapshots, and `turn/completed`. Include divergent `last` counts, a matching model reroute, and events from another thread and turn:

  ```rust,ignore
  assert_eq!(events_text, "hello");
  assert_eq!(outcome.status, FinalStatus::Completed);
  assert_eq!(outcome.text, "hello");
  assert_eq!(outcome.effective_model.as_deref(), Some("rerouted-model"));
  assert_eq!((outcome.usage.input_tokens, outcome.usage.output_tokens), (Some(12), Some(3)));
  assert_eq!(efforts_sent, ["low", "medium", "high", "xhigh"]); // one turn per value
  ```

- [ ] **Step 2:** Add `codex_sends_turn_once_on_first_poll`. Open the exchange directly, check the peer, and create a `next()` future without polling it. Then poll, drop, and poll again before the peer replies:

  ```rust,ignore
  assert_eq!(turn_starts_after_open_and_unpolled_next, 0);
  assert!(messages_before_first_poll.iter().all(|m| !m.to_string().contains(PROMPT)));
  assert_eq!(turn_starts_after_repeated_polls, 1);
  ```

- [ ] **Step 3:** Add `codex_keeps_events_before_acceptance`. Send a delta, the completed message, and `turn/completed` before the `turn/start` response:

  ```rust,ignore
  assert_eq!(kinds, ["Accepted", "Text", "Other", "Terminal"]);
  assert_eq!(record_bytes.iter().sum::<usize>(), expected_wire_bytes);
  assert!(exchange.next().await.unwrap().is_none());
  ```

- [ ] **Step 4:** Add `codex_checks_final_message_text`. Cover interleaved item IDs, commentary whose phase only appears on completion, no deltas, text that doesn't match, an unfinished answer item, and a missing phase:

  ```rust,ignore
  assert_eq!(without_deltas.text, "answer");
  assert_eq!(without_phase.text, "answer");
  assert_eq!(mismatch.status, FinalStatus::Uncertain);
  assert!(mismatch.diagnostics.contains(&Diagnostic::InvalidTerminal));
  ```

- [ ] **Step 5:** Run `cargo test --lib codex_`. Expect the new tests to fail because the adapter doesn't exist. Implement the [turn lifecycle](#turn-lifecycle) through normal completion. Register Codex alongside Ollama and the P1-M5 adapters. Until Task 7, `check` returns `AdapterCheck::default()`.
- [ ] **Step 6:** Run `cargo test --lib codex_`. Expect the affected tests to pass. Commit message: `feat(codex): complete text turns`.

### Task 5: Cancellation and failures

**Files:** `src/codex.rs`, `src/codex/tests.rs`

**Interfaces:** Completes `Exchange::stop`, `Exchange::approval`, and the [terminal mapping](#terminal-mapping). Uses the Task 2 worker methods.

- [ ] **Step 1:** Add `codex_waits_for_matching_interrupt`. Cancel before and after the `turn/start` response. Send the interrupt response, then an `interrupted` terminal for another turn, before the matching one:

  ```rust,ignore
  assert_eq!(interrupt["params"], json!({"threadId": "thread-1", "turnId": "turn-1"}));
  assert_eq!(interrupt_count, 1);
  assert!(result_pending_after_interrupt_response);
  assert_eq!(outcome.status, FinalStatus::Cancelled);
  ```

- [ ] **Step 2:** Add `codex_keeps_completion_after_cancel`. Let `completed` arrive first:

  ```rust,ignore
  assert_eq!(outcome.status, FinalStatus::Completed);
  ```

- [ ] **Step 3:** Add `codex_maps_terminal_statuses`, with one case for each terminal value, object-shaped error, and missing or wrongly typed field in the table:

  ```rust,ignore
  assert_eq!((outcome.status, outcome.diagnostics), (expected_status, expected_diagnostics));
  ```

- [ ] **Step 4:** Add `codex_handles_unsafe_messages`. Check that an MCP approval request (`mcpServer/elicitation/request`) and an unrecognized request each allow the turn to finish. Cover a reported tool decline using its observed wire shape if available. Include a server request that blocks the peer's acceptance response until the denial arrives. The peer sends no terminal after an unexpected server or hook startup, a remote-control status other than `disabled`, a disallowed tool that starts, finishes, or fails, malformed JSON, or EOF before or after acceptance:

  ```rust,ignore
  for case in denied {
      assert_eq!(case.status, FinalStatus::Completed);
      assert!(case.diagnostics.contains(&Diagnostic::ToolDenied));
  }
  for case in requests { assert!(case.response.get("error").is_some()); }
  for case in stopped {
      assert_eq!(case.status, FinalStatus::Uncertain);
      assert!(case.diagnostics.contains(&case.expected));
  }
  ```

  Unexpected servers and hooks, remote-control changes, and disallowed tools expect `ToolViolation`. Set a short stop budget for cases that keep the connection open.

- [ ] **Step 5:** Add `codex_limits_resource_calls`. Cover every combination of the three resource tools, with filesystem access on and off. For each, use `alt_ai_filesystem`, `codex`, another server, and no server:

  ```rust,ignore
  for case in allowed {
      assert_eq!(case.records, ["Progress", "Progress"]); // started, completed
      assert!(case.diagnostics.is_empty());
      assert!(case.process_can_be_reused);
  }
  for case in all_other { assert!(case.diagnostics.contains(&Diagnostic::ToolViolation)); }
  ```

  Only the five combinations in the [resource table](#policy-preparation) are allowed, and only with filesystem access on.

- [ ] **Step 6:** Add `codex_reports_allowed_tools`. Give the exchange a prepared thread so this test doesn't bypass `PROVEN_TOOLS`. Cover a filesystem call and a web search. The result can be successful, failed, or missing:

  ```rust,ignore
  assert_eq!(tool_records, expected_started_and_finished_records);
  assert!(!format!("{tool_records:?}").contains(PRIVATE_ARGUMENT));
  ```

- [ ] **Step 7:** Run `cargo test --lib codex_`. Expect the new tests to fail. Implement cancellation, request denial, tool records, resource calls, violations, and the terminal mapping.
- [ ] **Step 8:** Run `cargo test --lib codex_`. Expect the affected tests to pass. Commit message: `feat(codex): handle cancellation and failures`.

### Task 6: Warm pool

**Files:** create `src/codex/pool.rs`; change `src/codex.rs` and `src/codex/tests.rs`

**Interfaces:** Uses `WorkerKey`, `Worker::begin`, and `Worker::shutdown`. Produces `Pool::checkout` and `Pool::park`. `Codex` owns `Arc<Pool>`, and each exchange holds a clone so it can return its worker.

- [ ] **Step 1:** Add `pool_reuses_only_after_clean_completion`. Run two clean turns, one after the other. Cover a server request during unsubscribe and a retirement signal immediately before handoff as well. In separate cases, cover each reason not to return a worker: each terminal other than `completed`, a call to `stop()`, a server request, a denied tool, a tool violation, a protocol error, the 20-turn limit, and a failed, unexpected, or late unsubscribe response:

  ```rust,ignore
  assert_eq!(clean.launches, 1);
  assert_eq!(clean.thread_ids, ["thread-1", "thread-2"]);
  for case in not_reusable { assert_eq!(case.launches, 2, "{}", case.name); }
  assert_eq!(launches_after_21_turns, 2);
  ```

- [ ] **Step 2:** Add `pool_separates_turns_and_keys`. Run two turns at once with the same key. Then check each process setting from Task 1. Send late events from the old thread during a reused turn:

  ```rust,ignore
  assert_eq!(simultaneous.launches, 2);
  for case in changed_process_settings { assert_eq!(case.launches, 2); }
  assert_eq!(reused.text, "new answer");
  ```

- [ ] **Step 3:** Add `pool_applies_current_limits`. Keep the profile revision, but lower `record_bytes` for the second turn. Start the second turn's thread normally, then send a record over the new limit. In another case, run two reused turns that fit the wire limit separately, but not together:

  ```rust,ignore
  assert_eq!(launches, 1);
  assert!(second.diagnostics.contains(&Diagnostic::RecordLimit));
  assert_eq!(within_wire_limit.status, FinalStatus::Completed);
  ```

- [ ] **Step 4:** Add `pool_watches_idle_workers` with Tokio's paused clock. Cover more output than the duplex buffer can hold, EOF, a server request, a remote-control change, too much output, the 5-minute timeout, and both pool limits. Use five different keys for the overall limit, and one key with three workers for the per-key limit:

  ```rust,ignore
  assert!(peer_wrote_past_buffer);
  assert_eq!(closed_after_fifth_key, [first_peer]);
  assert_eq!(closed_after_third_worker, [first_worker_for_key]);
  assert!(pool.checkout(&ended_key).await.is_none());
  ```

- [ ] **Step 5:** Add `pool_retries_only_unused_workers`. Cover these cases separately: a reused worker that fails before the `thread/start` response, a new worker that fails at that point, a policy failure, and a worker that fails after `turn/start`. In the reused-worker case, keep a second idle worker available:

  ```rust,ignore
  assert_eq!(reused_failure.status, FinalStatus::Completed);
  assert_eq!(reused_failure.new_launches, 1);
  assert_eq!(reused_failure.other_idle_worker_uses, 0);
  for case in [new_failure, policy_failure, sent_turn_failure] { assert_eq!(case.retries, 0); }
  ```

- [ ] **Step 6:** Add `pool_stops_with_its_owner`. Use real `/bin/sh` children. Drop the last connector, drop a runtime with an idle worker, and cancel checkout and cleanup while each is waiting. Then use the same connector on a new runtime:

  ```rust,ignore
  for pid in idle_pids { assert!(eventually_stopped(pid)); }
  assert_eq!(outcome_on_new_runtime.status, FinalStatus::Completed);
  assert_ne!(new_pid, old_pid);
  ```

- [ ] **Step 7:** Run `cargo test --lib pool_`. Expect it to fail because the pool doesn't exist. Implement the [pool rules](#worker-pool) and the safe log event.
- [ ] **Step 8:** Add `codex_diagnostics_are_private`, following the existing isolated log-capture pattern. Cover clean, failed, and reused turns:

  ```rust,ignore
  assert!(logs.contains("reused"));
  for secret in private_markers { assert!(!logs.contains(secret) && !diagnostic_debug.contains(secret)); }
  ```

- [ ] **Step 9:** Run `cargo test --lib pool_` 20 times, then run `cargo test --lib codex_`. Expect every run to pass. Commit message: `feat(codex): reuse warm app server processes`.

### Task 7: Readiness

**Files:** `src/codex.rs`, `src/codex/tests.rs`

**Interfaces:** Completes `Adapter::check` using `Worker`. It must not use `Pool` or `prepare`.

- [ ] **Step 1:** Add `codex_readiness_maps_each_stage`. Cover each row in the [readiness table](#readiness), along with missing and wrongly typed fields, RPC errors, page limits, and repeated cursors:

  ```rust,ignore
  assert_eq!((report.transport, report.authentication, report.model, report.inference, report.tools), expected);
  assert!(methods.iter().all(|m| m != "thread/start" && m != "turn/start"));
  assert!(peer_closed);
  ```

- [ ] **Step 2:** Add `codex_readiness_never_uses_pool`. Run a turn, then a readiness check, then another turn:

  ```rust,ignore
  assert_eq!(launches, 2);
  assert_eq!(turn_peers, [first_peer, first_peer]);
  ```

- [ ] **Step 3:** Add `codex_readiness_stops_when_dropped` with a real child that never replies. Cover both a dropped check and a slow check that returns partial results:

  ```rust,ignore
  assert_eq!(slow_report.inference, StageStatus::Unknown);
  assert!(eventually_stopped(pid));
  ```

- [ ] **Step 4:** Add `codex_optional_requests_are_unavailable`. Cover structured output, images, and sessions:

  ```rust,ignore
  assert!(matches!(optional, Err(Error::CapabilityUnavailable(_))));
  assert!(matches!(persistent_without_permission, Err(Error::SessionUnavailable)));
  assert_eq!(threads_started, 0);
  ```

- [ ] **Step 5:** Run `cargo test --lib codex_readiness` and `cargo test --lib codex_optional`. Expect the readiness tests to fail. The optional-request test may pass because the runtime already makes that check. Implement `check`, using the existing `CheckReport` field names.
- [ ] **Step 6:** Run both commands again. Expect the affected tests to pass. Commit message: `feat(codex): add readiness checks`.

### Task 8: Live checks and documentation

**Files:** create `tests/codex_live.rs` and update the README, product architecture and scope, documentation index if needed, phase status, evidence index and records, P1-M6 overview, and this plan.

**Interfaces:** Uses only the public API. Required: `ALT_AI_CODEX_BIN`, `ALT_AI_CODEX_HOME`, `ALT_AI_CODEX_MODEL`, and `ALT_AI_CODEX_TURN_LIMIT`. The filesystem tests also need `ALT_AI_CODEX_FILESYSTEM`. Don't set any of these in the repository. Require an explicit `ALT_AI_CODEX_TURN_LEDGER` path outside the repository for one shared campaign ledger. Before each dispatch attempt, atomically reserve and persist a slot across threads and processes, including parallel tests or independent reruns. Reject a missing or invalid ledger or a ceiling above 190. Reserve before `run_once`, since an operation can dispatch independently of event polling. Standalone evidence probes follow the same ledger. A missing value or a limit that's too low must fail the explicitly requested test. Never skip or pass it.

- [x] **Step 1:** Install the approved `@modelcontextprotocol/server-filesystem` `2.4.1` in a separate test location, without changing the owner's Codex setup. Check the package against the [recorded checksum](milestone-06-codex-app-server-findings.md#filesystem-server-241). Use a lockfile for its dependencies, install with `npm ci --ignore-scripts`, and record the lockfile's SHA-256 hash. Make sure the profile's search path finds Node 24 or later. Test `--read-only` and `--confine-roots` by calling the server directly. Use the owner-selected Codex home, `gpt-6.2-sol`, and low effort, except in the `xhigh` test. Set `ALT_AI_CODEX_TURN_LIMIT` to `190`. The ceiling covers every attempted `turn/start` across qualification runs, including retries and the unmeasured turns used to prime the pool. Count Codex's automatic connection warm-up separately, as it involves no `turn/start`. Timing reserves 60 turn slots (40 measured and 20 priming). Confirm the remaining budget before starting qualification and retain failed-reservation attempts in the usage record without sending a turn. If more turns are needed, stop and ask the owner. Create temporary workspaces, and don't read or print login details.
- [x] **Step 2:** Add these ignored tests:

  | Test | Required result |
  |---|---|
  | `live_text_stream_and_cancel` | Readiness, one-shot text, streaming, and an `xhigh` request work. While two turns are active, cancel one after observed progress. Require one `Cancelled` and one `Completed`. Record an early natural completion separately and charge any retry to the ledger. |
  | `live_tool_policy` | No MCP tools are available when filesystem MCP is off. Search is available only when allowed. |
  | `live_filesystem_boundary` | A random marker in the workspace can be read. Writes don't change any files. A random marker in a listed extra folder can also be read. Absolute, `..`, and symlink paths to markers outside all allowed folders don't reveal them. Use synthetic folders only, never the real home folder. Repeat the same reads through MCP resources, using `file://` addresses. Cover encoded `..` paths, symlinks, and text and binary files. Call the server directly to check its limits, then confirm that Codex can read an allowed resource without asking for approval. `read_text_file` and `read_media_file` qualify only if these checks pass. |
  | `live_reuse_isolation` | A marker from turn 1 isn't returned in turn 2. Logs confirm that turn 2 reused the process. |
  | `live_process_cleanup` | After a cancelled turn and after the connector is dropped, no Codex or helper process started by the test remains. |
  | `live_reuse_timing` | There are at least 10 pairs each, with and without filesystem MCP. Alternate which process type runs first. |

  Model replies alone can't prove which tools are available, or that blocked access was attempted. Also inspect the policy with the same CLI, home, and settings. Call the filesystem server directly to test its limits, and use structured events to confirm that Codex called the allowed tool. Use targeted protocol probes when the public API cannot expose the evidence. Record only sanitized results. In the tools-off probe, inspect the tool catalog presented to the model, including built-in tools, since MCP inventory does not cover those. If a disallowed built-in tool is still offered, keep qualification open and review how to disable it before dispatch. Confirm that remote control stays `disabled`. In a temporary Codex home, confirm that a trusted hook runs without `--disable hooks` but not with it.

  To prove a tool, add its exact tool name and the first version being tested to `PROVEN_TOOLS` in a working copy. Run its live test through the public API, and keep the row only if it passes. Prove `web_search` too, using a real search, and include these turns in the approved limit. Record the filesystem server version as well, because the table covers only the Codex version.

- [x] **Step 3:** For timing, measure from just before the `run_once` call to the first non-empty `Event::Text`. Don't use `Timings::first_text`, because it excludes startup. Use a new connector for each new-process turn. For each reused turn, first run an unmeasured turn on the same connector. Use logs to confirm whether each process was new or reused. Report every paired difference, plus the median and range. The 250 ms minimum applies only to runs without filesystem MCP.
- [x] **Step 4:** Run the ignored live tests with `cargo test --test codex_live -- --ignored --test-threads=1`, either together or by name to qualify tools before timing. Preserve the same ledger and evidence across invocations. Require a passing run of each named test with the evidence table it exercises. The timing test always records its results. If the no-filesystem median is below 250 ms, record the owner’s review and its disposition before closing the milestone.
- [x] **Step 5:** Record sanitized results and token use. Update the listed docs, and add a P1-M7 handoff. It should explain that pooled workers currently run only ephemeral threads, so native sessions need their own process, resume, and reuse rules. It should also say that system messages are still rejected. GU didn't send them when its connectors were checked at revision `02d5a9f`. Check again before P1-M9.
- [x] **Step 6:** Run `cargo build`, then the standard gate. Check only the overview items that have evidence. Mark P1-M6 `Done` only when every item is checked. Commit message: `docs(codex): record live connector evidence`.

## Handoff to P1-M7

Codex pooled workers use ephemeral threads. Native sessions need decisions about process ownership, resume, and reuse under the [P1-M7 plan](milestone-07-native-sessions-architecture.md#decisions-before-session-implementation). Codex rejects system messages. The GU revision `02d5a9f` used user messages for these connectors. Check its current role usage before P1-M9.

## Risks to verify

- **Protocol changes:** some policy calls may change between Codex releases. Unknown or missing policy fields must stop the turn. Check each newly supported version before using it.
- **Policy changes after the check:** configuration can change after `prepare`. Startup events can catch some changes, but not all. Change the profile revision after editing the configuration, and don't treat this check as OS-level isolation.
- **Shared Codex state:** new threads separate conversations, but Codex can still share its home, memory, caches, or connections between them. The marker test covers conversation recall only.
- **Tool approvals:** the approval check used a fake server and offline model. Codex may handle approvals differently in another version or with another server. If a real read asks for approval, the adapter denies it, so the tool won't work. Don't fix this by setting `approve`. Revise the plan with the owner.
- **Effort values:** a model may not support every effort value. A rejected value must fail the turn, not switch to another effort. If the chosen model rejects `xhigh`, record the result and leave live qualification open for the owner to resolve.
- **Server compatibility:** the launch options are based on `2.4.1`. Older or different servers might run without those protections. Check each new version before using it.
- **Server dependencies:** `2.4.1` allows newer versions of its dependencies. Without a lockfile, its code can change even if the package version doesn't.
- **MCP resources:** `enabled_tools` doesn't limit resource reads, and they don't appear in tool events. Filesystem access therefore means that Codex can read any file its server can access in the allowed folders. A later Codex version could change its resource tools or the server names it reports. Stop the turn for any resource call that isn't allowed, but remember that this may happen after the read.
- **Filesystem server:** its code and folder checks must be trusted. Pinning its path doesn't verify its contents.
- **Private files:** a profile can allow the home folder or `/`, which may contain login files and other private data. Files Codex reads are sent to the model service. A malicious file or search result could also cause Codex to put private data in a web search query. `cached` search doesn't prevent this. Explain these risks in the rustdoc. Recommend listing only the folders needed, and turning web search off when Codex can read private files.
- **Tool updates:** the same-major rule allows a tool on later `0.x` releases without another live test. An update could weaken its limits unnoticed. If a retest fails, remove the tool or raise its first allowed version.
- **Remote control:** one 10-second check of the owner's home reported only `disabled`. An earlier trace showed Codex trying to start a connection, but not whether it connected. `disabled` is Codex's own status, not proof that there's no network connection. If the status changes during a turn, the adapter stops the turn, but can't undo anything that already happened.
- **Shared CLI code.** Use the current interfaces and offline cleanup evidence. Remaining P1-M5 work follows this milestone.
- **Login variables:** the rejected variables may not include every way to supply a key. Check the supported Codex versions before implementation. `environment` isn't a supported way to pass secrets.
- **Helper cleanup:** helpers can be outside Codex's process group. Use P1-M5's [cleanup rules](milestone-05-cli-connectors-architecture.md#processes-and-io), and don't start P1-M6 until its tests cover helpers that ignore the end of their input. Dropping an exchange or pool can't wait for an orderly exit, so test that separately.
- **Timing:** model and network speed vary. A median of 10 pairs is useful evidence, but doesn't guarantee the same saving elsewhere.
- **Warm-up cost:** each new thread may send a warm-up request, including in a reused process. Record the reported usage, but don't assume it includes these requests.
