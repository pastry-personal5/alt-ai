# P1-M6 — Codex App Server overview

Status: Planned

Connect the public API to Codex App Server, using a small pool of warm processes. Callers get one-shot text, streaming, cancellation, and readiness checks, with a tool policy that's checked before each turn. See the [architecture plan](milestone-06-codex-app-server-architecture.md) for the design and tasks.

## Scope

In scope:

- One-shot text requests with one or more user messages, a model override, and a reasoning-effort override.
- A warm pool. Each process handles one turn at a time, with a new thread for each turn.
- A tool policy check before each turn, with other MCP servers, apps, and plugins turned off.
- Optional filesystem MCP, using a pinned server with read-only tools. It can read the workspace and any existing folders the profile lists.
- Web search set to `cached` or `disabled` by the profile.
- P1-M5's tool events and denial rules, with tools allowed from the first Codex version that passed, through later releases with the same major version.
- Codex's own login. `alt-ai` passes no secrets to Codex.
- Codex hooks turned off, and turns rejected unless remote control is `disabled`.
- Readiness checks that don't send turns.
- Offline tests with a scripted App Server, plus opt-in live tests.

Out of scope:

- Native sessions, resume, compaction, structured output, and image input. P1-M7 covers these.
- System and assistant messages. These return `InvalidRequest`.
- Filesystem tools that can write, folders the profile doesn't list, other MCP servers, and OS-level isolation for MCP servers.
- `live` and `indexed` web search, the shell tools, and `dynamicTools`.
- Simultaneous turns in one process, processes started before a request arrives, and public pool settings.
- Automatic retries after `turn/start` is queued.

## Prerequisites

Complete these before implementation starts:

