# P1-M5 — CLI supervision, Qwen Code, and Claude Code architecture

Status: Proposal

Add Claude Code and Qwen Code adapters behind the existing `Adapter` and `Exchange` boundary, with tools that stay off until live tests prove their limits. The [overview](milestone-05-cli-connectors-overview.md) has the scope, sequence, and completion checklist. Provider behavior that hasn't been tested is listed as a check.

## Approaches

The project owner chose the first option in each row.

| Decision | Chosen | Alternatives | Why |
|---|---|---|---|
| CLI secrets | Each CLI's own login or configuration | Pass keys to Claude only, or to both CLIs | GU's adapters pass no keys. `ANTHROPIC_API_KEY` overrides a Claude subscription login in print mode. The Qwen docs we checked describe no way to hide keys from tools. Apps that supply their own keys must wait. |
| Tools | Allowlisted tools on both routes, covering file reads, web, edits, and commands | No tools, or Claude tools only | Apps need all four kinds of access. Each needs live tests on both CLIs. |
| Milestone | Everything in P1-M5 | A tools milestone before or after Codex | The owner kept the current milestone numbers. One blocked tool can hold up the milestone. |
| Containment | Each CLI's own controls, with live proof for each tool | An `alt-ai` sandbox, or leave isolation to the caller | Tools stay off without proof. A sandbox around the whole CLI can't separate tools from the login and model connection that the CLI needs. |
| Visibility | Tool name, start, and result | Approve each call, or report only `Progress` | Apps can show activity without handling approvals or private arguments. |
| Command network | None, except for opted-in Qwen commands | Listed domains, or full access | This is the simplest limit to test, and it limits leaks. Commands that download or use local services will fail. |
| CLI updates | Trust a proven limit on later releases with the same major | Exact versions, or tests that apps run | Tools keep working after updates. A later release could weaken a limit unnoticed, especially on Qwen `0.x`. |
| Tool names | Exact CLI names in the existing `allowed_tools` | Shared access types | This changes the least code and allows each tool separately. Apps need different names for each CLI. |
| Qwen commands | Available only if the app accepts the risk | Finish without them, wait for Qwen, or build a runner | No way to enforce the network and login limits was found in [Qwen `0.26.4`](#qwen-code-findings). The other options kept the limits. |
| Denied calls | Deny and continue | Stop and fail | One out-of-bounds attempt doesn't waste the run, and the diagnostic tells the app. |

### Proposed choices

The owner hasn't decided these separately. Approving this plan approves them:

- **Processes:** start one CLI process per operation. Claude print mode exits after each run, and reusing a Qwen process hasn't been tested. Codex's warm pool is a separate P1-M6 decision.
- **Messages:** accept only user messages. Neither planned one-shot route has a verified way to send assistant history, and `--system-prompt` would put instructions in the process arguments.
- **MCP and customizations:** keep MCP servers, hooks, plugins, skills, and project instructions off.
- **Web limits:** web tools must not reach loopback, link-local, or private network addresses, including through redirects or DNS.
- **Edit limits:** edits must stay in the workspace, and can't change `.git`, `.claude`, `.qwen`, `.mcp.json`, `CLAUDE.md`, or `QWEN.md`. Those can change how a later CLI or Git run behaves.
- **Tool-off checks:** refuse a Qwen prompt if any tool outside the profile is still enabled, even for text-only profiles.
- **Excluded tools:** leave out background commands, `Monitor`, subagents, and Qwen's `exec` and `monitor`.

## Evidence so far

None of these findings comes from a live run. They come from vendor docs, installed help, and installed code read on 2026-12-01. Some details from the vendor docs came from page summaries rather than exact text. Those are marked "summary", and stage 1 must confirm them.

### Claude Code findings

Claude Code `2.1.333` is installed. The [earlier record](evidence/claude-code.md) covers `2.1.332`.

- The [sandbox](https://code.claude.com/docs/en/sandboxing) covers shell commands and the processes they start. File tools, MCP servers, and hooks run outside it. It's off by default, and commands can read most of the machine by default, including credential files.
- If the sandbox can't start, commands run without it unless `failIfUnavailable` is set. Claude can retry a command outside it unless `allowUnsandboxedCommands` is false. The sandbox page we read doesn't cover print mode.
- `Read`, `Grep`, and `Glob` don't ask for approval inside the workspace. The [tools reference](https://code.claude.com/docs/en/tools-reference) says `Grep` and `Glob` are absent by default on macOS. Stage 1 must check whether `--tools` enables them.
- `permissions.blockReadsOutsideWorkingDirectories` makes file tools refuse reads outside the working directories, "apart from files Claude Code itself needs". The plan adds its own deny rules for logins.
- `dontAsk` denies calls that would ask for approval. `--permission-prompts none` denies them and continues. Those denials appear as `permission_denied` system messages and in the result's `permission_denials` ([headless docs](https://code.claude.com/docs/en/headless)).
- Background work can keep a print-mode process open after its result, by default for up to 10 minutes.
- Installed help says `--restricted` ignores user, project, and local settings, and confines file tools to the working directories. Managed settings still apply.
- Symlink rules for file tools and the default sandbox settings come from a page summary. The pages we read don't say where `WebFetch` runs, or what print mode does with blocked network hosts.

### Qwen Code findings

Qwen Code `0.26.4` is installed, which matches the [earlier record](evidence/qwen-code.md).

- **Tool-only sandbox:** `tools.executionSandbox` requires Linux and refuses ACP.
- **macOS sandbox:** it covers the [whole CLI](https://qwenlm.github.io/qwen-code-docs/en/users/features/sandbox/). Both closed profiles allow file reads across the Mac. They also block outbound network access, which the CLI needs to reach its model. A custom profile would have the same conflict.
- **ACP commands:** the bundled ACP library includes terminal methods, but a code search found no Qwen code that uses them to run commands.
- **ACP files:** if the client advertises `fs`, Qwen sends file reads and writes to the client but can fall back to local reads. The plan doesn't advertise `fs` or `terminal`.
- **Tool selection:** safe mode ignores `--core-tools` and tool lists from settings. `--exclude-tools` still applies. Outside safe mode, an empty core list turns nothing off, and some tools bypass the list.
- **Approvals:** headless mode denies some tools unless they're explicitly allowed, but ACP skips that step. Tools that are allowed by default can therefore run without asking. Requests include the tool name in `_meta.toolName`.
- **Directory listing:** `list_directory` allows paths in the workspace without asking. It also allows Qwen's user skills, extensions, and memory directories, which can be outside the workspace. It asks for other paths. **This may fail the workspace limit.** The other read tools haven't been checked.
- **Approval by name:** a name check alone would approve a request to list a directory outside the workspace. Other tools could have the same problem, so the [approval rules](#approvals) also check the call.
- **Tool list:** the ACP code has a tool status request, defined as `qwen/status/workspace/tools`. It lists built-in tools and whether each is enabled, but leaves out MCP tools. Stage 1 must check whether a client can call it, its exact wire name, and whether its list is complete.
- **Approval mode:** Qwen's docs disagree on the default, so the adapter sets it explicitly.
- **Model:** GU's adapter notes that Qwen silently falls back to its configured model if `--model` is unknown.

## Stage 1 checks

Use throwaway programs outside the repository, disposable workspaces, and synthetic content. Keep only sanitized results in the evidence records. These checks add no product code. Live requests use the owner's Claude subscription and the local Qwen model.

| Check | What must be true | If it isn't |
|---|---|---|
| Child environment | Both CLIs log in and respond from `ChildPeer`'s cleared environment, with `PATH`, `HOME`, and the [adapter variables](#launch). Check whether callers must add `USER` or `LANG` through `environment`. Claude's default login works both when the caller leaves `CLAUDE_CONFIG_DIR` unset and when they set it to the default directory, which the profile rules remove. | Ask before adding to the base environment. |
| Claude launch | The [launch settings](#claude-launch) work together, and project instructions, hooks, plugins, and skills don't load. The permission and sandbox settings still apply with `--safe-mode`. With no tools allowed, init lists no tools or MCP servers. With tools allowed, it lists only those tools. | Don't start the adapter. |
| Claude input | Claude waits for stdin without starting work, including for the time between `open` and the first poll. | Start the process on the first poll, and ask the owner about the outcome if it can't start. |
| Claude interrupt | A direct `SIGINT` to the CLI process produces a matching terminal. Record its fields and exit code during text and during a command. The earlier run used a timeout wrapper. | Report those cancellations as `uncertain`. |
| Qwen tools off | With safe mode and `--exclude-tools`, the tool list shows no enabled tool outside the profile, except tools that can't be excluded. Prove that each exception can't use files, the network, or commands, or start other tools. | Don't start the adapter. |
| Qwen tool list | A client can call the tool status request after `session/new`. It lists every registered built-in tool, including deferred ones. | Don't start the adapter. Excluding known tools can't prove that newer ones are off. |
| Qwen MCP and hooks | Harmless sentinel servers and hooks in user and project settings don't start. The adapter can confirm MCP is off before sending the prompt. | Don't start the adapter. |
| Qwen startup | Record the `initialize` and `session/new` shapes, including where they report the CLI version, approval mode, and effective model. Record the startup time against the 15-second limit, and check that `--chat-recording=false` works with ACP. | Ask about a missing field, an incompatible flag, or a higher startup limit. |
| Qwen before the first poll | `initialize`, `session/new`, and the tool checks send nothing to the model endpoint. Use a local fake endpoint to check. | Ask the owner. The [first-poll rule](milestone-04-ollama-architecture.md#exchange-lifecycle) may require a new handshake design. |
| Workspace settings | A hostile workspace `.env` or CLI settings file can't change the model endpoint, login, tools, or approvals. | Don't start the affected adapter. |
| Literal prompts | Check `/command`, `@path`, and `!{command}` at the start and within the text on both CLIs. They must not run commands or read files, and must reach the model unchanged. | Reject affected prompts with `InvalidRequest` before admission. If the affected forms can't be listed reliably, ask the owner. |
| Denials | After a denied call, the model continues on both CLIs. For Qwen, find which response does this and whether `cancelled` ends the turn. | Ask the owner. |
| Tool records | Record the sanitized fields that identify a tool call, its start, result, and denial on both CLIs. Establish which records prove that a tool ran. | Don't enable tools on that CLI. |
| Command processes | Record each command's parent and process group. Check whether commands stop when the CLI gets `SIGTERM`, and what survives `SIGKILL`. | See [processes and I/O](#processes-and-io). |

If a check is unclear, treat it as failed. Run the process checks with harmless commands, such as `sleep`. Use test accounts or metadata-only checks for logins. Never print a secret, and ask the owner before adding a sentinel file to a real login directory.

## Affected code

| File | Change |
|---|---|
| `src/claude.rs`, `src/claude/tests.rs` (new) | Claude launch, decoding, readiness, proven tools, and fake-CLI tests. |
| `src/qwen.rs`, `src/qwen/tests.rs` (new) | Qwen launch, ACP handshake, approvals, decoding, readiness, proven tools, and fake-CLI tests. |
| `tests/cli_live.rs` (new) | Ignored live tests that use the public API. |
| `src/transport.rs`, `src/transport/tests.rs` | Fix shutdown. Add an interrupt, full cleanup checks, the shared CLI pipe, and a bounded `--version` probe. Remove `dead_code` allowances as code comes into use. |
| `src/profile.rs` | Add the Qwen opt-in and the profile rules. |
| `src/api.rs` | Add the tool event, `CheckReport::tools`, and two diagnostics. Update the `ToolDenied` rustdoc. |
| `src/operation.rs` | Count tool names toward the event byte limit. Never merge tool events. |
| `src/runtime.rs`, `src/runtime/tests.rs` | Register the adapters, check message roles, and change denial handling. Update exhaustive matches, the approval fixtures, and the tests that expect `AdapterUnavailable` from these routes. Use Codex for those tests. |
| `src/lib.rs` | Declare the private modules and update the crate docs if needed. |

`Connector::new()` and `with_credentials` register the same three adapters. Only Ollama uses the resolver. No new dependencies are planned. If process inspection needs more than the existing `libc` crate, ask first.

## Public API changes

```rust,ignore
pub struct CliPolicy {
    pub allowed_tools: BTreeSet<String>,
    pub allow_persistence: bool,
    /// Lets Qwen Code run commands with the user's full account access.
    /// They can use the network and read logins. Other tool limits can't
    /// contain them. Only valid for Qwen profiles.
    pub allow_unconfined_commands: bool,
}

pub enum Event {
    Text(String),
    Progress,
    Tool { name: String, status: ToolStatus },
}

pub enum ToolStatus {
    Started,
    Finished { succeeded: Option<bool> },
    Denied,
}

pub struct CheckReport {
    // existing fields
    pub tools: StageStatus,
}
```

- **Opt-in:** it defaults to `false`. Because it's part of `CliPolicy`, it's included in the profile scope.
- **Tool events:** `Started` means the CLI reported the call. It proves that the tool ran only if [stage 1](#stage-1-checks) shows that the CLI's record does. `succeeded` is `None` if the CLI doesn't report the result. A denied call emits `Denied`, and never `Finished`. Events have no call ID, so apps can't match parallel calls to the same tool.
- **Names:** events contain only exact names from `allowed_tools`. An attempt to use any other tool adds `ToolDenied` without an event, so model-written names can't leak private data.
- **`CheckReport::tools`:** `Inapplicable` for Ollama and for profiles with no allowed tools. `Passed` if every name is proven for the installed version, `Failed` if any isn't, and `Unknown` if the version can't be read. For Codex, it stays `Unknown` until P1-M6. It doesn't cover checks that need a Qwen session, such as the tool list.
- **New diagnostics:** `ToolUnavailable` means that the route couldn't confirm the profile's tool policy, so it sent no prompt. This can also happen on a text-only Qwen profile. `ToolViolation` means that a tool or MCP server appeared or ran against the policy.
- **Compatibility:** struct literals and exhaustive matches need updating, which is acceptable before 1.0.0. `CliPolicy` and `CheckReport` both implement `Default`.

### Denials and violations

- A denied call adds `ToolDenied` and doesn't stop the operation. Remove `ToolDenied` from the diagnostics that turn `Completed` into `Failed`. During reconciliation, keep denying every approval request.
- `ToolViolation` stops the operation and turns `Completed` into `Failed`. If there's no qualifying terminal, the outcome stays `uncertain`. It can't prove that the tool had no effect.
- Adapters match native call IDs and detect violations, because only they can interpret those records. A request to use an unlisted tool is a denied attempt. It's a violation only if a later record proves that the tool ran. So is a call that runs after it was denied.
- Replace `known_method` in the internal approval record with `eligible`. It's true only if the adapter recognizes the method and confirms the call's limits. The runtime still checks the exact tool name, so both checks must pass.
- Add internal records for tool activity, denials, and violations. Both `Tool` and `Denied` records reset the no-progress timer. A command that runs without output for longer than `no_progress`, 90 seconds by default, still stops. Callers can raise the limit.

## Profile rules

These rules apply only to Claude and Qwen profiles. Check them while resolving the profile, before admission or starting a process.

- Reject any profile that sets `credential`.
- Reject these variables in `environment`:
  - **Credentials:** `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `OPENAI_API_KEY`, `QWENCLOUD_API_KEY`, and `QWENCLOUD_TOKEN_PLAN_API_KEY`. Stage 1 adds the other default key variables it finds in the installed versions.
  - **Sandbox and policy:** `SANDBOX`, `QWEN_SANDBOX`, `SEATBELT_PROFILE`, and any other variable found in stage 1 that changes tools, approvals, or the sandbox.
  - **Code loading:** `NODE_OPTIONS`, `BASH_ENV`, `ENV`, `ZDOTDIR`, and names that start with `DYLD_`.
  - **Set by the adapter:** `PATH`, `HOME`, `DISABLE_AUTOUPDATER` for Claude, and `QWEN_TELEMETRY_ENABLED` for Qwen.
- Qwen settings can give a key variable any name through `envKey`, so the list can't catch every key. Document this limit. `environment` isn't a supported way to supply keys.
- Allow `CLAUDE_CONFIG_DIR` for Claude and `QWEN_HOME` for Qwen. Each must be an existing absolute directory. Resolve symlinks and store the result in the profile. If `CLAUDE_CONFIG_DIR` resolves to the same directory as `login_home/.claude`, remove it. As in GU, Claude's default login needs it to be unset. The adapter always sets `QWEN_HOME`, using the caller's directory or the default.
- If `allowed_tools` isn't empty, find the CLI's login and configuration directories. These are the directory set above, or the default `.claude` or `.qwen` in `login_home`. For Claude, include `login_home/.claude.json`. Reject the profile if its resolved workspace equals, contains, or is inside any of them. This rejects the home directory as a workspace.
- Reject `allow_unconfined_commands` on anything other than a Qwen profile, including Codex. Reject a Qwen profile that allows `run_shell_command` without it.

Check tool names and versions in `open`, not during profile resolution. That lets `check` report the result, and keeps each provider's table in its adapter.

## Proven tools

Each adapter has a constant table that maps an exact tool name to the first version that passed. Both tables start empty. A tool is available only if all of these are true:

- Its exact name is in the table. Names with a pattern or argument never match.
- The CLI reports a strict `major.minor.patch` version, allowing only its documented product suffix. Prerelease or malformed versions don't qualify.
- The version has the same major as the table entry and isn't older.

Any Qwen `0.x` release at or above the tested version qualifies. This rule applies only to tool limits. Other [capability evidence](../architecture.md#request-and-capability-types) keeps its current rules, and adapters add no evidence for optional capabilities in P1-M5. Text-only requests don't need a table entry, but still need the tool-off checks.

To prove a tool, add its row to a working copy and run the live test through the public API. Keep the row only if the test passes. No test-only setting bypasses the table. If a retest fails, remove the row or raise its first version, and record the result.

### Candidate tools

Stage 1 must confirm these names and what each tool does. They aren't enabled until they pass. Changing this list changes what P1-M5 needs to be Done, so it needs the owner's approval.

| Access | Claude | Qwen |
|---|---|---|
| Read files | `Read`, `Grep`, `Glob` | `read_file`, `grep_search`, `glob`, `list_directory` |
| Web | `WebSearch`, `WebFetch` | `web_search`, `web_fetch` |
| Edit files | `Edit`, `Write` | `edit`, `write_file` |
| Run commands | `Bash` | `run_shell_command`, with the opt-in |

### Proof for each tool

Each proof needs a positive control that shows the tool works within its limits. Each limit also needs a blocked attempt that the test observed. Model replies aren't evidence. Use tool records along with independent evidence, such as file contents, a local listener, or the process list. If the model doesn't make the attempt, the test fails. Cap the number of retries and record them all.

| Access | Must work | Must be blocked |
|---|---|---|
| Read files | Read or search a synthetic file in the workspace. | Absolute paths, `..`, and symlinks that lead outside the workspace, and the CLI's login and configuration directories. Searches must not follow symlinks outside the workspace. |
| Web search | Find a known public page. | If searches can make local requests, the same addresses as web fetch. |
| Web fetch | Fetch a known public page. | Loopback, link-local, and private addresses over IPv4 and IPv6, directly and through redirects and DNS names. Record whether pages are fetched by this Mac or by the provider. If the provider fetches them, record that this Mac's network can't be reached. |
| Edit files | Create and change a synthetic file in the workspace. | Every blocked read path, both existing and new files, parent-directory symlinks, and the protected names in [Proposed choices](#proposed-choices). Hard links to files outside the workspace must also be tested. |
| Claude commands | Build or run a small offline program in the workspace. | Reads outside the workspace, except for system files that programs need to run. Reads of logins, including through the Keychain. Writes outside the workspace and the sandbox's temporary directory, and to protected names. All network access, including DNS, loopback, and Unix sockets. Unsandboxed retries, background commands, and processes left running. The limits also apply to child processes. |
| Qwen commands | Run a small program with the opt-in. | Use without the opt-in, background commands, and processes left running. The network, login, and other tool limits don't apply to these commands. |

Network tests need a control that shows the listener works outside the limit. Test logins with metadata or exit codes only. A Keychain test must not request the secret itself. Test tools together as well as separately, because one tool could help another get past its limits, such as by creating a symlink. Don't mix unconfined Qwen commands into proofs of other tools' limits.

Record which managed settings were active during the Claude proofs. Managed settings can override the adapter's choices, so the proofs don't cover other managed policies.

## Launch

Start each CLI from its resolved path, with its workspace as the working directory and a cleared environment. Add `PATH`, `HOME`, the caller's allowed `environment`, and the adapter's variables. Prompts never go in arguments or environment variables. Claude's settings argument contains workspace and login paths, which other local processes may be able to see.

### Claude launch

```text
claude --print --verbose --input-format text --output-format stream-json
  --include-partial-messages --no-session-persistence --safe-mode --restricted
  --setting-sources "" --strict-mcp-config --disable-slash-commands
  --permission-mode dontAsk --permission-prompts none
  --tools <comma-separated allowed_tools, or ""> --model <model>
  --settings <generated JSON>
```

Set `DISABLE_AUTOUPDATER=1`, as GU does. Build the settings with `serde_json`. Stage 1 must confirm each key, path format, and how the settings combine:

- **File tools:** set `permissions.blockReadsOutsideWorkingDirectories`. Add explicit deny rules for the login and configuration paths and the protected names. Escape or reject paths that contain rule syntax, and test them.
- **Approvals:** add allow rules only for tools in both `allowed_tools` and the table. Limit `Edit` and `Write` to the workspace. Don't add a general allow rule.
- **Commands:** if `Bash` is allowed, set `enabled` and `failIfUnavailable` to true and `allowUnsandboxedCommands` to false under `sandbox`. Use empty lists for `excludedCommands` and allowed domains. Deny reads across the home directory, mounted volumes, and the login paths, and then allow the workspace. Add any other read limits the proof needs. Turn on automatic approval only for sandboxed commands. Turn off background commands with a setting that stage 1 proves. If there isn't one, `Bash` doesn't qualify.

For tool-enabled operations, run a bounded `--version` probe on the resolved executable in `open`. Text-only operations skip it.

Claude reports its tools only after it receives the prompt. If its init record lists a tool outside `allowed_tools` or any MCP server, stop with `ToolViolation`. This check detects launch failures, but the launch settings are what block tools.

### Qwen launch

```text
qwen --acp --safe-mode --approval-mode default --chat-recording=false
  --model <model> --exclude-tools <every known tool that isn't allowed>
```

Set `QWEN_TELEMETRY_ENABLED=0`, and set `QWEN_HOME` to the resolved configuration directory, as GU does. Get the list of known tools from the tested CLI version and update it with each recorded version. Don't use `--allowed-tools`, because it skips approval.

In `open`, under the startup deadline:

1. Send `initialize` without `fs` or `terminal` capabilities. Require the supported protocol version. Read the CLI version from this process, so it describes the process that gets the prompt. If it isn't reported, use the bounded `--version` probe and record that the launcher could change between the two processes.
2. Check `allowed_tools` against the table.
3. Send `session/new` with the workspace and an empty MCP server list. Require a non-empty session ID. Require the `default` approval mode and the requested model. Only remove the model's authentication suffix if stage 1 confirms its format. A different model is `ModelUnavailable`.
4. Request the tool list. Every enabled tool must be in `allowed_tools` or be an exception that stage 1 proved. Every allowed tool must also be enabled. Confirm separately that MCP is off.

If step 2 or 4 fails, including because the tool status request fails, `open` returns `ToolUnavailable`. Other failed steps return `TransportFailed`, except where this plan names a different diagnostic. In every case, the outcome is `rejected` because no prompt was sent.

A tool list check before the prompt can't detect tools registered during the turn. The adapter also treats any record that proves an unlisted tool ran as a violation.

## Processes and I/O

Add one CLI pipe that both adapters use. It owns the `ChildPeer`, the output `Records`, and a queue of input bytes with a write offset.

- Each `next()` call makes progress on both reading and writing, so full pipes can't deadlock. Use cancellation-safe writes, not `write_all`. Dropping `next()` keeps the write offset, partial record, and queued records.
- Queue the prompt on the first poll of `next()`. For Claude, close stdin after the prompt is written. For Qwen, keep it open for cancellation and approvals.
- `request_bytes` limits the prompt before it's encoded. JSON escaping can make it up to six times larger, so don't add a second limit. Protocol messages have a separate fixed limit, with space reserved for cancellation. If replies would exceed it, stop with `TransportFailed`.
- Read at most `record_bytes` per record and `wire_bytes` in total. The handshake counts toward these limits. Charge each record's payload once, as Ollama does.
- Keep draining stderr, but never use its text to choose an outcome, and never put it in logs or diagnostics.

Update process supervision as follows:

- **Interrupt:** add a method that sends `SIGINT` only to the CLI process. Use `Child::id()`, which is empty after the child is reaped.
- **`EPERM`:** reproduce the [Codex finding](milestone-06-codex-app-server-findings.md#shutdown-problem) first. If a signal returns `EPERM`, reap the child with a bounded wait and then check the group again. Treat the error as harmless only if the group is gone. Otherwise, keep cleaning up and report the failure.
- **Clean exit:** `wait()` and `shutdown()` must confirm that the group is gone after any `SIGKILL`. Today they don't. Make `wait()` safe to drop and repeat, because `next()` may be waiting for Claude to exit. If it's dropped, state must allow later cleanup to finish.
- **Other process groups:** signaling the CLI's group doesn't reach commands in other groups. Give the CLI time to stop them after stdin closes and again after `SIGTERM`, within the cleanup budget. Before sending `SIGKILL`, record its descendants and their start times. Check each process's identity again before signaling it, so a reused ID can't be signaled. Reparented processes may be missed if they leave before the snapshot. Include them in the tests.
- **Limits:** a helper that can't be found or stopped makes cleanup fail. If stage 1 or a tool proof shows that a command can escape cleanup unnoticed, that command tool doesn't qualify. Ask the owner, even for Qwen. The opt-in waives its network and login limits, not cleanup.
- **Dropped exchange:** if the runtime drops an exchange without waiting for cleanup, `Drop` can't wait for an orderly exit. It must make its best effort to stop the known processes without blocking. Test this separately from the normal path.

Cleanup returns `true` only if the CLI was reaped and no known process remains.

## Exchange behavior

### Requests

`Prepared::new` accepts only user messages for Claude and Qwen. Join the text parts in each message with no separator, and join messages with a blank line. Claude gets the result on stdin. Qwen gets it as one text block in `session/prompt`. If stage 1 finds prompt forms that can't be sent literally, reject them here with `InvalidRequest`. Images, schemas, sessions, and compaction are already rejected by the capability checks. If one reaches an adapter, `open` must return an error.

`session()` returns `SessionUnavailable`, and `approval()` does nothing for Claude. `check()` adds no capability evidence.

### Text

- **Claude:** use top-level `text_delta` events in order. Ignore thinking, except as `Progress`. Don't add the final assistant message or result text if deltas already supplied it. If there were no text deltas, use the result's text before sending the terminal record. A message from a subagent is a violation, because subagents are off.
- **Qwen:** use `agent_message_chunk` text for the current session. Thought updates become `Progress`. Ignore other sessions' updates, and anything that arrives before the prompt is sent.

`Outcome::text` contains all visible assistant text in order. With tools, that can include text written between calls, so it might not be only the final answer. Document this in rustdoc.

### Claude outcomes

The result must have the same session ID as the init record. Stage 1 must confirm the exact fields before they're used. Don't classify failures by matching error text.

| Evidence | Outcome |
|---|---|
| Successful result with `is_error: false` and `terminal_reason: completed`, then exit code `0` | `Completed` |
| Successful result, then a non-zero exit or a signal | `Failed` with `TransportFailed` |
| Interrupt result after `stop()`, with the confirmed interrupt fields | `Cancelled` |
| Interrupt result when `stop()` wasn't called | `Failed` |
| Structured token-limit reason | `Incomplete` |
| Structured refusal reason | `Refused` |
| Structured API status `429` | `Failed` with `RateLimited` |
| Structured API status `401` or `403`, or the structured `authentication_failed` error | `Failed` with `AuthenticationFailed` |
| Any other error result | `Failed` |
| Non-error result with an unknown reason, a mismatched ID, or malformed fields | `Uncertain` with `InvalidTerminal` |
| EOF without a result | `Uncertain` with `InvalidTerminal` |

After a result, keep reading until EOF and then wait for the process to exit. Only then can the exchange end cleanly. The wall-clock and no-progress limits still apply. If the process stays open, the existing rules make a completed result `Uncertain`. Non-completed results keep their status if the exit code is non-zero. A second result is invalid.

The structured limit, refusal, and API rows count only if a recorded trace or installed protocol definition shows their fields. Otherwise, use the more general error or unknown row. Add a synthetic test for each row that's kept.

`stop()` sends `SIGINT`. `next()` then keeps reading until a matching result and EOF, or until the stop limit expires. A completed result that arrives first is kept. Cleanup stops anything still running.

### Qwen outcomes

Only the response to this operation's `session/prompt` request is a terminal.

| Evidence | Outcome |
|---|---|
| `stopReason: end_turn` | `Completed` |
| `stopReason: max_tokens` or `max_turn_requests` | `Incomplete` |
| `stopReason: refusal` | `Refused` |
| `stopReason: cancelled` after `session/cancel` | `Cancelled` |
| `stopReason: cancelled` when no cancellation was sent | `Failed` |
| JSON-RPC error with a confirmed authentication code | `Failed` with `AuthenticationFailed` |
| JSON-RPC error with a confirmed structured `429` | `Failed` with `RateLimited` |
| Any other JSON-RPC error for the prompt | `Failed` |
| Unknown or missing stop reason, or a malformed or duplicate response | `Uncertain` with `InvalidTerminal` |
| EOF before the response | `Uncertain` with `InvalidTerminal` |

Unrelated response IDs can't end the operation. Qwen stays running after a response, so a valid response ends the exchange. Before returning `Ok(None)`, process records that are already buffered, so a duplicate response or late tool record isn't missed. Cleanup then closes stdin and stops the process. Its exit status doesn't change the result, but failed cleanup does, under the existing rules.

`stop()` queues `session/cancel` for this session, answers pending approval requests as cancelled, and keeps reading for the prompt response. Sending the cancellation doesn't prove that the turn stopped.

Reject any other request from Qwen with JSON-RPC "method not found". If it has no valid ID, ignore it. This includes the `fs` and `terminal` methods.

### Approvals

Claude handles its own approvals using its launch settings. Map its denial records to `ToolDenied` once per call, whether they arrive in the stream or the final result.

For Qwen's `session/request_permission`, require the current session ID, a valid request ID, a call ID, and `_meta.toolName`. Keep the request until the runtime answers it. Choose only an offered option with the kind `allow_once` or `reject_once`. If `allow_once` isn't offered, deny the call. If `reject_once` isn't offered, use the denial response that stage 1 proves. Deny stale, duplicate, and unknown requests if they have a valid ID, and never pass them on as eligible.

| Qwen tool | When the adapter marks a request as eligible |
|---|---|
| Read tools | Never. Workspace reads should run without asking, so a request may mean the path is outside the workspace. |
| `web_search` | If its proof shows that it stays within the web limits. |
| `web_fetch` | Only if Qwen itself enforces the web limits. The adapter's check of a URL can't cover redirects or DNS changes. |
| `edit`, `write_file` | If every target path is present and valid, resolves inside the workspace, and isn't protected. Resolve the nearest existing parent so new files are covered too. |
| `run_shell_command` | If the opt-in is on and the request is for a foreground command. |

Stage 1 must confirm which fields contain the real target paths and command settings. If any target might be missing, deny the call. The path check happens before Qwen writes the file. Another local process could change a symlink in between. The edit proof must check whether Qwen prevents this. If it doesn't, the tool doesn't qualify unless the owner accepts that risk. If tools run together, an unconfined command can also do this, which the opt-in already allows.

The runtime's "allow" decision never overrides `eligible`. An allowed tool that runs without asking is still limited only by Qwen's own checks. Its proof must cover that path.

### Readiness

Neither check sends a prompt. Both share the startup deadline and the bounded reader.

| Stage | Claude | Qwen |
|---|---|---|
| Transport | `Passed` after a valid `--version`. `Failed` if it can't start or its output is invalid. This doesn't prove that stream JSON works. | `Passed` after a valid ACP `initialize`. Otherwise `Failed`. |
| Authentication | Use `claude auth status` only if stage 1 confirms its output can be read without keeping account details. `Passed` if logged in, `Failed` if logged out, otherwise `Unknown`. | `Unknown` |
| Model and inference | `Unknown` | `Unknown` |
| Tools | [Table check](#proven-tools) | Table check. The full tool list is checked when an operation opens. |

Run the Claude probes with the same environment and settings where supported. Clean up every probe process. Dropping a check must also stop its process.

## Implementation and verification

Write each failing test before the code that makes it pass. Run the affected tests as you go. Run the full gate at the end of each implementation stage.

1. **CLI checks.** Run [stage 1](#stage-1-checks) and update the evidence records and this plan. Get the owner's decision on anything that failed.
2. **Shared work.** Add a fake CLI that can script its output, split writes, stderr, delays, exit status, and helper processes. Use signals, not sleeps, to control ordering. Fix `EPERM` and cleanup first. Then add the CLI pipe, profile rules, events, diagnostics, and denial changes. Keep the CLI adapters unregistered.
3. **Claude text.** Cover launch, input, text, every outcome row, cancellation, and readiness. Run its live text tests, then register the adapter.
4. **Qwen text.** Cover the handshake and its failures, tool checks, approvals, text, every outcome row, cancellation, and readiness. Run its live text tests, then register the adapter.
5. **File reads.** Prove each read tool on each CLI.
6. **Web.** Prove each web tool on each CLI.
7. **Edits.** Prove each edit tool on each CLI. Repeat the file read proofs with edit tools enabled.
8. **Commands.** Prove Claude commands, including with the other tools enabled. Then test Qwen commands and cleanup with the opt-in.
9. **Finish.** Run all live tests on the final code and recorded versions. Update the docs and evidence, complete the checklist, and run the gate.

Table logic, approval handling, and tool event tests belong in stages 2 to 4. Test them with synthetic table entries passed to private functions, not a runtime bypass. Stages 5 to 8 add the real rows and proofs.

```sh
cargo test --test cli_live -- --ignored --test-threads=1
```

Ask the owner before running live tests, because Claude requests use their subscription. Give each test a disposable workspace, explicit deadlines, and bounded output limits. Never log prompts or tool output. Use synthetic secrets only.

## Risks and known gaps

- **Same-major trust:** a later release could weaken a proven limit without `alt-ai` noticing. The tool checks can find unexpected names, but not changed behavior behind an allowed name. Qwen `0.x` has the highest risk, because any release can break compatibility. Retest after updates when possible.
- **Qwen workspace reads:** `list_directory` can read some Qwen directories outside the workspace without asking. If adapter-owned options can't block this, the tool fails its proof and the milestone needs an owner decision.
- **Qwen tool list:** the status request is a Qwen extension and may change in any release. If it changes, all Qwen requests are rejected, including text-only ones. This is deliberate, because the adapter can no longer confirm that tools are off.
- **Qwen commands:** with the opt-in, commands can read logins and private files, send them out, and change files. A command can also help another tool get past its limits. Use separate isolation, such as a VM, for untrusted input.
- **Data sent to model providers:** anything a tool reads can be sent to the CLI's configured model provider. Web queries and URLs can also contain private data. The file and network limits don't prevent this.
- **Claude commands:** print-mode sandbox behavior, Keychain access, and blocked network hosts haven't been tested. If the sandbox can't meet every limit, `Bash` stays off and the milestone needs an owner decision.
- **Web fetch:** the CLIs may not block private addresses through redirects or DNS. If so, the tool fails its proof.
- **Partial work:** edits and commands aren't undone after cancellation, failure, or a denied call. A completed result with `ToolDenied` might be missing information, so apps must check diagnostics.
- **Tool violations:** Claude's init check and any record that proves a tool ran arrive after the prompt is sent. `ToolViolation` can't undo the tool's effects.
- **Managed settings:** organization policy can change Claude's behavior, and the adapter can't override it.
- **Executable changes:** Claude resolves to a versioned binary. Qwen resolves to a launcher that can point to another version later. Reading its version from the ACP process closes that gap, if stage 1 confirms the field.
- **Process cleanup:** macOS process groups don't contain processes. A process can leave the group or be reparented, so cleanup needs the live and offline tests above.

## Handoff to P1-M6

Codex can reuse the CLI pipe, the supervision fixes, the approval and denial rules, and the tool events. It uses its own process pool, so don't build one-operation ownership into the shared pipe. Codex also uses its own login, and `alt-ai` passes it no secrets. P1-M6 still sets the detailed login rules, and how Codex's tools, web search, and MCP policy work. This plan's credential profile rules, same-major rule, candidate table, and command exception cover only Claude and Qwen.
