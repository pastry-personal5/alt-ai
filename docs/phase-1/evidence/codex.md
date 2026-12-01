# Codex App Server verification

Status: Active

Live verification of App Server over stdio on Codex CLI `0.172.0` and model `gpt-5.6-luna`.

- Profile `codex-app-server-r1`: authenticated CLI configuration. The server reported `readOnly` and approval policy `never` when creating and resuming the test thread.
- Command shape: `codex app-server --listen stdio:// --disable shell_tool --disable unified_exec -c 'mcp_servers={}'`. The client exchanged newline-delimited RPC records. Later [startup tests](#startup-and-mcp) found that `mcp_servers={}` doesn't turn off configured servers, so these probes don't show that MCP was off.
- Workspace: reference Mac, disposable working directory. The thread persisted to support the restart test. Prompts and the generated image were synthetic.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | In a fresh thread, the assistant text matched the expected marker and a correlated `turn/completed` reported status `completed`. | Verified |
| Streaming | `item/agentMessage/delta` carried provisional text on the matching thread and turn before final completion. The schema probe emitted five deltas and the resumed turn emitted six. | Verified |
| Cancellation | After a text delta, the client sent `turn/interrupt` with both IDs. The server acknowledged it and emitted a correlated `turn/completed` with status `interrupted`. | Provider-confirmed |
| Structured output | `turn/start.outputSchema` requested a required string property with a fixed allowed value. The terminal result was `completed` and the object matched the schema. | Verified |
| Image input | An image data URL carried a generated 32×32 PNG. The assistant matched the visible color and the turn completed. | Verified |
| Native resume | After shutdown, a new App Server process called `thread/resume` with the same thread ID and working directory. The next completed turn recovered the seeded marker. | Verified |
| Compaction | On the resumed thread, `thread/compact/start` emitted `item/completed` with `contextCompaction` and the matching terminal turn with status `completed`. | Verified |

## Startup and MCP

These checks ran on Codex CLI `0.172.0` on 2026-12-01. They didn't send any turns to a real model. However, a later trace found that Codex sends a warm-up request to the model service after `thread/start`, so the real-home checks probably did too. The [P1-M6 findings](../milestone-06-codex-app-server-findings.md) add real turns, startup traces, and filesystem MCP results. These checks support the [process and MCP policy](../../architecture.md#execution-and-data-boundaries).

### Real Codex home

Profile `codex-local-r1` was authenticated and started four MCP servers: one stdio and one HTTP server from user configuration, one from apps, and one from a plugin. These runs sent no turns. The process timings are medians of 10 runs and the readiness timings are medians of 5, each after one warm-up.

| Check | Observation |
|---|---|
| Process start through `initialize` | 41 ms |
| `thread/start` response | 40 ms for the first thread, 30 ms for the second thread in the same process |
| All MCP servers ready after `thread/start` | 1,216 ms for the first thread. On the second, two servers restarted and the last was ready after 1,231 ms. |
| `-c mcp_servers={}` | All four servers still started (one run). |
| `-c mcp_servers.<name>.enabled=false` for both user-configured servers | Both stayed off (one run). |
| `--disable apps` and `--disable plugins`, tested separately | Each turned off its own server (one run each). |
| All four overrides together, without `mcp_servers={}` | No MCP server reported starting during the 4-second check (one run). |

### Offline turn timing

These runs used temporary homes, no login, a local fake model, and a fake MCP server that took 3 seconds to start. Apps and plugins were off. Each time runs from sending `thread/start` to the model request and excludes process startup. The new-process rows are medians of 3 runs.

| Case | Time | MCP tool in the request |
|---|---|---|
| No MCP server, or `enabled=false` through `-c` or the `thread/start` config | 11–12 ms | No |
| Optional server with default settings, with or without `-c mcp_servers={}` | about 1,020 ms | No |
| `mcp_optional_startup_grace_ms=100` | 116 ms | No |
| `mcp_optional_startup_grace_ms=0` or `required=true` | about 3,100 ms | Yes |
| New thread in a warm process that had already listed the tools | 8–16 ms | Yes |

The warm-process range comes from one sequence each for stdio with lazy startup on, stdio with it off, and HTTP. A new process using the same home didn't reuse the tool list. These tests didn't cover MCP tool calls, state isolation between threads, how long tool lists stay cached, or MCP waits during real turns. The [P1-M6 findings](../milestone-06-codex-app-server-findings.md#real-turns) now cover MCP waits during real turns.

### Web search

These runs used the same fake-model setup with no MCP servers. Results are medians of 5 runs per mode after one warm-up.

| `web_search` mode | Process start through `initialize` | `thread/start` to model request | `external_web_access` in the request |
|---|---|---|---|
| Not set (read-only sandbox) | 43 ms | 12 ms | `false` |
| `disabled` | 43 ms | 12 ms | Search tool not sent |
| `cached` | 43 ms | 12 ms | `false` |
| `indexed` | 43 ms | 12 ms | `true` |
| `live` | 43 ms | 12 ms | `true` |

Web search added no measurable startup delay and worked independently of apps and plugins. In a separate check, the only child process seen was a short-lived `zsh`, which appeared in every explicitly set mode, including `disabled`. These runs didn't perform searches or measure their effect on response time, token use, or cost. Later [real turns](../milestone-06-codex-app-server-findings.md#web-search) measured the added input tokens, but didn't perform searches.

OpenAI says cached search is the default, but full-access sandbox settings default to live search. Search doesn't use the command network proxy or its domain allowlist. Treat all results as untrusted, including cached ones. See the [web search guide](https://learn.chatgpt.com/docs/web-search) and [configuration basics](https://learn.chatgpt.com/docs/config-file/config-basic).