- [ ] P1-M5 is done. This includes the [shutdown and helper cleanup work](milestone-06-codex-app-server-design-notes.md#before-p1-m6) and its shared CLI pipe, tool events, denial rules, and diagnostics. This plan has been checked against the finished code, and the owner has approved any changes in behavior.
- [x] The owner approved the architecture plan, including its [other approved choices](milestone-06-codex-app-server-architecture.md#other-approved-choices).
- [x] The owner decided how to handle the warm-up, login, filesystem access, MCP resources, system messages, hooks, remote control, pool limits, the speed check, tool evidence, and live tests. See the [decisions](milestone-06-codex-app-server-architecture.md#decisions).
- [x] [Pre-implementation checks](milestone-06-codex-app-server-findings.md#owner-requested-checks) covered GU's messages, trusted hooks, and remote control.
- [x] The resolved questions are removed from "Undecided" in `AGENTS.md`, and the decisions are recorded.

The owner has approved a Codex home, model, effort, and 120-turn limit for the live tests. They've also approved `@modelcontextprotocol/server-filesystem` `2.4.1` for a separate test installation in Task 8.

## Sequence

Each task includes its tests and leaves the standard gate passing.

1. Add the filesystem profile settings, request checks, and reuse key.
2. Add the App Server worker and the scripted test peer.
3. Prepare threads and check the tool policy.
4. Run one text turn through the public API, using a new process each time.
5. Add cancellation, provider failures, and protocol failures.
6. Add the warm pool.
7. Add readiness checks.
8. Run the live tests, record the evidence, and update the docs.

## Completion checklist

Offline evidence:

- [ ] `Connector::new()` completes a Codex text request with ordered deltas and the expected model, effort, and usage. Tests cover all four effort values. Commentary isn't included in the answer.
- [ ] `turn/start` is sent only after `next()` is first polled, and only once, even if `next()` is dropped and polled again. No user input is sent earlier.
- [ ] Events for other threads and turns don't affect the result. Events that arrive before the `turn/start` response are handled in order.
- [ ] Large requests don't deadlock while App Server is writing output. Split records, size limits, early EOF, and malformed messages produce the planned outcomes.
- [ ] Cancellation before the first poll sends no turn. After that, it waits for the matching terminal event, including when cancellation and completion race. With no matching terminal event, the outcome is `Uncertain`.
- [ ] Every row in the [terminal table](milestone-06-codex-app-server-architecture.md#terminal-mapping) is covered.
- [ ] Unexpected servers, tools, startup events, sandbox settings, approval settings, models, or folders are rejected before `turn/start`. So are hooks, hook-list errors, a missing remote-control status, and any status other than `disabled`. Server-name conflicts, incomplete checks, and required-server failures are also rejected. An unexpected server or hook that starts during a turn, a change from remote control's `disabled` status, or a disallowed tool that finishes, adds `ToolViolation` and stops the turn. A denied request adds `ToolDenied`, and the turn can still complete.
- [ ] Relative, missing, unreadable, and file paths in `extra_folders` return `InvalidProfile`. Any readable listed folder is accepted, including the home folder and `/`. Folder order, duplicates, and symlinks don't change the scope.
- [ ] Filesystem access is off by default. It works only if the profile sets `filesystem` and allows both `read_text_file` and `read_media_file`. Only the [allowed resource calls](milestone-06-codex-app-server-architecture.md#policy-preparation) can run. Any other resource call adds `ToolViolation`.
- [ ] Invalid filesystem commands, credentials, and rejected environment variables return `InvalidProfile`. Unknown, mismatched, and unproven tools return `ToolUnavailable`. Tool events contain only exact allowed names, with no arguments or output. Changing any process setting prevents process and session reuse.
- [ ] Two simultaneous turns never share a process. Different profiles, revisions, models, filesystem settings, search settings, or stderr limits never share one either.
- [ ] A reused process uses the current operation's record and wire limits. Each new turn gets a new thread, and late events from the old thread are ignored.
- [ ] Only a cleanly completed turn can return its process to the pool. Processes are stopped after a cancellation, failure, server request, denial, tool violation, protocol error, unsubscribe failure, or the last allowed turn.
- [ ] Idle processes have their output read, and are stopped when they exit, time out, send a request, report any remote-control status other than `disabled`, or exceed the pool limit. Dropping the connector or the Tokio runtime leaves none running. The next operation on a new runtime starts a new process.
- [ ] If a reused process fails before its thread starts, one new process is tried. Policy failures and submitted turns are never retried.
- [ ] Readiness checks use their own process, send no turns, and always stop that process. Each stage in the [readiness table](milestone-06-codex-app-server-architecture.md#readiness) is covered.
- [ ] Logs and public diagnostics don't include prompts, output, tool data, credentials, raw errors, account details, or private paths. Tests fail if they capture no logs.

Live evidence, using synthetic input in temporary workspaces:

- [ ] Through the public API, a readiness check, a one-shot request, a streamed request, and cancellation pass. Two simultaneous turns also pass, with one cancelled and the other completed.
- [ ] With filesystem MCP off, no MCP tools are available. With it on, allowed reads work in the workspace and a listed extra folder without an approval request. Writes fail, and the server doesn't offer any write tools. MCP Roots can't add folders. Resource reads of text and binary files work in the allowed folders, but not outside them. Reads outside every allowed folder fail, including paths that use `..` or a symlink.
- [ ] Each tool in `PROVEN_TOOLS` passed its live test on its first listed Codex version. Both web search modes set the expected tool availability. Remote control stays `disabled`. In a temporary home, a trusted hook runs without `--disable hooks`, but not with it.
- [ ] A later turn in a reused process can't recall a marker from an earlier turn. A process that stops after a failed or cancelled turn leaves no Codex or helper processes behind.
- [ ] At least 10 balanced pairs compare a new process with a reused one, both without filesystem MCP. The median saving to first text, measured from the `run_once` call, is at least 250 ms. If not, the owner reviews the pool before the milestone is done.
- [ ] The same comparison with filesystem MCP is recorded. It has no minimum saving.
- [ ] The [Codex record](evidence/codex.md) lists the versions, model, effort, sample sizes, token use, ranges, commands, and sanitized results.

Documentation and gate:

- [ ] Rustdoc explains the filesystem settings, including the opt-in, resource reads that don't appear in tool events, and the risk of exposing private files. It covers combining file access with web search. It also explains that MCP runs outside Codex's command sandbox, web search, process reuse, and when to change the profile revision.
- [ ] The README, [architecture](../architecture.md), [product scope](../product-scope.md), [fixture inventory](evidence/offline-fixtures.md), and phase status describe what works. The plan includes a handoff to P1-M7.
- [ ] `Cargo.toml` and `Cargo.lock` have no new dependencies.
- [ ] `cargo build` passes.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes without provider access. Live tests run only when requested.
