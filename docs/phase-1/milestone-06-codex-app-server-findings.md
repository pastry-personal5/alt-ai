# P1-M6 — Codex App Server findings

Status: Archived

Startup, MCP, web search, and process reuse results that inform P1-M6. Decisions and proposals are in the [design notes](../archive/milestone-06-codex-app-server-design-notes.md), and earlier measurements are in the [Codex evidence](evidence/codex.md#startup-and-mcp).

## Summary

1. A warm process reached first text sooner than a new one, even with MCP off. The median gain per round was 1.43 s with MCP off and 0.81 s with the defaults.
2. Turning MCP off controls which tools can run. It didn't make a new process faster in these tests.
3. With MCP off, a new process takes about 1 s before it starts its model connection. A new thread in a warm process takes about 40 ms. The cause isn't confirmed.
4. By default, a new process can leave a slow MCP server out of the first turn. This happened in all five measured turns.
5. A filesystem MCP server added no measurable delay in a new process, even with `required=true`. In a warm process, `required=true` added about 0.35 s per thread.
6. Local MCP servers run outside Codex's command sandbox, so a read-only Codex sandbox doesn't limit a filesystem server.
7. Cached web search added no clear startup delay, but used about 2,500 more input tokens per turn.

## Test scope

All checks ran on the reference Mac with Codex CLI `0.172.0` on 2026-12-01. Real-home checks used the authenticated profile `codex-local-r1`, which starts four MCP servers by default: one stdio and one HTTP server from user configuration, one from apps, and one from a plugin.

Every run used `--disable shell_tool --disable unified_exec`, an empty temporary workspace, and ephemeral threads with a read-only sandbox and approval policy `never`. In this document, "MCP off" means `--disable apps`, `--disable plugins`, and `enabled=false` for each configured server.

## Real turns

Each turn asked `gpt-6.2-sol` for a one-word reply at low effort. The main comparison ran five rounds, and each setup ran once in each position. Warm processes started a thread and then had about 5 seconds to finish starting, but hadn't run a turn before round one. Each warm turn used a new thread.

New-process times start at process launch, and warm times start at `thread/start`. Values are medians of five turns, with the range in parentheses.

| Setup | Until the `turn/start` response | First text | Input tokens |
|---|---|---|---|
| New process, defaults | 113 ms | 3,091 ms (2,792–3,520) | 17,759 |
| New process, MCP off, cached search | 109 ms | 3,333 ms (2,812–3,698) | 16,617 |
| New process, MCP off, search off | 108 ms | 3,098 ms (2,726–4,081) | 14,090 |
| Warm process, defaults | 41 ms | 2,157 ms (1,986–2,823) | 20,153 |
| Warm process, MCP off, cached search | 39 ms | 2,002 ms (1,786–2,619) | 16,617 |

The `turn/start` response arrives before the MCP wait ends, so it can't be used to measure startup delay.

First-text differences within each round (positive means the second setup was faster):

| Comparison | Median | Range |
|---|---|---|
| New defaults, then new with MCP off and cached search | −256 ms | −906 to 336 ms |
| New with cached search, then new with search off (MCP off in both) | 86 ms | −383 to 449 ms |
| New, then warm (defaults) | 806 ms | 268 to 1,423 ms |
| New, then warm (MCP off, cached search) | 1,433 ms | 193 to 1,696 ms |

- In all five new default turns, Codex left out one optional server 1,042–1,100 ms after `thread/start`. No warm default turn logged an omitted server.
- With MCP off, no MCP startup events appeared in these turns.
- The main comparison and the five-turn script check used 511,426 input tokens, 245,248 of them cached. All 30 turns completed with no tool calls, hooks, or approval requests.
- Six more turns were used for tracing. Four came from a trace that stopped before the delay and didn't help explain it. Token use for these six wasn't totaled. In total, 36 real turns were sent, and all completed.

## New-process delay

One useful trace was recorded for a new process and one for a warm process, both with MCP off and cached search. Each also ran a turn. Times start at process launch for the new process and at `thread/start` for the warm one.

| Event | New process | New thread in a warm process |
|---|---|---|
| Model connection warm-up starts (`startup_prewarm`) | 76 ms | 38 ms |
| Model WebSocket setup starts | 1,093 ms | 42 ms |
| WebSocket connected | 1,457 ms | 361 ms |
| Warm-up ends | 1,859 ms | 903 ms |

The [filesystem MCP runs](#filesystem-mcp) sent no turns, but also recorded when WebSocket setup started. Times start at process launch for new processes and at `thread/start` for the second thread. Values are medians of eight runs, with the range in parentheses.

| Setup | New process | Second thread, same process |
|---|---|---|
| MCP off | 1,029 ms (951–1,161) | 37 ms (32–41) |
| Filesystem, optional | 1,015 ms (908–1,074) | 41 ms (34–42) |
| Filesystem, `required=true` | 1,008 ms (927–1,192) | 406 ms (391–425) |
| All four default servers | 986 ms (892–1,277) | 46 ms (38–49) |

In new processes, the delay was about 1 s in every setup, so MCP doesn't explain it. In a warm process, `required=true` delayed WebSocket setup until the filesystem server was ready.

In the new-process trace, WebSocket setup began 3 ms after an earlier HTTP connection became idle. Codex may have been waiting for that request, but the trace doesn't identify the request or prove that it caused the delay. The new-process MCP wait overlaps this delay, which may explain why turning MCP off didn't help.

The warm-up sends a request to the model service after `thread/start`, even if no turn follows. Earlier real-home checks without turns probably sent these requests too. Whether they count toward usage is unknown.

The trace also shows App Server trying to start a remote-control connection. Whether it connected wasn't checked.

## Filesystem MCP

These runs sent no turns. They measured when the model connection warm-up ended, starting at process launch for new processes and at `thread/start` for the second thread. In both filesystem setups, only the configured stdio filesystem server was on. It ran through `npx`. Values are medians of eight runs, with the range in parentheses.

| Setup | New process | Second thread, same process |
|---|---|---|
| MCP off | 1,663 ms (1,470–1,818) | 620 ms (498–984) |
| Filesystem, optional | 1,636 ms (1,496–1,876) | 652 ms (553–918) |
| Filesystem, `required=true` | 1,651 ms (1,592–1,822) | 974 ms (856–1,037) |
| All four default servers | 1,664 ms (1,491–1,835) | 636 ms (525–926) |

- In a new process, the filesystem server was ready about 450 ms after launch. With `required=true`, the median `thread/start` response time rose from 35 ms to 394 ms. This overlapped the longer connection delay, so the warm-up didn't end later.
- With `required=true`, the server also restarted for the second thread, where the response took 403 ms.
- When the server was optional, the second thread reported no server startup. This fits Codex's [lazy stdio startup](https://learn.chatgpt.com/docs/extend/mcp), which uses a cached tool list. Its first tool call may have to start the server.
- The server offered 10 tools marked read-only and 6 that weren't. The writable tools were `append_file`, `copy_file`, `create_directory`, `edit_file`, `move_file`, and `write_file`. The server supplies these labels, so they aren't a security boundary.
- The `npx -y` command didn't pin a package version. The server was allowed to use three folders outside the user's home folder. Neither of the Codex home directories checked was inside them.
- One disabled server still appeared in `mcpServerStatus/list`, but had no tools. A name in that list doesn't mean the server is running.

OpenAI's [MCP security notes](https://learn.chatgpt.com/docs/llms-full.txt) say local stdio servers run outside the command sandbox. Matching the command and arguments doesn't limit what they can access.

## MCP startup rules

These results come from the [earlier real-home and offline tests](evidence/codex.md#startup-and-mcp) and the [Codex MCP guide](https://learn.chatgpt.com/docs/extend/mcp).

- Optional servers share a 1-second wait by default. Servers that aren't ready in time are left out of that turn. Required servers use their own startup timeouts.
- `mcp_optional_startup_grace_ms=0` waits for each server's startup timeout. Shorter waits may leave out more tools.
- Reusing a process can let a new thread use the cached tool list without waiting. In the offline tests, a new process with the same home didn't reuse that list. How long the list stays cached is unknown.
- `-c mcp_servers={}` didn't remove configured servers. Setting `enabled=false` for each one worked through `-c`, and offline through the `thread/start` config. The `apps` and `plugins` features must be turned off separately.

## Process behavior

These measurements come from separate 11-run tests that sent no turns. The first run was a warm-up, and the values are medians of the other 10. Both used `-c mcp_servers={}`, which left all four servers running in the real home.

| Measurement | Empty temporary home, no login | `codex-local-r1` |
|---|---|---|
| Launch to `initialize` response | 19 ms | 41 ms |
| First `thread/start` response | 7 ms | 40 ms |
| Second `thread/start` response | 3 ms | 30 ms |
| Exit after stdin closed | 74 ms | 9 ms |
| Codex process memory | 85 MB | 114 MB |

- With `codex-local-r1`, helper processes used about 90 MB more. This was measured while they were starting, and shared memory may be counted more than once.
- All 22 runs exited after stdin closed, with none reaching the 5-second limit. In six separate real-home runs, all helpers had exited 0.5 seconds after Codex, before any forced stop. These checks didn't cover crashes, a forced stop while helpers were running, or active tool calls.
- These timings don't include the model connection warm-up, so they underestimate how much process reuse can save.

### Shutdown problem

This is a likely problem for P1-M5 to fix. On macOS, sending SIGTERM to a process group whose only member has exited but hasn't been reaped returned `EPERM`. The test used a small Python script, not `ChildPeer`.

The original supervisor could return before reaping the child. The current shutdown path reaps the leader and rechecks the group before deciding whether to report a signal error. The P1-M5 regression reproduces `EPERM` with an unreaped `ChildPeer` on macOS and verifies successful shutdown. Other tests cover genuine permission errors and cleanup of observed helpers in a separate process group. [Offline fixture inventory](evidence/offline-fixtures.md#p1-m5-cases).

## Web search

Built-in web search is a hosted tool, not an MCP server. The [offline checks](evidence/codex.md#web-search) found no startup difference between modes, and the real turns showed no clear difference either. With MCP off, cached search used 16,617 input tokens per turn, compared with 14,090 with search off. The tests didn't run any searches.

## Reference protocol schema

The installed Codex CLI `0.172.0` generated stable and experimental JSON Schemas without starting App Server or sending a turn. The stable schema includes `hooks/list`, `config/read`, `mcpServerStatus/list`, `mcpServer/startupStatus/updated`, `remoteControl/status/changed`, and `thread/unsubscribe`. The separate `remoteControl/status/read` RPC appears in the experimental schema. The plan uses the stable status notification.

The reference schema gives agent messages `commentary`, `partial_answer`, and `final_answer` phases and identifies reroutes with a thread ID, turn ID, and destination model. The source adds each model response's usage to the thread total, which is why a single-turn thread can report cumulative usage even when a tool call requires another response. See the [App Server guide](https://developers.openai.com/codex/app-server/) and [versioned token usage source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/protocol/src/protocol.rs#L2458-L2492).

## Planning checks

These offline checks used temporary homes, no login, a local fake model, and a fake MCP server. Each result comes from one run on Codex CLI `0.172.0`.

| Check | Result |
|---|---|
| `config/read` with the workspace as `cwd` | It listed every configured server, including names with a space or a dot. |
| Nested `thread/start` config that turned off each configured server and added one under a new name | Only the new server started. The turned-off servers had no tools in `mcpServerStatus/list`. The list returned in 2 ms. |
| `enabled_tools` on the new server | The tool left out didn't appear in the status list or the model request. |
| `thread/start` response | It reported the `readOnly` sandbox, approval policy `never`, and the requested folder. |
| Required server that can't start | `thread/start` failed in 7 ms. |
| Required server with a 10-second startup and a 3-second timeout | `thread/start` failed in 3,010 ms. |
| `thread/unsubscribe`, then a new thread in the same process | It returned `unsubscribed`, and the next turn completed. The old thread was still loaded. |
| Close stdin, send SIGTERM or SIGKILL to Codex's group, or send SIGKILL to Codex alone | The helper was in a different process group. One second after Codex exited, it was gone each time. This helper exits when its input closes, so helpers that ignore that are still untested. |

The next checks had the fake model call an MCP tool, with the `read-only` sandbox and approval policy `never`. There was one run per case, and only the tool being tested was in `enabled_tools`. Codex sent no approval request to the client in any case.

| `default_tools_approval_mode` | Tool marked read-only | Tool marked as writing |
|---|---|---|
| Not set | Ran | Blocked |
| `approve` | Ran | **Ran** |
| `prompt` | Blocked | Blocked |

The read-only sandbox and approval policy `never` didn't stop the write tool when the mode was `approve`. With the mode not set, Codex relied on labels supplied by the server.

- `model/list` included the effort values `low`, `medium`, `high`, `xhigh`, `max`, and `ultra` across its 11 models. This didn't check which models support each one.
- Codex lists the `remote_control` feature as `removed`.
- OpenAI's [telemetry docs](https://github.com/openai/codex/blob/main/codex-rs/otel/README.md) say warm-ups use `generate=false` and can send the full input. These docs are from the `main` branch, so they may not match `0.172.0`.

## Owner-requested checks

These checks informed the owner's decisions. They used Codex CLI `0.172.0`.

- **System messages:** a read-only check of GU at revision `02d5a9f` found that each connector request sends one prompt through stdin. Its chat tests include `system` as an invalid role. A search of its Rust and TypeScript code found no system or developer instructions being sent. The working tree had uncommitted documentation changes.
- **Hooks:** these tests used a temporary home with no login, a local fake model, and a harmless trusted hook that created a file. Without the flag, the hook ran in all 3 tests. With `--disable hooks`, `hooks/list` was empty and the hook never ran in any of the 3. This covered one user-level `UserPromptSubmit` hook. Managed, project, plugin, and other event hooks weren't tested.
- **Remote control:** one 10-second run with the owner-selected home sent only startup messages, with no thread or turn. It used the planned launch settings, including `--disable hooks`, with web search off. App Server reported only `disabled`, 41 ms after launch. A temporary home with no login also reported `disabled`. The earlier trace showed an attempt to start a connection, but not whether it connected.

## Filesystem server 2.4.1

The owner chose `@modelcontextprotocol/server-filesystem` `2.4.1`. Its npm package was downloaded and inspected, but not installed or run. The download matched npm's checksum: `sha512-77Az42zbdj97BPS+3d0gGc74BoYxhR/tY1SodV7VjhZRbJt8PTeQtZfPOZncXXOVuUc8rY+BdFgIeaFwo8IzZg==`.

- **Requirements:** it needs Node 24 or later. The reference Mac has `26.8.1`. Its five runtime dependencies use version ranges, so pinning only this package doesn't pin all its code. It has no install-time lifecycle scripts. Its license field says `SEE LICENSE IN LICENSE`, but the package has no `LICENSE` file. It's a separate test tool, not a project dependency.
- **Tools:** its 10 read-only tools and 6 write tools match the names in the [plan](milestone-06-codex-app-server-architecture.md#public-api-and-profile-scope) and the [earlier check](#filesystem-mcp). According to its code and README, `--read-only` removes all 6 write tools.
- **Roots:** older MCP clients that support Roots can replace the folders passed at launch. `--confine-roots` prevents them from adding folders outside those. In a fake-server test, Codex `0.172.0` used the older `2025-06-18` protocol and didn't offer Roots support. The flag still protects against a later change.
- **Arguments:** `--` ends the options, so a folder name can't be read as one. The server skips missing folders with a warning, so the adapter must check them first.
- **Resources:** the server also offers files through the `file://{+path}` resource template. Its code uses the same allowed folders for resources and file-reading tools.
- **Codex resource tools:** Codex offered `list_mcp_resources`, `list_mcp_resource_templates`, and `read_mcp_resource` when `enabled_tools` allowed only `echo_probe`. In one offline test, the fake model called `read_mcp_resource`. The fake server returned the content, and Codex didn't ask for approval. Codex reported an `mcpToolCall` for that server with the tool name `read_mcp_resource`. The real server hasn't been tested this way.
- **Reported resource calls:** more offline checks, with one run each, gave these results. None of them asked for approval:

  | Call | Result |
  |---|---|
  | List or read resources using the adapter's server | Codex reported an `mcpToolCall` with that server's name. |
  | List resources or templates with no server name | Codex reported an `mcpToolCall` with the server name `codex`. |
  | Read from a disabled or unknown server | Codex reported no tool call, and nothing reached a server. |
  | Filesystem server not added, with the configured server turned off | Codex didn't offer any resource tools. |

- **Turning resources off:** OpenAI's [source](https://github.com/openai/codex/blob/main/codex-rs/core/src/tools/spec_plan.rs) has no dedicated setting for these tools. It's from the `main` branch, so it may not match `0.172.0`. The source also mentions an internal tool policy, but no way to set it has been found or tested.

## Limits

- There were only five turns per setup, and model response times varied widely. These results don't predict timings for other models, effort levels, accounts, or networks.
- The warm-up end time approximates when a turn can start efficiently. It doesn't measure first text.
- No real turn used the filesystem server. The [planning checks](#planning-checks) used a fake server, so a real server still needs these checks: an adapter-defined setup, tool filtering, tool calls and approvals, and required-server failures.
- No test covered state shared between threads, simultaneous turns, crash recovery, idle reuse beyond the test period, or Qwen process reuse.
- File changes in the Codex home were tracked only for the first 11 real-home launches. Seven other Codex processes were already running, so any changes can't be linked to a specific process. Log and memory database files changed or appeared, and temporary files were added and removed. `config.toml` and `auth.json` didn't change.
- The test scripts were temporary and aren't in the repository. P1-M6 needs tests that can be repeated.
