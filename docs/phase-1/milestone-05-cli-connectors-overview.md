# P1-M5 — CLI supervision, Qwen Code, and Claude Code overview

Status: Active

Add Qwen Code over ACP and Claude Code in print mode behind the existing connector API, first without tools and then with allowlisted tools. Tools stay off until live tests prove their limits. See the [architecture plan](milestone-05-cli-connectors-architecture.md) for the design and the owner's decisions.

## Intent

Callers get the same one-shot, streaming, cancellation, and readiness behavior from both CLIs that Ollama already provides. Text-only use covers the calls GU makes today. Tools let other applications read files, use the web, edit files, and run commands. The profile controls that access.

It would be a failure, even with every request working, if:

- A profile with no allowed tools can still use one.
- A tool gets past its stated limits without an explicit, documented exception.
- A cancelled operation leaves commands running.
- The plan treats unproven provider behavior as fact.

## Scope

In scope:

- Text requests, streaming, cancellation, and readiness checks that run no inference, on both routes.
- Each CLI's own login or configuration. `alt-ai` passes no secrets to either CLI.
- Exact tool names in `allowed_tools`, and a table of proven tools in each adapter.
- Four kinds of tool access: reading files, using the web, editing files, and running commands.
- Tool activity events without arguments or output.
- An explicit opt-in for Qwen commands, which run without the network and login limits.
- Process supervision fixes, including the [shutdown problem and helper cleanup](milestone-06-codex-app-server-design-notes.md#before-p1-m6) needed by P1-M6.
- Offline tests with fake CLIs, and opt-in live tests.

Out of scope:

- Passing resolved secrets to any CLI. P1-M6 sets the detailed profile rules for Codex.
- Application approval of individual tool calls, and tool arguments or output in events.
- MCP servers, hooks, plugins, skills, subagents, and background commands.
- Tool name patterns, such as `Bash(git *)`.
- System and assistant messages on these two routes.
- Sessions, resume, compaction, structured output, and image input. P1-M7 covers verified capabilities.
- An `alt-ai` sandbox or command runner, and reusing CLI processes between operations.

## Sequence

Run the affected tests as each implementation stage lands. Run the full Cargo gate in the final stage. Stage 1 establishes provider evidence before adapter implementation.

1. **Check the CLIs.** Record startup, text, tools-off, and protocol evidence for each route. Apply the failure action for each check. Shared work can proceed while independent provider checks are pending.
2. **Shared work.** Fix supervision, then add the CLI pipe, profile rules, tool events, and denial handling.
3. **Claude text.** Add the adapter with an empty table of proven tools.
4. **Qwen text.** Add the adapter with an empty table of proven tools.
5. **File reads.** Prove and enable the read and search tools on both CLIs.
6. **Web.** Prove and enable the web tools on both CLIs.
7. **Edits.** Prove and enable the edit tools on both CLIs.
8. **Commands.** Prove Claude commands under the full limits. Enable Qwen commands through the opt-in.
9. **Finish.** Complete the live evidence, docs, and gate.

P1-M5 isn't Done until every stage passes on both CLIs. That means every [core tool](milestone-05-cli-connectors-architecture.md#candidate-tools) must pass. An optional tool that fails stays off and doesn't hold up the milestone. The network and login limits don't apply to Qwen commands. If any other core tool can't pass, it stays off, and the owner decides what happens to the milestone.

Completion requires the offline Cargo gate, live text checks on both adapters, and qualifying live evidence for every core tool. The [proven-tools rule](milestone-05-cli-connectors-architecture.md#proven-tools) defines which versions can use an enabled tool. Record inconclusive probes and keep the candidate tool disabled.

## Completion checklist

CLI checks:

- [ ] Every [stage 1 check](milestone-05-cli-connectors-architecture.md#stage-1-checks) has a recorded result with the CLI version, command, and sanitized output. Failed and unclear checks went to the owner, and their decisions are in the [changelog](changelog.md).

Supervision (offline):

- [ ] A test reproduces the `EPERM` shutdown problem with a child that has exited but hasn't been reaped. After the fix, shutdown reaps that child, still stops any remaining helpers, and still reports real permission errors.
- [ ] Tests cover observed helpers after normal exit, crash, forced stop, and exchange drop. They include a helper in another process group that ignores stdin closure. The awaited cleanup path reports `CleanupFailed` if an owned process remains or its exit cannot be verified. See the [process rules](milestone-05-cli-connectors-architecture.md#processes-and-io).
- [ ] Interrupting Claude targets the unreaped CLI leader. Cleanup skips stale descendant identities. Tests cover both cases.
- [ ] A prompt larger than the pipe buffer can't deadlock with CLI output. Dropping `next()` during a partial write loses no data and never sends the prompt twice.
- [ ] No prompt bytes are written before the first poll of `next()`. A stop before dispatch is `Cancelled`. A failed open is `Rejected`. An unconfirmed dispatch after the first poll follows the [finalization rules](milestone-05-cli-connectors-architecture.md#finalization).

Profiles and API (offline):

- [ ] For Claude and Qwen, a profile with `credential` set or a [blocked variable](milestone-05-cli-connectors-architecture.md#profile-rules) in `environment` returns `InvalidProfile` without starting a process or calling the resolver. The rules don't change for Codex.
- [ ] The Qwen opt-in returns `InvalidProfile` on any other provider. A Qwen profile that allows its command tool without the opt-in also returns `InvalidProfile`. Changing the opt-in changes the profile scope.
- [ ] If a tool-enabled profile's workspace contains a CLI login or configuration directory, or is inside one, it returns `InvalidProfile`.
- [ ] Messages with a system or assistant role return `InvalidRequest` on both routes before admission.
- [ ] An unknown, unproven, or patterned tool name is `rejected` with `ToolUnavailable` before the prompt is sent. So is a proven tool on an older version, new major, or unreadable version. A later release with the same major is accepted. Version tests cover Qwen `0.x`.
- [ ] `check` reports table eligibility without running inference. Tests cover each value of the new `tools` stage. Opening a Qwen operation also verifies the actual session tool list.
- [ ] Tool events contain only names listed in the profile. No event, diagnostic, log, or formatted value contains a tool's arguments, output, or paths, or a tool name that isn't in the profile. Log-capture tests fail if they capture nothing.
- [ ] A denied call doesn't run. The model continues, and the result can be `Completed` with `ToolDenied`. A blocked tool that runs anyway stops the operation with `ToolViolation`, which prevents `Completed`.
- [ ] An approval request is allowed only if its name is in the profile and the adapter confirms that the call meets that tool's limits. Tests cover unknown methods, missing fields, another session's ID, paths outside the workspace, and no one-time allow option. The adapter never chooses an "always allow" option.

Adapters (offline):

- [ ] Fake-CLI tests assert the exact arguments, working directory, and environment. Prompts reach the CLI only through stdin and can't change how it starts.
- [ ] Tests cover every row in the [Claude](milestone-05-cli-connectors-architecture.md#claude-outcomes) and [Qwen](milestone-05-cli-connectors-architecture.md#qwen-outcomes) outcome tables, including split UTF-8, additive events, wrong IDs, duplicate terminals, and EOF before a terminal.
- [ ] Claude completes only after a matching successful result and exit code `0`. An unexpected tool or MCP server in its init record stops the operation with `ToolViolation`.
- [ ] Qwen gets no prompt until its handshake, tool list, MCP state, approval mode, and effective model all match. A missing, failed, or unreadable check is `rejected`.
- [ ] Cancellation tests cover a provider-confirmed stop, a completion that wins the race, and an unconfirmed stop. Tests verify Qwen withdraws queued allow replies and closes input after a partial allow write.
- [ ] Finalization tests cover `ToolViolation` with valid and invalid terminals, and retain both tool and cleanup diagnostics when both occur.
- [ ] Optional capabilities stay `Unknown` on both routes, and requests that need one return `CapabilityUnavailable`.

Live text evidence, using synthetic input and disposable workspaces:

- [ ] On each route, a readiness check, a one-shot request, and a streamed request pass through the public API. Streaming delivers text before the final outcome.
- [ ] Both CLIs run from the exact child environment in the plan. The evidence records which extra variables, such as `USER`, the caller must supply.
- [ ] Each route cancels an active response, records whether the provider confirmed it, and leaves no process running.
- [ ] With `allowed_tools` empty, requests for file, web, edit, and command access have no effect on either CLI. Configured MCP servers and hooks don't start.
- [ ] Prompts that start with `/`, or contain `@path` or `!{command}`, reach the model as literal text, or the route rejects them before sending them.

Live tool evidence:

- [ ] Every core tool passes its [proof](milestone-05-cli-connectors-architecture.md#proof-for-each-tool) on its CLI. Every optional tool has a recorded result, and stays off if it fails. The record lists the version and date. The adapter's table lists that version for each tool that passed.
- [ ] On each CLI, the model continues after a denied call, and the app sees `ToolDenied`.
- [ ] After a Claude or Qwen command run is cancelled, times out, or has its CLI killed, independent process observations confirm that the commands and helpers exited. Background commands are refused. A surviving helper leaves the command tool unqualified.
- [ ] Qwen commands run only with the opt-in. Both the evidence and the rustdoc say that they can use the network and read any file the user's account can read, including logins, and that the profile's other tool limits can't contain them.

Documentation and gate:

- [ ] Rustdoc covers the new public types, the opt-in's risk, what a tool event proves, and what `ToolDenied` and `ToolViolation` mean.
- [ ] The [Claude](evidence/claude-code.md) and [Qwen](evidence/qwen-code.md) records, [fixture inventory](evidence/offline-fixtures.md), README, [architecture](../architecture.md), and phase status describe what works and the known gaps. The plan hands off to P1-M6.
- [ ] No dependencies were added, or the owner approved them and their licenses are recorded.
- [ ] `cargo build` passes.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes without provider access. Live tests run only when requested.
