# P1-M6 — Codex App Server design notes

Status: Superseded by [P1-M6 architecture](../phase-1/milestone-06-codex-app-server-architecture.md)

Records the owner's P1-M6 decisions and their rationale. The [architecture plan](../phase-1/milestone-06-codex-app-server-architecture.md) turns these into an approved implementation plan. The evidence is in the [findings](../phase-1/milestone-06-codex-app-server-findings.md).

## Decisions

The project owner made these decisions. The [changelog](../phase-1/changelog.md) has the full record.

| Decision | Reason or risk |
|---|---|
| Use a small warm pool. Each process handles one turn at a time and is reused only for the same profile scope and model. This is option B. | It avoids most of the new-process delay without running simultaneous turns in one process. |
| Keep at most 2 idle processes per key and 4 in total. Stop each after 5 idle minutes or 20 turns. | This limits memory and the number of old threads left in each process. |
| If reuse saves less than 250 ms at the median, the owner reviews the pool before P1-M6 is done. | The earlier comparison was small, so the owner will see all the new results before deciding. |
| Allow Codex's warm-up request before the first poll, but no user input or system messages. | Thread startup and policy checks can finish before the turn is sent. A cancelled operation may still have contacted the model service. |
| Use Codex's own login. `alt-ai` passes no secrets. | Tools can't receive a secret that was never passed, and a reused process can't keep an old one. |
| Let a profile turn on read-only filesystem MCP for the workspace and any existing folder it lists by its full path. This includes the home folder and `/`. | This wasn't the recommended option. It's flexible, but can expose login files and other private data to Codex and its model service. |
| Keep filesystem access off by default. To turn it on, a profile must set `filesystem` and allow both `read_text_file` and `read_media_file`. Codex can then also use MCP resources from the adapter's server. | Codex's `enabled_tools` doesn't block resource reads, so limiting file access by tool name would be misleading. Profiles can't allow folder listing without file reading. No extra switch is needed. |
| Reject system messages. | The owner asked to check GU first. Its current connectors send one prompt and no system messages. |
| Always turn off hooks, and check that Codex lists none. | Hooks can run commands outside the tool policy. The flag blocked a trusted hook in testing. |
| Reject turns unless remote control is `disabled`. | A home where it can't be turned off won't work. The check of the owner-selected home reported only `disabled`. |
| Trust a proven Codex tool on later releases with the same major version. | This wasn't the recommended option. It avoids retesting after each update, but a later `0.x` release could weaken a limit unnoticed. |
| Use `@modelcontextprotocol/server-filesystem` `2.4.1` for live tests, installed separately. | The owner chose this version. Their normal Codex setup won't change. A lockfile must also pin its dependencies. |
| Use at most 190 reservations with the owner-selected Codex home and `gpt-6.2-sol`. Use low effort, except in the `xhigh` test. | Each full timing comparison needs 60 reservations. The owner raised the shared limit to cover the revised launch. The 60 timing turns include 20 unmeasured turns that prime the pool. Automatic connection warm-ups involve no `turn/start` and are tracked separately when observable. |
| Keep MCP servers off unless the profile allows them. | This limits which tools can run. It didn't improve speed in the tests. |
| Built-in web search can stay available under the profile's tool policy. | The approved plan uses `cached` or `disabled`. The owner also allowed file access and web search in one profile, despite the privacy risk. |
| Let the caller choose the Codex home. | See [caller-supplied configuration](../architecture.md#caller-supplied-configuration). |

The [architecture](../architecture.md#execution-and-data-boundaries) also requires the adapter to stop before sending a turn if it can't confirm the tool policy.

## Process choice

The owner chose **option B**.

| Option | Benefits | Costs |
|---|---|---|
| A. New process per turn | It has the simplest cleanup, and a crash affects only one turn. | Each turn pays the new-process delay. With MCP off, warm turns reached first text a median of 1.43 s sooner. |
| **B. Small warm pool (chosen)** | It avoids most of the new-process delay. Each process still handles only one turn at a time, so simultaneous turns don't need routing. | It uses more memory and needs rules for limits, health, and isolation. State may carry over between threads. |
| C. One process for simultaneous turns | It uses less memory than several warm processes. | It needs message routing, and one crash can affect several turns. |

The [real-turn comparison](../phase-1/milestone-06-codex-app-server-findings.md#real-turns) had only five turns per setup. The [final campaign](../phase-1/evidence/codex.md#time-to-first-text) repeated the comparison with the finished connector. The owner set a minimum median saving of 250 ms. If the result is lower, they must review the pool before the milestone is done.

The first turn for each key and any extra simultaneous turns can still use a new process. The plan doesn't start processes before requests arrive.

## MCP policy

- `-c mcp_servers={}` doesn't turn off configured servers. The adapter must set `enabled=false` for each one and turn off apps and plugins.
- Servers the adapter adds need their own names. Reusing a configured name could bring in its old settings.
- Check each server's reported tools, resources, and resource templates. Disabled servers can still appear in `mcpServerStatus/list` with an empty inventory.
- Seeing no startup events doesn't prove that every server is off. The plan also checks the tool list.

The [implementation rules](../phase-1/milestone-06-codex-app-server-architecture.md#policy-preparation) are in the plan.

## Filesystem MCP

Only profiles that need this server should enable it. [Local MCP servers run outside Codex's command sandbox](../phase-1/milestone-06-codex-app-server-findings.md#filesystem-mcp), so the server enforces its own folder limit. Untrusted work needs OS-level isolation, which P1-M6 doesn't provide.

```text
profile (workspace, allowed tools, pinned server)
  └─ App Server process, one turn at a time, reused for the same key
       └─ its own filesystem server (workspace + listed folders, read-only tools)
```

- **Pinned server:** use an absolute path to an installed version. Don't use an unpinned `npx -y` command.
- **Readiness:** use `required=true`, so a missing server stops the turn before it's sent. In a warm process, this added about 0.35 s per thread. The connection was still ready about 0.7 s sooner than in a new process. Optional mode saved about 1 s, but a server failure might not appear until a tool call. `startup_readiness="catalog"` hasn't been tested and is deferred.
- **Approvals:** don't set `default_tools_approval_mode` to `approve`. In a [planning check](../phase-1/milestone-06-codex-app-server-findings.md#planning-checks), it let a write tool run despite the read-only sandbox.
- **Folder access:** a profile can list any existing folder by its full path. There are no blocked folders, so the caller must keep private folders out when Codex shouldn't read them. File contents are sent to the model service.
- **Web search:** file access and web search together can expose private data. A malicious file or search result could cause Codex to put private data in a search query. `cached` mode still sends queries to OpenAI. The plan doesn't block this combination. Turn web search off when Codex can read private files.
- **Sharing:** don't share one server between profiles. It would need access to all their folders, plus its own access control.

## Web search

Web search doesn't use the command network proxy or its domain allowlist. Treat all results as untrusted. Cached search added about 2,500 input tokens per turn in the tests. The plan uses the profile's tool policy to choose between `cached` and `disabled`. `live` and `indexed` are out of scope.

## Alternatives

- **Codex `dynamicTools`:** the adapter would handle file access in Rust, with no separate server. The API is experimental, and the adapter would have to handle paths and symlinks safely.
- **Separate Codex home:** this can reduce inherited settings, but needs its own login. Apps and plugins still need to be turned off, and project or managed settings may still apply.
- **Shorter MCP wait:** this may start a turn sooner, but can leave out tools without causing an error. It doesn't meet the policy for required tools.

## Before P1-M6

The [approved P1-M5 plan](../phase-1/milestone-05-cli-connectors-architecture.md#processes-and-io) covers CLI supervision, including the work below. P1-M6 also needs its shared pipe, tool events, denial rules, and diagnostics. P1-M5 should:

- Reproduce the [likely shutdown problem](../phase-1/milestone-06-codex-app-server-findings.md#shutdown-problem) with `ChildPeer`, then fix it and add a regression test. The test should use a child that has exited but hasn't been reaped. The fix must still report real permission errors and stop any remaining helpers.
- Test helper cleanup after a normal exit, crash, forced stop, and dropped exchange. Codex put its MCP helper in a separate process group, so signals to Codex's group don't reach it directly. Include a helper that ignores the end of its input.
