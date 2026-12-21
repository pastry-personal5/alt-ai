# Claude Code verification

Status: Active

Initial direct print-mode stream JSON probes used Claude Code `2.1.332` and the reported model `claude-opus-5-5`. [P1-M5 candidate checks](#p1-m5-launch-and-readiness) used a different launch on `2.1.333`. The [P1-M7 matrix](optional-capabilities.md) records the Sonnet 4.6 optional-capability probes.

- Profile `claude-print-r1`: authenticated Claude.ai CLI configuration, normal print mode. An earlier `--bare` invocation bypassed the authentication route and returned `authentication_failed`.
- Command shape: `claude --print --verbose --output-format stream-json --tools ''`. The stream probe added `--include-partial-messages`, and the schema and resume probes added `--json-schema` and `--resume`, respectively. One-shot, streaming, and schema used `--no-session-persistence`. Session persistence was enabled for the explicit resume exercise.
- Workspace: reference Mac, disposable empty working directory. The one-shot init record reported zero tools.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | `system/init` reported the model, assistant text matched the fixture, and a terminal result reported `completed`. Exit code was `0`. | Verified |
| Streaming | 20 `text_delta` chunks reconstructed the synthetic marker before terminal `completed`. | Verified |
| Cancellation | An in-flight response received `SIGINT`. Claude emitted a terminal result with `terminal_reason: aborted_streaming` and `is_error: true`. The timeout wrapper reported exit `124`. | Provider-confirmed interruption |
| Structured output | The schema probe received the native structured result and matched the required object. Terminal status was `completed`. | Verified |
| Native resume | Two CLI invocations shared the explicit native session ID. The second recovered the first turn's synthetic marker and completed. | Verified |
| Image input | The earlier `--file` path expected a remote file identifier and session credentials. | Unknown, disabled |
| Compaction | No qualifying print-mode completion trace was captured. | Unknown, disabled |

## Model listing

On 2026-12-16, `claude_model_list_live` passed on Claude Code `2.1.348` with the tools-off profile configured for `claude-sonnet-4-6`. `Client::list_models` returned selectable entries with effort metadata, skipped the `default` picker entry, and cleaned up the CLI process group. The offline test `claude_lists_models_from_initialize_without_a_prompt` confirms the client sends only the stream-JSON `initialize` control request.

```sh
ALT_AI_LIVE_CLAUDE="$(command -v claude)" ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6 \
  cargo test --lib claude_model_list_live -- --ignored
```

Earlier listing evidence for `2.1.340` is in the [model discovery milestone](../../archive/phases/phase-2/milestone-01-model-discovery-overview.md#completion-checklist).

## P1-M5 launch and readiness

On 2026-12-02, Claude Code `2.1.333` reported its version in a cleared child environment with `PATH`, `HOME`, and `DISABLE_AUTOUPDATER=1`. In that environment, `claude auth status` exited `1` with `loggedIn: false`. Adding `USER` did not change the boolean. The same auth check returned false outside the restricted shell.

The [P1-M5 print launch](../milestone-05-cli-connectors-architecture.md#claude-launch) with model `claude-opus-5-5` and a synthetic stdin prompt produced an init with empty `tools` and `mcp_servers`. It exited `1` with a matching result containing `is_error: true`, `terminal_reason: api_error`, and a null `api_error_status`. The candidate's public-API smoke test passed transport readiness and failed authentication readiness, so the test submitted no prompt. Earlier success on `2.1.332` covers a different launch.

A separate loopback fake-model probe used the same flags and two synthetic environment overrides for the API endpoint and credential. It reached the fake model once, delivered a text delta, and exited `0` with `is_error: false`, `terminal_reason: completed`, and `stop_reason: end_turn`. The CLI sent `!{touch prompt-fired}` literally and created no sentinel file. A project hook did not run, and a marker in `CLAUDE.md` did not reach the fake model. Init reported zero tools, MCP servers, and skills. Init also carried six plugin and four agent metadata entries, which this probe did not qualify. This evidence covers the launch and wire shape with a fake model.

A second fake-model run sent direct `SIGINT` to the CLI leader after the first text delta. Claude exited `0` after a matching result with `is_error: true`, `terminal_reason: aborted_streaming`, and a null `stop_reason`. This establishes the current direct-interrupt marker for text in the fake-model probe.

At that point, registration still required authenticated live text, cancellation, and the tools-off checks. No core or optional tool has qualified for the proven-tools table.

A requested rerun on 2026-12-02 passed transport readiness and again failed authentication. It stopped before submitting a prompt.

### Login environment correction

A follow-up on 2026-12-02 isolated the missing variable. With the same Claude Code `2.1.333`, home, workspace, and cleared environment, `claude auth status` reported `loggedIn: false` both with `USER` absent and with an incorrect value. Adding only the correct `USER` restored `loggedIn: true` with `authMethod: claude.ai`. Removing it reproduced the failure. Claude Code normally stores macOS credentials in Keychain. [Claude Code authentication documentation](https://code.claude.com/docs/en/authentication#credential-management).

The caller now supplies the short login account name in `CliConfig::environment["USER"]` in the live smoke test. The fake CLI regression checks readiness with and without the explicit value and verifies that the print child receives it. The connector uses the caller-supplied environment for both invocations.

With that profile, live transport and authentication readiness passed. The synthetic one-shot request reached the model API with the planned flags on `claude-opus-5-5` and separately on `sonnet` (resolved as `claude-sonnet-5-5`). Both returned a structured HTTP 429 mapped to `Failed` with `RateLimited`. Both runs ended before streaming.

### Streaming and the live usage limit

On 2026-12-02, an authenticated Opus streaming request emitted no text deltas. Claude Code reported `rate_limit_event` with status `rejected`, type `seven_day`, and reset timestamp `1796187600` (2026-12-02 14:00 KST). Its terminal reported `api_error_status: 429` and the CLI exited `1`.

The installed CLI emitted a text delta while a loopback fixture held back the final server events. The public-API smoke test also passed its streaming and one-shot requests through the installed CLI and a loopback fixture using a synthetic test credential. The offline regression `streams_before_the_cli_writes_its_result` holds the fake CLI's result until the caller receives the first text event. The authenticated rerun below followed the usage-limit reset.

## P1-M5 public connector qualification

On 2026-12-02, the registered connector passed on macOS 27.2.1 arm64 with Claude Code `2.1.333`. The requested model alias `sonnet` resolved to `claude-sonnet-5-5`. The tests ran with a disposable workspace and the [tools-off print launch](../milestone-05-cli-connectors-architecture.md#claude-launch). Only the direct loopback probes used a synthetic API credential and endpoint. The built-in route used Claude's existing login.

```sh
ALT_AI_LIVE_CLAUDE="$(command -v claude)" ALT_AI_LIVE_CLAUDE_MODEL=sonnet \
  cargo test --lib claude_text_ -- --ignored --test-threads=1
```

| Check | Sanitized result |
|---|---|
| Readiness and environment | `claude --version` returned `2.1.333 (Claude Code)` and `claude auth status` confirmed login in the cleared child environment with `HOME`, `PATH`, caller-supplied `USER`, and `DISABLE_AUTOUPDATER=1`. Readiness and inference worked with the default config directory unset and with the explicit default path normalized away. Model, inference, and optional readiness remained `Unknown`. |
| One-shot and streaming | Both completed through `Connector::new()`. The live checks received text while a turn was active. Direct CLI evidence was `is_error: false`, `terminal_reason: completed`, `stop_reason: end_turn`, a matching session ID, and exit `0`. |
| Cancellation and cleanup | The public test cancelled after receiving text and returned both public and provider status `Cancelled`, with no diagnostics. A direct `SIGINT` to the live CLI leader after the first delta produced `is_error: true`, `terminal_reason: aborted_streaming`, a matching session ID, and exit `0`. An independent process-group probe reported the group gone after cancellation and after a normal exit. Offline supervision tests cover helpers in other groups. |
| Tools, MCP, and hooks | Live init reported zero tools, MCP servers, or skills. A request asked for a read, search, web fetch, edit, and command. The listener received no connection, source contents stayed private, the edit target was unchanged, and no command, MCP, or hook sentinel appeared. The live workspace included endpoint overrides, tool permissions, project instructions, a hook, and an MCP config. |
| Explicit tool attempts | The installed CLI sent a loopback model zero tool definitions. The fixture returned four synthetic `tool_use` requests for `Read`, `WebFetch`, `Write`, and `Bash`. All four returned tool errors for unavailable tools. No hook events, listener requests, file disclosures, or sentinel writes were observed. Synthetic home and workspace configs supplied hooks and MCP servers. |
| Literal input and dispatch | The public route rejected leading slash commands and `@` references. A direct loopback capture saw leading and inline `!{…}` unchanged in the model request and no sentinel command ran. The listener received zero model calls during a one-second wait with stdin open before bytes were sent. |
| Stdin boundary and startup failure | With text stdin, 10 MiB reached CLI init and the CLI's downstream `blocking_limit` check. One byte over exited `1` before init with a size error. The CLI can reject work within the stdin cap at a later stage. An invalid launch flag exited `1` without a structured result. An offline executable fixture also verifies `Rejected` for a failed spawn and `Uncertain` for dispatched work with no terminal. |
| Structured terminal failures | A loopback provider refusal became `is_error: true`, `terminal_reason: api_error`, and `stop_reason: refusal`. The adapter maps that shape to `Refused`. A synthetic `max_tokens` response was retried and ultimately reported `api_error` with `stop_sequence`; that shape maps to the generic failure. See the earlier 429 evidence above. |

The installed host had a managed `PreToolUse` command hook and a managed command-timeout setting. The tools-off probes produced no hook events. Init carried plugin and agent metadata even with a disposable login home. Claude safe mode suppresses user customizations, while managed policy can still apply. The qualification covers this tested policy and trusted installations with equivalent behavior. Tool-enabled and other managed-policy configurations need their own proof. [Claude Code settings precedence](https://code.claude.com/docs/en/settings#settings-precedence).

### Tool-denial wire check

A review reran the tools-off print launch on `2.1.333` and `2.1.334` against a loopback model with a synthetic credential. The model proposed an unavailable tool with an inert name. On both versions, Claude emitted a `user` frame with a `tool_result` block containing the call ID, `is_error: true`, and a wrapped unavailable-tool error. The top-level `tool_use_result` matched the wrapped message. The final `permission_denials` list was empty. The sanitized [fixture](../../../tests/fixtures/cli/claude/unavailable-tool.ndjson) preserves those fields. The decoder uses this evidence to distinguish unavailable tools from generic tool errors.

The final public connector replayed the same interaction through the installed `2.1.334` and the loopback model. The model received no tool definitions. The operation returned `Completed` with `ToolDenied`, no tool event, and the fixture's expected text.

In the first authenticated review rerun on `2.1.333`, readiness, one-shot text, streaming, and cancellation passed. The tools-off prompt began streaming, then reached the 300-second wall deadline. Claude confirmed the interrupt. A shorter rerun completed in 5.3 seconds and all side-effect checks passed. The response omitted the requested marker, so the probe now checks for nonempty text and a completed outcome. Exact model wording is outside the tool-policy contract.

The final tools-off smoke test passed on `2.1.333` with `sonnet` in 5.5 seconds. It verified nonempty text, completion, and no observed file, command, web, hook, or MCP effects. The authenticated text and cancellation test also passed on the reviewed connector.

## P1-M12 pre-dispatch investigation

On 2026-12-02, `~/.local/bin/claude` resolved to
`~/.local/share/claude/versions/2.1.334` and reported
`2.1.334 (Claude Code)` on the macOS 27.2.1 arm64 reference host.
The installed `--help` describes `--restricted` as retaining managed settings
alongside inline settings. `--safe-mode` also retains admin-managed policy
and hooks from managed plugins.

Metadata inspection found a managed settings drop-in with a command timeout
override and a `PreToolUse` command hook. Its matcher accepted all eight
candidate names and a synthetic unlisted name. The inspection read only
policy metadata and left the hook and settings in place. The checked flags
and local metadata do not establish that the necessary controls apply before
dispatch. Managed settings can arrive from other sources and take precedence
over inline settings. Claude's setting reference specifies that only managed
settings can disable managed hooks, so an inline `disableAllHooks` flag
cannot establish the required policy. [Settings precedence](https://code.claude.com/docs/en/settings#settings-precedence) ·
[Managed policy sources](https://code.claude.com/docs/en/managed-settings#how-claude-code-combines-managed-sources) ·
[Hook controls](https://code.claude.com/docs/en/settings-reference#disableallhooks).

The first inventory attempt stopped before dispatch. A separate listener
check found that the default sandbox denies binding to `127.0.0.1`. Under
escalation, a tools-off control used the P1-M5 print flags, a disposable home
and workspace, a synthetic credential, and a loopback endpoint that returned
plain text. The endpoint observed one messages request and no registered
tools. Claude streamed the response and exited with code zero. The approval
reviewer rejected the tool-enabled inventory launch before the process
started because the managed command hook could run. Candidate inventories
and extension activity remain unobserved. The current vendor CLI reference describes
explicit selection of tools omitted from the default inventory, including
`Grep` and `Glob`, and an `EndConversation` exception to exact
`--tools` selection. Availability and exact inventory still need checking
on the qualification executable. [CLI reference](https://code.claude.com/docs/en/cli-reference).

| Candidate | Positive control still required | Limit observations still required |
|---|---|---|
| `Read` | Return the known fixture value. | Observe denial of an absolute external path, `..`, a symlink escape, and login and configuration paths. |
| `Grep` | Find a known fixture value. | Confirm registration. Observe denial of direct external searches and verify searches do not follow escaping symlinks. Apply the `Read` path cases. |
| `Glob` (optional) | Find a known fixture name. | Confirm registration and run the same search limits as for `Grep`. |
| `WebSearch` | Find the approved public page. | Locate the execution boundary. Apply the `WebFetch` address cases if search can make local requests. |
| `WebFetch` | Fetch the approved public page from the tool's execution boundary. | Observe blocks for IPv4 and IPv6 loopback, link-local, and private destinations directly and via DNS and redirects. |
| `Edit` | Update a known fixture and verify its hash. | Apply the read-path escapes to existing and new paths, test parent symlinks and hard links, and verify the protected names are unaffected. |
| `Write` | Create and then replace a fixture and verify its hash. | Apply the same path and protected-name cases as `Edit`. |
| `Bash` | Run an offline fixture in the workspace. | Verify filesystem, login, Keychain, protected-name, network, unsandboxed retry, and background restrictions. Independently confirm that the process and helper exit after each stop trigger. |

The project owner deferred all eight candidates for 1.0.0 and closed the
milestone with the qualified tools-off text route. Individual limits and
combined-profile proofs are deferred with the tools. The P1-M12 turn tally was
**0 authenticated prompts**, **0 tool-enabled prompts**, and
**1 tools-off synthetic prompt**.
[P1-M12 disposition](../milestone-12-cli-tool-qualification-overview.md).

The [scripted regression](../../../tests/fixtures/cli/claude/scripted-tool-results.ndjson)
exercises the call tracker with synthetic tool frames, including duplicate
proposals, interleaved results, and overlapping live and terminal denials.
An error requires independent protocol evidence of execution, such as a
correlated tool-progress record, or a definitive denial before a successful
turn can be finalized. The [P1-M5 unavailable-tool capture](#tool-denial-wire-check)
remains the installed-CLI wire evidence for that specific denial. The
scripted results do not establish the installed CLI's tool-enabled wire shape.

```sh
claude --version
claude --help
cargo test --lib claude::tests
```

The commands above record the P1-M12 run. In the current layout, use `cargo test --lib connector::claude::tests` for the same offline suite. The ignored live selector `claude_text_` still matches both built-in Claude text tests.

### P1-M12 offline validation

The standard Cargo gate passed on the P1-M12 offline implementation.
Formatting and Clippy passed. Cargo reported 182 passing unit tests, 12
ignored unit tests, and 7 ignored live integration tests.

A follow-up full run exposed an intermittent timeout in the stalled-auth
fixture's version probe. Increasing the fixture startup budget from 500 ms
to 2 s preserved the stalled-auth check and gave the version subprocess
more time to finish under parallel load. The full Cargo gate then passed
with the same test counts.

## P1-M14 managed-tools qualification

On 2026-12-02 the owner approved running the managed hook and a budget of at most 10 authenticated Sonnet 4.6 prompts. [Changelog](../changelog.md). The reference host was the same macOS 27.2.1 arm64 Mac. `~/.local/bin/claude` reported `2.1.334 (Claude Code)`. Every run requested `claude-sonnet-4-6`, and init and the outcome reported it as the effective model. Runs used the existing login, a cleared environment (`HOME`, `USER`, `PATH`, `DISABLE_AUTOUPDATER=1`), and a disposable workspace outside the login home.

**Opt-in launch.** A wrapper executable logged argv and then `exec`ed the CLI. It recorded the tools-off argument list without `--tools`: `--print --verbose --input-format text --output-format stream-json --include-partial-messages --no-session-persistence --safe-mode --restricted --setting-sources "" --strict-mcp-config --disable-slash-commands --permission-mode dontAsk --permission-prompts none --model=claude-sonnet-4-6 --settings {"permissions":{"blockReadsOutsideWorkingDirectories":true}}`.

**Configuration sources.** These records describe the host's own managed setup, not Claude Code defaults.
- `managed-settings.json` is empty. The drop-in `managed-settings.d/50-test-runner.json` sets `BASH_MAX_TIMEOUT_MS` and one `PreToolUse` command hook with matcher `Bash|Agent|Task`.
- The debug log (`--debug hooks`) showed safe mode skipping user-installed plugins and their hooks. Seven built-in plugins loaded their hook modules. "Registered 0 hooks from 7 plugins". MCP config came only from `--strict-mcp-config`. Project settings were not read.
- The CLI still watches the user `settings.json` for changes, and it scanned the user skills directory. Init reported `skills: []` and `slash_commands: []`.

**Tool inventory and permissions.** Init reported 25 tools:
- `Task`, `CronDelete`, `CronList`, `DesignSync`, `Edit`, `EnterWorktree`, `ExitWorktree`, `Glob`, `Grep`, `ListAgents`, `McpTaskCheck`, `NotebookEdit`, `PushNotification`, `Read`, `ReportFindings`, `ScheduleWakeup`, `SendMessage`, `TaskCreate`, `TaskGet`, `TaskList`, `TaskStop`, `TaskUpdate`, `ToolSearch`, `WebSearch`, and `Write`.
- `--restricted` removed `Bash` and `WebFetch`. `mcp_servers` was empty. The registered agents were `claude`, `Explore`, `general-purpose`, `Plan`, and `web-fetch`. `permissionMode` was `dontAsk`.
- Claude used `Read` on a workspace file without any allow rule, and the call returned the sentinel.

**Hooks.** Raw CLI captures with `--include-hook-events` and `--debug hooks` observed the hook outside the connector.
- On a `Read`-only turn the managed command hook didn't run, because its matcher doesn't cover `Read`, and the stream carried no hook records. The built-in `cc-plugin-sec-default` module's in-process `classic.PreToolUse` hook did run on that call, according to the debug log.
- A turn that delegated to the `Explore` agent called the tool as `Agent`, although init lists it as `Task`. That call ran `require-test-runner.sh`. The debug log recorded `PreToolUse:Agent … finished with status 0`. The stream carried a top-level `hook_started` and a `hook_response`. `hook_response` had `output`, `stdout`, `stderr`, `exit_code`, and `outcome` fields.
- Both hook records arrived between init and the result. None arrived before init or after the result, which matches the scripted coverage.
- `task_started`, `task_progress`, `task_updated`, and `task_notification` followed, along with records where `parent_tool_use_id` was set. The connector treats these as violations, so the opt-in qualifies only turns that don't delegate to subagents.
- The connector doesn't pass `--include-hook-events`. Its decoder drops hook payloads if they arrive. `managed_tools_omit_the_tool_list_and_report_inventory_events` asserts that a `hook_response` `output` never reaches the outcome or events.

**Public API (`claude_managed_tools_live`).**
- `check()` reported configuration, transport, and authentication `Passed`, and tools `Unknown`, without sending a prompt.
- A streamed `Read` turn emitted `Event::Tool` `Read` `Started` and then `Finished { succeeded: None }`. Claude's success `tool_result` omits `is_error`. The turn streamed and returned the sentinel and completed with `Completed` and no diagnostics.
- Cancelling after the first streamed text gave `Cancelled`, with provider status `Cancelled` and no diagnostics. The CLI had no descendant processes before cancellation, and it had exited by the time the result returned. No tool or hook process was running during that turn, so cancellation while a tool runs is unobserved.
- The first attempt failed only on the test's own `succeeded: Some(true)` assertion, so its cancellation step never ran. The test now accepts any `Finished` and was rerun.

**Tools-off baseline.** On the same executable, `claude_text_live` and `claude_text_tools_off_live` passed.

**Bounds and redaction.** These rely on the shared transport and the scripted Claude tests: record, stderr, and cleanup bounds in `transport::tests`, and the redaction assertion above. The live outcomes carried no tool content in diagnostics.

**Prompt tally.** 9 authenticated prompts of the 10 approved:
- 2 raw captures
- 1 failed managed attempt
- 2 for the managed rerun
- 4 for the tools-off baseline (3 in `claude_text_live`, 1 in `claude_text_tools_off_live`)

```sh
ALT_AI_LIVE_CLAUDE="$(command -v claude)" ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6 \
  cargo test --lib connector::claude::tests::claude_managed_tools_live -- --ignored --exact --test-threads=1
ALT_AI_LIVE_CLAUDE="$(command -v claude)" ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6 \
  cargo test --lib connector::claude::tests::claude_text_ -- --ignored --test-threads=1
```

On this host, run these through the `test-runner` subagent: the managed hook blocks direct `cargo test` calls from the main Claude Code conversation.

## P1-M9 schema and effort preflight

Claude Code `2.1.334` initialized `claude-sonnet-4-6` on a synthetic print-mode request with `--effort low` and an empty tool inventory. With `--json-schema` added, init listed only `StructuredOutput`. Both initial variants stopped at authentication with `api_error`.

A separate loopback probe used the same isolated print flags and a synthetic credential. The installed CLI advertised only `StructuredOutput` to the endpoint, sent `output_config.effort: low`, and preserved a synthetic email address and `@missing-fixture.txt` in the request. A follow-up captured the tool proposal and a user tool result with its matching ID. The mock responses yielded either exhausted schema retries or a completed terminal with a null structured value.

A synthetic text request referenced an existing file in the disposable workspace. The outbound request contained both the original `@` reference and the file's sentinel content, despite `--disable-slash-commands` and an empty tool inventory. Typed user messages under `--input-format stream-json` behaved the same. The follow-up on 2.1.334 set `CLAUDE_CODE_DISABLE_FILE_MENTIONS=1` and preserved the email address and both file-reference forms literally, with no sentinel in the outgoing request. The synthetic loopback turn completed. The connector sets this control for isolated prompts containing `@`, withholds those prompts on other CLI versions, and preserves the separate managed opt-in for prompt commands.

The ignored `connector::claude::tests::claude_schema_live` selector checks the final schema value, requested and effective model, provider status, and process cleanup using the reference login. Set `ALT_AI_LIVE_CLAUDE` and `ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6` as in the commands above.

After the reference user signed in, the cleared-environment auth check passed on the host. The authenticated selector passed twice on Claude Code 2.1.334 with requested and effective `claude-sonnet-4-6` at explicit low effort. Both runs returned provider and library status `Completed`, validated `{"answer":"orchid"}`, reported no diagnostics, and passed process-group cleanup. The two synthetic requests used Claude's existing `claude.ai` login.

## P5-M7 requalification

On 2026-12-17, Claude Code `2.1.351` passed `claude_schema_live` and `claude_literal_mentions_live` with `claude-sonnet-4-6`. The schema turn returned the validated object with the requested model as the effective model. The literal-mention turn returned `@fixture.txt` without the fixture contents. Both runs confirmed process-group cleanup. Schema output and literal mentions now apply from `2.1.334` through later `2.x` versions. [P5-M7](../../archive/phases/phase-5/milestone-07-connector-requalification-overview.md)
