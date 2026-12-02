# Claude Code verification

Status: Active

Initial direct print-mode stream JSON probes used Claude Code `2.1.332` and the reported model `claude-opus-5-5`. [P1-M5 candidate checks](#p1-m5-launch-and-readiness) used a different launch on `2.1.333`.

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

## P1-M5 launch and readiness

On 2026-12-02, Claude Code `2.1.333` reported its version in a cleared child environment with `PATH`, `HOME`, and `DISABLE_AUTOUPDATER=1`. In that environment, `claude auth status` exited `1` with `loggedIn: false`. Adding `USER` did not change the boolean. The same auth check returned false outside the restricted shell.

The [P1-M5 print launch](../milestone-05-cli-connectors-architecture.md#claude-launch) with model `claude-opus-5-5` and a synthetic stdin prompt produced an init with empty `tools` and `mcp_servers`. It exited `1` with a matching result containing `is_error: true`, `terminal_reason: api_error`, and a null `api_error_status`. The candidate's public-API smoke test passed transport readiness and failed authentication readiness, so the test submitted no prompt. Earlier success on `2.1.332` covers a different launch.

A separate loopback fake-model probe used the same flags and two synthetic environment overrides for the API endpoint and credential. It reached the fake model once, delivered a text delta, and exited `0` with `is_error: false`, `terminal_reason: completed`, and `stop_reason: end_turn`. The CLI sent `!{touch prompt-fired}` literally and created no sentinel file. A project hook did not run, and a marker in `CLAUDE.md` did not reach the fake model. Init reported zero tools, MCP servers, and skills. Init also carried six plugin and four agent metadata entries, which this probe did not qualify. This evidence covers the launch and wire shape with a fake model.

A second fake-model run sent direct `SIGINT` to the CLI leader after the first text delta. Claude exited `0` after a matching result with `is_error: true`, `terminal_reason: aborted_streaming`, and a null `stop_reason`. This establishes the current direct-interrupt marker for text in the fake-model probe.

The built-in connector registration still requires authenticated live text, cancellation, and the tools-off checks. No core or optional tool has qualified for the proven-tools table.

A requested rerun on 2026-12-02 passed transport readiness and again failed authentication. It stopped before submitting a prompt.

### Login environment correction

A follow-up on 2026-12-02 isolated the missing variable. With the same Claude Code `2.1.333`, home, workspace, and cleared environment, `claude auth status` reported `loggedIn: false` both with `USER` absent and with an incorrect value. Adding only the correct `USER` restored `loggedIn: true` with `authMethod: claude.ai`. Removing it reproduced the failure. Claude Code normally stores macOS credentials in Keychain. [Claude Code authentication documentation](https://code.claude.com/docs/en/authentication#credential-management).

The caller now supplies the short login account name in `CliConfig::environment["USER"]` in the live smoke test. The fake CLI regression checks readiness with and without the explicit value and verifies that the print child receives it. The connector uses the caller-supplied environment for both invocations.

With that profile, live transport and authentication readiness passed. The synthetic one-shot request reached the model API with the planned flags on `claude-opus-5-5` and separately on `sonnet` (resolved as `claude-sonnet-5-5`). Both returned a structured HTTP 429 mapped to `Failed` with `RateLimited`. Neither run reached streaming. Authenticated inference and the subsequent qualification checks remain open.

### Streaming and the live usage limit

On 2026-12-02, an authenticated Opus streaming request emitted no text deltas. Claude Code reported `rate_limit_event` with status `rejected`, type `seven_day`, and reset timestamp `1796187600` (2026-12-02 14:00 KST). Its terminal reported `api_error_status: 429` and the CLI exited `1`.

The installed CLI emitted a text delta while a loopback fixture held back the final server events. The public-API smoke test also passed its streaming and one-shot requests through the installed CLI and a loopback fixture using a synthetic test credential. The offline regression `streams_before_the_cli_writes_its_result` holds the fake CLI's result until the caller receives the first text event. Live Claude streaming remains unverified while the usage limit blocks inference.
