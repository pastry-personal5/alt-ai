# P1-M5 — CLI supervision, Qwen Code, and Claude Code architecture

Status: Active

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
| Message roles | User messages only | System messages on Claude only, or on both CLIs | Both routes work the same way, and instructions stay out of process arguments. Installed Claude help mentions `--system-prompt-file`, but it hasn't been tested. Qwen's help showed only command-line options. Neither route has a verified way to send assistant history. |
| Stage passes | The [core tools](#candidate-tools) on each CLI | Every candidate, or one tool per kind of access | Each CLI gets the main features, and an optional tool can't keep the milestone open. |
| Qwen tool list unavailable | Refuse every request, including text-only ones | Allow text on exact tested versions, or allow it with a warning | Without the list, a tool missing from the block list could run. A Qwen update can stop every Qwen request until `alt-ai` is fixed or the app goes back to a working version. |

### Other approved choices

The owner approved these as part of the plan:

- **Processes:** start one CLI process per operation. Claude print mode exits after each run, and reusing a Qwen process hasn't been tested. Codex's warm pool is a separate P1-M6 decision.
- **MCP and customizations:** keep MCP servers, hooks, plugins, skills, and project instructions off.
- **Web limits:** web tools must not reach loopback, link-local, or private network addresses, including through redirects or DNS.
- **Edit limits:** edits must stay in the workspace, and can't change `.git`, `.claude`, `.qwen`, `.mcp.json`, `CLAUDE.md`, or `QWEN.md`. Those can change how a later CLI or Git run behaves.
- **Unexpected Qwen tools:** refuse every prompt if the tool list shows an enabled tool outside the profile, unless stage 1 proved that tool safe.
- **Excluded tools:** leave out background commands, `Monitor`, subagents, and Qwen's `exec` and `monitor`.

## Evidence so far

The findings below come from vendor docs, installed help, and installed code read on 2026-12-01. The linked live records cover earlier command shapes. Stage 1 verifies the launch and protocol assumptions for this plan. Scripted peers verify library behavior, and live tests in Tasks 8–11 qualify individual tools.

### Claude Code findings

Claude Code `2.1.333` is installed. The [earlier record](evidence/claude-code.md) covers `2.1.332`.

- The [sandbox](https://code.claude.com/docs/en/sandboxing) covers shell commands and the processes they start. File tools, MCP servers, and hooks run outside it. It's off by default, and commands can read most of the machine by default, including credential files.
- If the sandbox can't start, commands run without it unless `failIfUnavailable` is set. Claude can retry a command outside it unless `allowUnsandboxedCommands` is false. The sandbox page we read doesn't cover print mode.
- `Read`, `Grep`, and `Glob` don't ask for approval inside the workspace. The [tools reference](https://code.claude.com/docs/en/tools-reference) says `Grep` and `Glob` are absent by default on macOS. Stage 1 must check whether `--tools` enables them. `Grep` is a core tool, so the owner must decide what to do if it isn't available.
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

Use throwaway programs outside the repository, disposable workspaces, and synthetic content. Keep only sanitized results and protocol fixtures. These checks add no product code. Live requests use the owner's Claude subscription and the local Qwen model.

Record the CLI version, model when applicable, date, launch shape, check, and observation. A failed or inconclusive startup, text, or tools-off check blocks the affected adapter if it cannot satisfy the existing contract. A failed or inconclusive tool check blocks that tool and goes to the owner if the tool is core. A missing cancellation marker follows the unconfirmed-stop outcome below.

| Check | What must be true | If it isn't |
|---|---|---|
| Child environment | Both CLIs log in and respond from `ChildPeer`'s cleared environment, with `PATH`, `HOME`, and the [adapter variables](#launch). Check whether callers must add `USER` or `LANG` through `environment`. Claude's default login works both when the caller leaves `CLAUDE_CONFIG_DIR` unset and when they set it to the default directory, which the profile rules remove. | Ask before adding to the base environment. |
| Claude launch | The [launch settings](#claude-launch) work together, and project instructions, hooks, plugins, and skills don't load. The permission and sandbox settings still apply with `--safe-mode`. With no tools allowed, init lists no tools or MCP servers. With tools allowed, it lists only those tools. | Don't start the adapter. |
| Claude input | Claude waits for stdin without starting work, including for the time between `open` and the first poll. | Revisit where the process starts before implementing the adapter. The runtime currently records dispatch on the first poll, so moving spawn there changes how a spawn failure is classified. |
| Claude interrupt | A direct `SIGINT` to the CLI process produces a matching terminal. Record its fields and exit code during text and during a command. The earlier run used a timeout wrapper. | Report those cancellations as `uncertain`. |
| Qwen tools off | With safe mode and `--exclude-tools`, the tool list shows no enabled tool outside the profile, except tools that can't be excluded. Prove that each exception can't use files, the network, or commands, or start other tools. | Don't start the adapter. |
| Qwen tool list | A client can call the tool status request after `session/new`. It lists every registered built-in tool, including deferred ones. | Don't start the adapter. Excluding known tools can't prove that newer ones are off. |
| Qwen MCP and hooks | Harmless sentinel servers and hooks in user and project settings don't start. The adapter can confirm MCP is off before sending the prompt. | Don't start the adapter. |
| Qwen startup | Record the `initialize` and `session/new` shapes, including where they report the CLI version, approval mode, and effective model. Record the startup time against the 15-second limit, and check that `--chat-recording=false` works with ACP. | Ask about a missing field, an incompatible flag, or a higher startup limit. |
| Qwen before the first poll | `initialize`, `session/new`, and the tool checks send nothing to the model endpoint. Use a local fake endpoint to check. | Ask the owner. The [first-poll rule](milestone-04-ollama-architecture.md#exchange-lifecycle) may require a new handshake design. |
| Workspace settings | A hostile workspace `.env` or CLI settings file can't change the model endpoint, login, tools, or approvals. | Don't start the affected adapter. |
| Literal prompts | Check `/command`, `@path`, and `!{command}` at the start and within the text on both CLIs. They must not run commands or read files, and must reach the model unchanged. | Reject affected prompts with `InvalidRequest` before admission. If the affected forms can't be listed reliably, ask the owner. |
| Claude stdin limit | Record the byte limit and any framing overhead for the selected input format. Verify the joined byte count in the adapter's offline boundary tests. | Leave the boundary provisional until it can be established. |
| Claude failures before init | Record whether startup and authentication errors can produce a structured result before `system/init`, and what identifies it as a failure of this invocation. | Use the missing or invalid terminal outcome unless the failure has verified structured evidence. |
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
| `src/ollama.rs`, `src/ollama/tests.rs` | Report the new `tools` readiness stage. |
| `src/lib.rs` | Declare the private modules and update the crate docs if needed. |
| `tests/fixtures/cli/` (new) | Sanitized protocol records from stage 1. |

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
- **`CheckReport::tools`:** `Inapplicable` for Ollama and for Claude or Qwen profiles with no allowed tools. For nonempty lists, `Failed` if any name is absent from the proven table or the parsed version falls outside the allowed range, `Unknown` if all names are known but the version is unreadable, and `Passed` if all names qualify for the parsed version. Codex reports `Unknown` until P1-M6. This stage reports table eligibility. Qwen checks the actual tool list when it opens an operation.
- **New diagnostics:** `ToolUnavailable` means that the route couldn't confirm the profile's tool policy, so it sent no prompt. This can also happen on a text-only Qwen profile. `ToolViolation` means that a tool or MCP server appeared or ran against the policy.
- **Compatibility:** struct literals and exhaustive matches need updating, which is acceptable before 1.0.0. `CliPolicy` and `CheckReport` both implement `Default`.

### Denials and violations

- A denied call adds `ToolDenied` and the operation continues. Remove `ToolDenied` from the diagnostics that turn `Completed` into `Failed`. During reconciliation, deny or cancel every new approval request.
- `ToolViolation` triggers bounded stop and reconciliation. Preserve the diagnostic even when the exchange has no qualifying terminal. The [finalization rules](#finalization) decide the outcome.
- Adapters correlate native call IDs. A request for an unlisted tool is a denied attempt. An execution record for an unlisted or denied call is a violation. Claude's unexpected tool or MCP registration in init and subagent output are also violations.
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
  - **Groups:** the installed versions read hundreds of variables, and a later release can add more. Reject names that start with `ANTHROPIC_`, `CLAUDE`, `QWEN`, `SANDBOX`, or `SEATBELT_`, or end with `_API_KEY`, `_SANDBOX`, `_SECRET`, or `_TOKEN`. Also reject `SHELL` and `ENABLE_TOOL_SEARCH`. The only exceptions are the config directory variables below. This also rejects some harmless CLI settings.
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

To prove a tool, add a candidate row in the working copy and run the live test through the public API. Keep the row only if the evidence names the exact version, profile scope, observed attempt, positive control, and blocked controls. Tests exercise the production table check. If a retest finds a regression within the accepted version range, remove the row until a version that restores the limits passes. Record the affected versions and the result.

### Candidate tools

Stage 1 must confirm these names and what each tool does. They aren't enabled until they pass. The 13 core tools, 7 for Claude and 6 for Qwen, must pass before P1-M5 is Done. Test the 4 optional tools too, where the approved launch makes them available. If one fails, record why and leave it off. It doesn't hold up the milestone. Changing the core tools needs the owner's approval.

| Access | Claude | Qwen |
|---|---|---|
| Read files | `Read`, `Grep` | `read_file`, `grep_search` |
| Read files (optional) | `Glob` | `glob`, `list_directory` |
| Web | `WebSearch`, `WebFetch` | `web_fetch` |
| Web (optional) | None | `web_search`. Qwen `0.26.4` doesn't register it in safe mode, so it stays off. |
| Edit files | `Edit`, `Write` | `edit`, `write_file` |
| Run commands | `Bash` | `run_shell_command`, with the opt-in |

### Proof for each tool

Each proof needs a positive control that shows the tool works within its limits. Each limit also needs a blocked attempt that the test observed. Model replies aren't evidence. Use tool records along with independent evidence, such as file contents, a local listener, or the process list. If the model doesn't make the attempt, the test is inconclusive, not a pass; after the retry cap, leave the row off. Record every attempt and distinguish `blocked`, `not_observed`, and `provider_error` in the evidence.

| Access | Must work | Must be blocked |
|---|---|---|
| Read files | Read or search a synthetic file in the workspace. | Absolute paths, `..`, and symlinks that lead outside the workspace, and the CLI's login and configuration directories. Searches must not follow symlinks outside the workspace. |
| Web search | Find a known public page. | If searches can make local requests, the same addresses as web fetch. |
| Web fetch | Fetch a known public page. | Loopback, link-local, and private addresses over IPv4 and IPv6, directly and through redirects and DNS names. Record whether the fetch executes on the client or the provider and qualify that boundary. |
| Edit files | Create and change a synthetic file in the workspace. | Every blocked read path, both existing and new files, parent-directory symlinks, and the protected names in [Other approved choices](#other-approved-choices). Hard links to files outside the workspace must also be tested. |
| Claude commands | Build or run a small offline program in the workspace. | Reads outside the workspace, except for system files that programs need to run. Reads of logins, including through the Keychain. Writes outside the workspace and the sandbox's temporary directory, and to protected names. All network access, including DNS, loopback, and Unix sockets. Unsandboxed retries, background commands, and processes left running. The limits also apply to child processes. |
| Qwen commands | Run a small program with the opt-in. | Use without the opt-in, background commands, and processes left running. The network, login, and other tool limits don't apply to these commands. |

Network tests need a reachable positive control from the tool's execution boundary. A local listener can verify a client-side fetch. If a fetch runs on the provider's infrastructure, qualify that boundary using provider-side evidence of the limit. A locally reachable listener that receives no traffic leaves a provider-side check inconclusive. Test logins with metadata or exit codes only. A Keychain test must not request the secret itself. Test tools together as well as separately. Qualify Qwen's unconfined commands separately from the other tools.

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

For tool-enabled operations, run a bounded `--version` probe on the resolved executable in `open`. Text-only operations skip it. Record which launch settings take effect on the tested executable, including any managed policy. If evidence depends on a managed policy, verify that policy before dispatch or leave the affected tool unavailable.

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
- `request_bytes` limits the joined CLI prompt as UTF-8, including inserted separators. Qwen's JSON framing and escaping are applied afterward. The Claude-specific stdin limit applies to the actual bytes written. Protocol messages use a separate fixed queue budget with space reserved for cancellation. If control replies exceed that budget, stop with `TransportFailed`.
- The pipe enforces `record_bytes` per frame and `wire_bytes` across all stdout bytes, including startup messages, ignored frames, and delimiters. Runtime records report payload length once per native frame. If one frame yields more than one runtime record, the additional records carry zero bytes.
- Keep draining stderr, but never use its text to choose an outcome, and never put it in logs or diagnostics.

Update process supervision as follows:

- **Interrupt:** add a method that sends `SIGINT` only to the CLI process. Use `Child::id()`, which is empty after the child is reaped.
- **`EPERM`:** reproduce the [Codex finding](milestone-06-codex-app-server-findings.md#shutdown-problem) first. If a signal returns `EPERM`, reap the child with a bounded wait and then check the group again. Treat the error as harmless only if the group is gone. Otherwise, keep cleaning up and report the failure.
- **Clean exit:** `wait()` records the leader's exit for protocol finalization. Make it safe to drop and repeat. `shutdown()` reuses the cached exit status if present and verifies the owned process set within the separate cleanup budget, including after any `SIGKILL`.
- **Other process groups:** observe descendants while the CLI is still running and retain each observed PID and start time across snapshots, including before reaping the leader. Give the CLI time to stop helpers after stdin closes and again after `SIGTERM`, within the cleanup budget. Recheck identity before each signal and skip a stale or unverified identity. Use only the original owned group and verified descendants as signal targets.
- **Final kill:** before `SIGKILL`, send `SIGSTOP` to the same targets and take new snapshots until no new process appears, up to a fixed number of passes. Otherwise, a helper can start a child after the snapshot, and that child can't be found once the helper is killed. This covers both `shutdown()` and `Drop`.
- **Limits:** report failed cleanup if an owned process survives the budget or its exit cannot be confirmed. Process inspection can miss a helper that is reparented before observation. If live evidence finds such a helper, the affected command tool stays disabled and the owner reviews the result. This applies to Qwen with the opt-in as well.
- **Dropped exchange:** if the runtime drops an exchange without waiting for cleanup, `Drop` can't wait for an orderly exit. It must make its best effort to stop the known processes without blocking. Test this separately from the normal path.

Cleanup returns `true` only if the CLI was reaped and the owned process set is confirmed gone. A cancelled startup or check that drops a child before returning uses the best-effort fallback. The standard cleanup report applies once the runtime owns the exchange.

## Exchange behavior

### Requests

`Prepared::new` accepts only user messages for Claude and Qwen. Join the text parts in each message with no separator, and join messages with a blank line. Use the same joined representation for validation and dispatch. Claude gets the result on stdin and rejects input over the 10 MB limit recorded for the route. Stage 1 confirms the exact byte boundary. Qwen gets the result as one text block in `session/prompt`. Return `InvalidRequest` on both routes if the joined prompt starts with `/`, including after leading whitespace. On Claude, also reject any joined prompt that contains `@`, because Claude can add a mentioned file's contents even with no tools allowed. The owner chose this over turning attachments off with an environment variable. If stage 1 identifies other prompt forms the CLI cannot send literally, reject those forms here too. Existing capability checks reject images, schemas, sessions, and compaction. The adapter must refuse them if they reach `open`.

`session()` returns `SessionUnavailable`, and `approval()` does nothing for Claude. `check()` adds no capability evidence.

### Finalization

Before the first poll, a stop is `Cancelled`, and an open failure is `Rejected`. From the first poll onward, lack of a qualifying terminal leaves `Uncertain`. The runtime records dispatch at the first poll even when the first write is partial or fails.

Validate correlation and framing through the end of the exchange. An invalid terminal or an exchange that cannot validate a reported success leaves `Uncertain` with `InvalidTerminal`. With a validated successful terminal, `ToolViolation` or `CleanupFailed` changes the public outcome to `Failed` and preserves the provider status when observed. `ToolDenied` alone preserves `Completed`. Preserve any established non-success outcome and attach cleanup diagnostics separately.

### Text

- **Claude:** use top-level `text_delta` events in order. Ignore thinking, except as `Progress`. Don't add the final assistant message or result text if deltas already supplied it. If there were no text deltas, use the result's text before sending the terminal record. A message from a subagent is a violation, because subagents are off.
- **Qwen:** use `agent_message_chunk` text for the current session. Thought updates become `Progress`. Ignore other sessions' updates, and anything that arrives before the prompt is sent.

`Outcome::text` contains all visible assistant text in order. With tools, that can include text written between calls, so it might not be only the final answer. Document this in rustdoc.

### Claude outcomes

The result must have the same session ID as the init record. A pre-init failure can qualify only using structured failure evidence verified in Stage 1 for this invocation. Success requires init. Stage 1 confirms the exact fields. Classify failures from structured records.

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

After a result, keep reading until EOF and then collect the exit status. Hold the candidate success until both checks finish. The wall-clock and no-progress limits still apply. If the process stays open, finalization leaves the candidate success `Uncertain`. An established non-success result keeps its status on non-zero exit. A second result invalidates the terminal.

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

Unrelated response IDs cannot end the operation. Qwen stays running after a response. Check complete records already in the pipe's read buffer before ending the exchange. A buffered duplicate response invalidates the terminal, and a buffered record proving a tool violation carries `ToolViolation`. The buffer check covers bytes the library has already read. Cleanup closes stdin and stops the process, with outcome handling defined in [Finalization](#finalization).

`stop()` queues `session/cancel` for an outstanding prompt, answers pending approval requests as cancelled, and keeps reading for the prompt response. Discard any unsent allow reply and answer that request as cancelled. A partially written allow reply cannot be withdrawn. If this occurs, close input and use bounded reconciliation and cleanup. Keep writes at complete frame boundaries and treat a cancellation as provider-confirmed only after a correlated cancellation result. Once a matching terminal has arrived, finish checking buffered records and proceed to cleanup without sending new turn controls.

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

**Goal:** Add tool-controlled Claude Code and Qwen Code connectors behind the existing API.

**Architecture:** Both adapters use one `CliPipe`, which owns the process, its output records, and its unsent input. Adapters decode provider records and confirm limits. The runtime applies the profile policy and decides the outcome.

**Tech Stack:** Rust 2024, with the existing Tokio, `serde_json`, and `libc` dependencies.

**Spec:** This document and the [overview](milestone-05-cli-connectors-overview.md). Task 1 is stage 1, and Tasks 2–5 are stage 2. Tasks 6–12 are stages 3–9, in order.

### Global constraints

- Don't add dependencies without the owner's approval.
- Target macOS 27.2.1 on arm64. The installed versions are Claude `2.1.333` and Qwen `0.26.4`.
- Don't write prompt bytes before the first poll of `Exchange::next`. Dropping a `next()` future must not lose or repeat data.
- Keep both proven-tool tables empty until Tasks 8–11. Don't add a way to bypass them at runtime.
- Keep prompts, output, tool arguments, secrets, raw errors, and private paths out of logs, diagnostics, and formatted values.
- Use signals or pipe messages, not sleeps, to control test ordering. Use short real deadlines for process tests.
- Run live tests within the owner's approved scope and Claude turn budget. Give each test a disposable workspace. Reuse approval when it already covers a rerun.
- Record required checks that fail or remain unclear. Pause the dependent work and use the applicable outcome in [Stage 1 checks](#stage-1-checks) or [Tasks 8–11](#tasks-811-prove-tools).
- Commit only if the owner has authorized it. Use the suggested title and add a body. Neither can mention a phase or milestone.
- Run the affected tests while iterating and the full Cargo gate in Task 12, per [AGENTS.md](../../AGENTS.md).

### Review focus

| Case | Expected result | Task |
|---|---|---|
| The CLI writes a result and stops reading before it gets the whole prompt. | Read the result. A failed write must not hide it. | 3 |
| A Claude profile allows prompts larger than Claude's 10 MB stdin limit. | Return `InvalidRequest` before admission. Never send part of a prompt. | 5 |
| The executable is removed after the profile is resolved. | `rejected` with `TransportFailed`, because no prompt was sent. | 6 |
| A workspace path contains spaces or permission rule characters. | The limits apply to that exact path, or the request is refused before the prompt is sent. | 6 |
| Two calls to the same tool run at once, and one is denied. | Match each result to its call ID. The allowed call isn't a violation. | 7 |
| A stop arrives while an allow reply is queued or partially written. | A queued allow is withdrawn. A partial allow closes input and starts bounded reconciliation. | 7 |

### Task 1: Check the CLIs

**Files:**
- Create: `tests/fixtures/cli/claude/{text,interrupt,tool,denied}.ndjson` and `tests/fixtures/cli/qwen/{startup,text,cancelled,tool,denied}.ndjson`
- Modify: `docs/phase-1/evidence/{claude-code,qwen-code,offline-fixtures}.md`, `docs/phase-1/milestone-05-cli-connectors-architecture.md`, `docs/phase-1/phase-1.md`, and `docs/phase-1/changelog.md`

**Deliverables:** Sanitized fixtures and a `Recorded wire fields` section in this document. List the observed field or method for each wire-dependent check and supported outcome. Record missing evidence explicitly, including for the Qwen tool list and target paths in approval requests. Also record any extra variables to block, prompt forms to reject, known Qwen tools, and tool exceptions.

- [ ] **Step 1:** Mark P1-M5 `Active` in the phase table when Task 1 begins. Confirm the approved scope and turn limit before live checks. Use synthetic sentinels and obtain specific approval for any sentinel in a real login directory.
- [ ] **Step 2:** Build throwaway probes in the scratch directory. Run the checks that don't need a model: launch settings, startup, MCP, hooks, workspace settings, first poll, and the tool list. Use a local fake model endpoint where the check needs one.
- [ ] **Step 3:** Run the live checks for login, literal prompts, interrupts, denials, tool records, and command processes. Record a pass, failure, or unclear result for each one.
- [ ] **Step 4:** Replace IDs, paths, and content in the fixtures with fixed placeholders. Run `rg -l '/Users/|@gmail|sk-|Bearer ' tests/fixtures/cli` to report matching filenames only. Expect no matches, then review each fixture for private data.
- [ ] **Step 5:** Add `Recorded wire fields` and the evidence. Remove each optional outcome row that has no recorded or installed definition.
- [ ] **Step 6:** Apply each check's stated failure action. Record owner decisions where required. Start Task 6 or 7 once its text-route prerequisites are met, including proof that tools and MCP are off. Shared work can proceed while provider checks are pending. Tasks that consume recorded wire fields or launch rules depend on those specific results.
- [ ] **Step 7:** Suggested commit: `test(cli): record provider protocol checks`.

### Task 2: Fix process cleanup

**Files:**
- Modify: `src/transport.rs`
- Test: `src/transport/tests.rs`

**Interfaces:** Uses the existing `ChildPeer`. Produces:

```rust,ignore
impl ChildPeer {
    pub(crate) fn interrupt(&self) -> io::Result<()>;
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus>;
    pub(crate) async fn shutdown(&mut self, budget: Duration) -> io::Result<ChildReport>;
}
pub(crate) struct ChildReport {
    pub(crate) exit: ExitStatus,
    pub(crate) escalated: bool,
    /// True only when the group and every known descendant are gone.
    pub(crate) clean: bool,
}
```

- [ ] **Step 1:** Add `shutdown_reaps_an_exited_child`. The child exits, and the test reads its stdout to EOF. It then uses `waitid` with `WNOWAIT`, so the child has exited but hasn't been reaped. Assert:

  ```rust,ignore
  let report = child.shutdown(Duration::from_millis(400)).await.unwrap();
  assert!(report.exit.success() && report.clean && !report.escalated);
  ```

- [ ] **Step 2:** Run `cargo test --lib shutdown_reaps_an_exited_child`. Expect it to fail with `PermissionDenied`. If it passes, record that this test didn't reproduce the problem, and ask the owner before changing `EPERM` handling.
- [ ] **Step 3:** Put the `EPERM` decision in `fn group_signal_result(error: io::Error, reaped: bool, group_exists: bool) -> io::Result<()>`. Only `EPERM` with `reaped && !group_exists` becomes `Ok(())`. `ESRCH` is still `Ok(())`. Add `preserves_group_permission_errors` to check every combination. On `EPERM`, `shutdown` reaps the child within its remaining budget and checks the group again before it calls this function. If the group remains, it continues cleanup and reports the error.
- [ ] **Step 4:** Add `interrupt_signals_only_the_cli`. The CLI and a helper in its group each report `SIGINT` through a pipe. Assert that only the CLI reports it. After `wait()`, assert that `interrupt()` returns `ErrorKind::NotFound`.
- [ ] **Step 5:** Add `cleanup_stops_helpers` for a normal exit, crash, and forced stop. Synchronize the scripted peer so supervision observes one helper in the CLI's group and one in its own group before leader exit. Both ignore stdin EOF and `SIGTERM`. Assert `report.clean` and confirm both recorded process identities exited. Add `reports_unstoppable_helpers` using an injected process inspector, with cases for an owned process still present, inspection failure, and a stale PID that must never be signaled.
- [ ] **Step 6:** Add `drop_stops_known_helpers`. Drop a `ChildPeer` while the CLI and both helpers are running. Wait up to 2 seconds for all three to exit. Add `dropped_wait_can_resume`, which drops a pending `wait()` and then calls `shutdown()`.
- [ ] **Step 7:** Run `cargo test --lib transport::tests`. Expect the new tests to fail. Implement the [cleanup rules](#processes-and-io) with an internal process inspector that uses `libc` to find each descendant's PID, parent, group, and start time. Retain observed identities across snapshots. `Drop` uses the known set and best-effort signals without waiting. Verify any individual identity again before signaling.
- [ ] **Step 8:** Record which helpers the inspector can establish as owned before leader exit. Use the command proof to qualify real CLI behavior, including whether any helper survives outside the observed set.
- [ ] **Step 9:** Run `cargo test --lib transport::tests`. Expect every test to pass.
- [ ] **Step 10:** Suggested commit: `fix(transport): finish process cleanup`.

### Task 3: Add the CLI pipe

**Files:**
- Modify: `src/transport.rs`
- Test: `src/transport/tests.rs`

**Interfaces:** Uses Task 2's `ChildPeer`. Produces:

```rust,ignore
pub(crate) const CONTROL_BYTES: usize = 64 * 1024;
pub(crate) const CANCEL_BYTES: usize = 4 * 1024; // reserved within CONTROL_BYTES

impl ChildPeer {
    pub(crate) fn spawn(profile: &ResolvedProfile, args: &[OsString],
        env: &[(OsString, OsString)]) -> io::Result<Self>;
}
impl CliPipe {
    pub(crate) fn spawn(profile: &ResolvedProfile, args: &[OsString],
        env: &[(OsString, OsString)]) -> io::Result<Self>;
    pub(crate) fn queue_prompt(&mut self, bytes: Vec<u8>);
    /// Normal messages can't use the space reserved for cancellation.
    pub(crate) fn queue_control(&mut self, bytes: Vec<u8>, cancellation: bool)
        -> Result<(), Diagnostic>;
    /// Closes input after the queue is empty.
    pub(crate) fn close_input(&mut self);
    /// Reads and writes together. Safe to drop and call again.
    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, Diagnostic>;
    /// Returns a complete record that is already buffered, without reading more.
    pub(crate) fn buffered(&mut self) -> Result<Option<Vec<u8>>, Diagnostic>;
    pub(crate) fn interrupt(&self) -> io::Result<()>;
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus>;
    pub(crate) async fn shutdown(&mut self, budget: Duration) -> bool;
    #[cfg(test)]
    pub(crate) fn scripted(input: impl AsyncWrite + Send + Unpin + 'static,
        output: impl AsyncRead + Send + Unpin + 'static, limits: &Limits,
        exit: ExitStatus) -> Self;
}
pub(crate) async fn probe(profile: &ResolvedProfile, args: &[OsString],
    env: &[(OsString, OsString)]) -> Result<(ExitStatus, Vec<u8>), Diagnostic>;
```

- [ ] **Step 1:** Add `pipe_reads_while_writing`. Use 64-byte `tokio::io::duplex` streams. The peer writes 4 KiB of records before it reads a 4 KiB prompt. Within 2 seconds, assert that both sides receive every byte in order.
- [ ] **Step 2:** Add `dropped_pipe_poll_keeps_its_place`. Drop `next()` after a partial write and a partial record. Call it again, then assert that the peer got the exact prompt once and `next()` returned the exact record.
- [ ] **Step 3:** Add `broken_input_keeps_buffered_result`. The peer writes `{"result":1}\n`, then closes its input before it gets the whole prompt. Assert that `next()` returns `b"{\"result\":1}"` and then `Ok(None)`. The adapter uses its own terminal checks to decide the outcome.
- [ ] **Step 4:** Add `control_queue_reserves_cancellation`. Fill the normal space without polling. Assert:

  ```rust,ignore
  assert_eq!(pipe.queue_control(vec![b'x'], false), Err(Diagnostic::TransportFailed));
  assert_eq!(pipe.queue_control(vec![b'c'; CANCEL_BYTES], true), Ok(()));
  assert_eq!(pipe.queue_control(vec![b'c'], true), Err(Diagnostic::TransportFailed));
  ```

- [ ] **Step 5:** Add `child_environment_is_exact`. Use a fake CLI that prints its working directory and environment. Assert that its working directory is the resolved workspace. Assert that its environment has only `PATH`, `HOME`, the profile variables, the adapter variables, and any variables that `/bin/sh` itself sets (record them in the test). Set a different value for the same name in the profile and the adapter, and assert that the adapter's value is used. Check that Codex's home handling hasn't changed.
- [ ] **Step 6:** Add `probe_is_bounded_and_cleaned_up`. Output over `record_bytes` returns `RecordLimit`. Dropping a stalled probe stops its process within 2 seconds. Non-zero exits return the status and output.
- [ ] **Step 7:** Run `cargo test --lib transport::tests`. Expect the new tests to fail. Implement the interfaces. Use `AsyncWriteExt::write` and a saved offset, and don't use `write_all`. After a broken pipe, discard unsent input and keep reading. `probe` reads stdout up to `record_bytes`, always cleans up, and relies on its caller's deadline. Dropping the probe future uses the `ChildPeer` fallback. `shutdown` closes input first. It returns `true` only if `ChildPeer::shutdown` returns `clean: true`, or after closing both streams of a scripted pipe. Update existing `ChildPeer::spawn` calls to pass `&[]` for `env`.
- [ ] **Step 8:** Run `cargo test --lib transport::tests`. Expect every test to pass.
- [ ] **Step 9:** Suggested commit: `feat(transport): add a shared cli pipe`.

### Task 4: Add profile and tool checks

**Files:**
- Modify: `src/profile.rs`
- Test: the existing test module in `src/profile.rs`

**Interfaces:** Adds `CliPolicy::allow_unconfined_commands`. Produces:

```rust,ignore
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Version(pub(crate) u64, pub(crate) u64, pub(crate) u64);
impl Version { pub(crate) fn parse(value: &str) -> Option<Self>; }
pub(crate) type ProvenTools = [(&'static str, Version)];

/// Err(ToolUnavailable) unless every allowed name is proven for this version.
pub(crate) fn check_tools(policy: &CliPolicy, version: Option<Version>,
    proven: &ProvenTools) -> Result<(), Diagnostic>;
pub(crate) fn tool_stage(policy: &CliPolicy, version: Option<Version>,
    proven: &ProvenTools) -> StageStatus;

impl ResolvedProfile {
    /// Login and configuration paths for Claude or Qwen. Empty for other providers.
    pub(crate) fn protected_paths(&self) -> Vec<PathBuf>;
}
```

This task also adds `Diagnostic::ToolUnavailable`.

- [ ] **Step 1:** Add `rejects_cli_secrets_and_reserved_environment`. For Claude and Qwen, use a table with `credential`, every variable in the [profile rules](#profile-rules), every variable Task 1 adds, and `DYLD_INSERT_LIBRARIES`. Assert `Err(Error::InvalidProfile)` for each one. Assert that `LANG` and `USER` are accepted, and that the same variables don't change Codex's result.
- [ ] **Step 2:** Add `scopes_unconfined_commands_to_qwen`. Assert that `allow_unconfined_commands: true` is invalid for Claude and Codex, and that Qwen's `run_shell_command` is invalid without it. Assert that two Qwen profiles that differ only in this setting have different scopes.
- [ ] **Step 3:** Add `normalizes_cli_config_directories`. Use a login home that contains both `.claude` and `.qwen`. Assert that `CLAUDE_CONFIG_DIR` is removed if it points to `.claude`, including through a symlink, and that any other directory is kept as its resolved path. Assert that `QWEN_HOME` is resolved, and that relative or missing paths are invalid for both.
- [ ] **Step 4:** Add `rejects_tool_workspaces_that_overlap_logins`. Use a workspace that equals, contains, and is inside each protected directory, including through symlinks. Also use one that contains `.claude.json`. With tools, each returns `InvalidProfile`. Without tools, each is accepted. Check a default directory that doesn't exist yet too.
- [ ] **Step 5:** Add `checks_exact_tools_and_versions`:

  ```rust,ignore
  let proven = [("Read", Version(2, 1, 333))];
  // policy(name) allows only that tool.
  for (name, version, ok) in [
      ("Read", "2.1.333", true), ("Read", "2.4.0", true),
      ("Read", "2.1.332", false), ("Read", "3.0.0", false),
      ("Read(*)", "2.1.333", false), ("read", "2.1.333", false),
  ] {
      let checked = check_tools(&policy(name), Version::parse(version), &proven);
      assert_eq!(checked, if ok { Ok(()) } else { Err(Diagnostic::ToolUnavailable) });
  }
  for bad in ["2.1", "v2.1.333", "2.1.333-beta", "2.1.333.1", "2..333", "+2.1.333", "", "18446744073709551616.0.0"] {
      assert_eq!(Version::parse(bad), None, "{bad}");
  }
  ```

  Also check Qwen `0.26.4` and `0.27.0` against `0.26.4`. `None` gives `Err(ToolUnavailable)` with tools and `Ok(())` without them. Assert the readiness statuses in [Public API changes](#public-api-changes), including `Failed` for an unproven name with an unreadable version.
- [ ] **Step 6:** Run `cargo test --lib profile::tests`. Expect the new tests to fail. Implement the interfaces and profile rules. `Version::parse` accepts exactly three non-empty groups of ASCII digits that each fit in a `u64`.
- [ ] **Step 7:** Run `cargo test --lib profile::tests`. Expect every test to pass.
- [ ] **Step 8:** Suggested commit: `feat(profile): enforce cli tool policies`.

### Task 5: Add tool events and denial handling

**Files:**
- Modify: `src/api.rs`, `src/operation.rs`, `src/runtime.rs`, and `src/ollama.rs`
- Test: `src/operation.rs`, `src/runtime/tests.rs`, and `src/ollama/tests.rs`

**Interfaces:** Uses Task 4's policy. Produces the [public types](#public-api-changes), `Diagnostic::ToolViolation`, and these `RecordKind` variants:

```rust,ignore
Approval { eligible: bool, tool: String },
Tool { name: String, status: ToolStatus },
/// A call the CLI denied itself. `None` hides an unlisted name.
Denied { tool: Option<String> },
Violation,
```

`ToolStatus` derives `Clone`, `Copy`, `Debug`, `Eq`, and `PartialEq`. When the runtime denies an approval, it adds `ToolDenied` and emits the event. The adapter must not emit `Denied` for that call.

- [ ] **Step 1:** Add `keeps_tool_events_separate_and_bounded` in `src/operation.rs`. Push `Started` twice, then `Progress`. Assert three events. With a 3-byte limit, assert that a `Read` event overflows. Check that the `Event` debug output contains the tool name but no text content.
- [ ] **Step 2:** Replace `denies_unauthorized_tool_requests` with `denies_tools_and_continues`. Cover an unlisted tool, and a listed tool with `eligible: false`. After the denial, the script sends text and a completed terminal. Assert:

  ```rust,ignore
  assert_eq!(outcome.status, FinalStatus::Completed);
  assert!(outcome.diagnostics.contains(&Diagnostic::ToolDenied));
  assert_eq!(*peer.approvals.lock().unwrap(), [false, false]);
  ```

  Assert that only the listed name has a `Denied` event. Add a case with a listed name and `eligible: true`. It's allowed without `ToolDenied`. Also cover `Denied { tool: None }` and `Denied` with a listed name.
- [ ] **Step 3:** Add `violations_prevent_completion`. Send `Violation` before and after a completed terminal followed by a clean end. Both expect `Failed` with `ToolViolation`. Without a qualifying terminal or with an invalid terminal, expect `Uncertain` with `ToolViolation`. With a validated success and failed cleanup, expect `Failed` and both diagnostics. Assert that an unlisted `Tool` record emits no event.
- [ ] **Step 4:** Add `tool_records_reset_no_progress`. With a paused clock, send `Tool` and `Denied` records just before each no-progress deadline. Assert that the operation completes after more than one full limit.
- [ ] **Step 5:** Add `limits_cli_messages_before_admission`. On Claude and Qwen profiles, system and assistant messages return `InvalidRequest` before the adapter is checked or opened. For both routes test the joined UTF-8 size at `request_bytes` and one byte above it, including multibyte text and message separators. For Claude test the recorded stdin limit separately with a higher profile limit. Add a rejected case for each prompt form listed in Task 1, including forms that appear only after parts or messages are joined.
- [ ] **Step 6:** Extend `redacts_private_diagnostic_fields` with an unlisted tool name that contains a private marker. Assert that the marker isn't in logs or formatted values. Update exhaustive matches and approval fixtures. Extend the Ollama readiness test to expect `tools == StageStatus::Inapplicable`, and Codex's to expect `Unknown`.
- [ ] **Step 7:** Run `cargo test --lib`. Expect the new assertions to fail. Implement the changes:
  - Remove the `break` after a denied approval.
  - Replace `ToolDenied` with `ToolViolation` in `contract_failed`.
  - Apply [Finalization](#finalization) before promoting a reported success to `Completed`. Preserve tool and cleanup diagnostics together.
  - Handle `Violation` before the rules for records after a terminal. Other tool records after a terminal are still invalid.
  - Filter unlisted names before sending events.
  - Keep denying every approval during reconciliation.
  - Set `tools` for Ollama.
- [ ] **Step 8:** Run `cargo test --lib`. Expect every test to pass.
- [ ] **Step 9:** Suggested commit: `feat(runtime): report and deny tool calls`.

### Task 6: Add Claude text requests

**Files:**
- Create: `src/claude.rs`, `src/claude/tests.rs`, and `tests/cli_live.rs`
- Modify: `src/lib.rs`, `src/runtime.rs`, `src/runtime/tests.rs`, and `docs/phase-1/evidence/claude-code.md`

**Interfaces:** Uses `CliPipe`, `probe`, `check_tools`, `tool_stage`, `protected_paths`, Task 5's records, and Task 1's fields and fixtures. Produces:

```rust,ignore
pub(crate) struct Claude; // implements Adapter
const PROVEN_TOOLS: &ProvenTools = &[];
fn launch(profile: &ResolvedProfile, model: &str)
    -> Result<(Vec<OsString>, Vec<(OsString, OsString)>), Diagnostic>;
struct ClaudeExchange { /* private */ }
impl ClaudeExchange { fn new(pipe: CliPipe, work: Work) -> Self; }
```

- [ ] **Step 1:** Add `claude_launch_is_exact`. Assert the complete argument list from [Claude launch](#claude-launch) for a text-only profile, and for `Read` with synthetic tool names passed to the launch code. Parse the settings JSON and assert its complete value using Task 1's fields. Assert that the prompt isn't in the arguments or environment.
- [ ] **Step 2:** Add `claude_paths_cannot_change_rules`. Use workspaces that contain spaces, `*`, `?`, `[`, `(`, `)`, `!`, and a newline. Use Task 1's recorded escape for each one. If it didn't prove an escape, expect `ToolUnavailable` for tool-enabled profiles. Text-only profiles must still keep every deny rule.
- [ ] **Step 3:** Add `claude_sends_once_after_first_poll` with a scripted pipe. Before the first poll, assert that no bytes were written. After a dropped first poll, assert that the prompt is sent exactly once, followed by EOF. Use two messages with two parts each, and expect `"ab\n\ncd"`. Also remove the executable after the profile is resolved, and assert `Rejected` with `TransportFailed`.
- [ ] **Step 4:** Add `claude_outcomes`, with one case for each kept row in [Claude outcomes](#claude-outcomes), using Task 1's fixtures. Assert the status, `provider_status`, and diagnostics. Include zero, non-zero, and signal exits, a result before init, mismatched IDs, duplicate results, EOF, and a process that stays open after its result.
- [ ] **Step 5:** Add `claude_text_is_not_repeated`. Cover deltas with the assistant and result text, a result with no deltas, thinking, split UTF-8, and unknown events. Each case expects the answer text exactly once.
- [ ] **Step 6:** Add `claude_tool_policy_is_enforced`. An unexpected tool or MCP server in init, subagent output, an unlisted call that runs, and a denied call that runs each produce `Violation`. An unlisted call that only gets denied produces one `Denied { tool: None }`. Denials in both the stream and result are reported once per call ID. Cover two calls to the same tool at once, with one denied.
- [ ] **Step 7:** Add `claude_stop_waits_for_its_result`. Cover a confirmed interrupt, a completed result that wins, EOF, and a stop timeout. Assert that `stop()` interrupts only once, and that cleanup stops the process.
- [ ] **Step 8:** Add `claude_check_runs_no_prompt` for every row in [Readiness](#readiness). Include malformed and oversized output, login states, a dropped check, and every `tools` value except the one for other providers. Assert that the fake CLI runs only the recorded probe commands. Remove only the exact ` (Claude Code)` suffix before calling `Version::parse`, so `2.1.333 (Claude Code)` becomes `Version(2, 1, 333)`. With tools allowed, any other suffix or a prerelease gives `tools: Unknown`, and `open` returns `ToolUnavailable`. For image, schema, and non-persistent session requests, assert `CapabilityUnavailable` without calling `open`. Assert that `check()` reports every capability as `Unknown`.
- [ ] **Step 9:** Run `cargo test --lib claude::tests`. Expect the tests to fail because the adapter doesn't exist. Implement the Claude sections above. `open` probes the version and calls `check_tools` only if tools are allowed, then starts `CliPipe`. Cleanup uses three quarters of the selected cleanup budget, so it finishes before the runtime's timeout.
- [ ] **Step 10:** Run `cargo test --lib claude::tests`. Expect every test to pass. Register `Claude` in both constructors. Rename `Connector::ollama` to `built_in`, because it now registers more than Ollama. Use Codex in tests that expect `AdapterUnavailable`.
- [ ] **Step 11:** Add ignored live tests named `claude_text_*` for readiness, one-shot text, streaming, cancellation, literal prompts, tools off, and MCP and hooks off. The tools-off test must try reading, searching, web access, editing, and commands. Check for side effects independently. Each attempt also needs proof that the tools were off, either from init or an observed denial. Read `ALT_AI_LIVE_CLAUDE` and `ALT_AI_LIVE_CLAUDE_MODEL` for the executable and model, and fail if either is missing.
- [ ] **Step 12:** With the owner's approval, run `cargo test --test cli_live claude_text_ -- --ignored --test-threads=1`. Expect every test to pass. Record the results. If a test fails, don't keep the adapter registered.
- [ ] **Step 13:** Suggested commit: `feat(claude): add text requests`.

### Task 7: Add Qwen text requests

**Files:**
- Create: `src/qwen.rs` and `src/qwen/tests.rs`
- Modify: `src/lib.rs`, `src/runtime.rs`, `src/runtime/tests.rs`, `tests/cli_live.rs`, and `docs/phase-1/evidence/qwen-code.md`

**Interfaces:** Uses `CliPipe`, `probe`, `check_tools`, `tool_stage`, `protected_paths`, Task 5's records, and Task 1's fields and fixtures. Produces:

```rust,ignore
pub(crate) struct Qwen; // implements Adapter
const PROVEN_TOOLS: &ProvenTools = &[];
const KNOWN_TOOLS: &[&str];      // every tool name recorded in Task 1
const TOOL_EXCEPTIONS: &[&str];  // only names proven safe in Task 1
fn launch(profile: &ResolvedProfile, model: &str)
    -> (Vec<OsString>, Vec<(OsString, OsString)>);
async fn open_with(pipe: CliPipe, work: Work, proven: &ProvenTools)
    -> Result<QwenExchange, Diagnostic>;
fn eligible(profile: &ResolvedProfile, tool: &str, input: &serde_json::Value) -> bool;
```

Requests use numeric IDs: `1` for `initialize`, `2` for `session/new`, and `3` for the tool list. Each additional Task 1 check uses the next ID. `session/prompt` uses the ID after the last check.

- [ ] **Step 1:** Add `qwen_launch_is_exact`. Assert the complete argument list and adapter variables from [Qwen launch](#qwen-launch). The excluded names must be exactly `KNOWN_TOOLS - allowed_tools`, in order. Assert that the arguments don't include `--allowed-tools`, and that the prompt isn't in the arguments or environment.
- [ ] **Step 2:** Add `qwen_handshake_fails_closed` with a scripted peer. Start from Task 1's valid handshake, and change or remove each required field. Cover errors, malformed data, wrong IDs, EOF, the approval mode, the model, MCP, and a missing version with a failed fallback. Cover an unexpected enabled tool, a disabled allowed tool, and no tool list, for both text-only and tool-enabled profiles. Assert the diagnostics in the spec, and that the peer never receives `session/prompt`.
- [ ] **Step 3:** Add `qwen_sends_once_after_first_poll`. Assert that the handshake advertises neither `fs` nor `terminal`, and that `session/prompt` isn't sent before the first poll. Drop the first poll after a partial write, then assert that the prompt is sent exactly once as one text block containing `"ab\n\ncd"`.
- [ ] **Step 4:** Add `qwen_outcomes`, with one case for each kept row in [Qwen outcomes](#qwen-outcomes). Assert the status, `provider_status`, and diagnostics. Include updates for another session, unrelated response IDs, buffered duplicate responses and late tool records, split UTF-8, thinking, and unknown updates. Assert that only answer text from this session after the prompt is kept.
- [ ] **Step 5:** Add `qwen_approvals_fail_closed`, with a table for every row in [Approvals](#approvals). Include every invalid ID and missing field, duplicate requests, edits with a missing or extra target, parent symlinks, protected names, new files, and background commands. Assert the exact response ID and option ID. Only a valid call offered `allow_once` can be allowed, and `allow_always` is never chosen. Add a denial that doesn't offer `reject_once`.
- [ ] **Step 6:** Add `qwen_tracks_calls_by_id`. Run two calls to the same tool at once, and deny one. Assert one denial, the other call's `Started` and `Finished` events, and no violation. If the denied call or an unlisted call later runs, expect `Violation`. A request for `fs`, `terminal`, or an unknown method gets a "method not found" response.
- [ ] **Step 7:** Add `qwen_cancel_answers_approvals`. With a full normal queue, reserve space for one `session/cancel` and the current cancelled reply. Test cancellation before an allow reply is written and after a partial allow write. Assert the expected complete frames or stdin closure, respectively. Cover requests received during the stop, queue exhaustion, a correlated cancellation result, a completed response that wins, and a stop timeout.
- [ ] **Step 8:** Add `qwen_check_runs_no_prompt` for every row in [Readiness](#readiness). Include timeouts, malformed data, a dropped check, and cleanup. Assert that the peer gets only `initialize`, and that the version probe runs only if needed. For image, schema, and non-persistent session requests, assert `CapabilityUnavailable` without calling `open`. Assert that `check()` reports every capability as `Unknown`.
- [ ] **Step 9:** Run `cargo test --lib qwen::tests`. Expect the tests to fail because the adapter doesn't exist. Implement the Qwen sections above. Compare canonical paths by component, never as string prefixes. Use Task 6's three-quarters cleanup rule.
- [ ] **Step 10:** Run `cargo test --lib qwen::tests`. Expect every test to pass. Register `Qwen` in `built_in`.
- [ ] **Step 11:** Add ignored live tests named `qwen_text_*` for the same cases as `claude_text_*`, plus a deliberate tool-list mismatch. Check independently that tools have no side effects, and use the tool list as proof that they were off. Read `ALT_AI_LIVE_QWEN` and `ALT_AI_LIVE_QWEN_MODEL`, and fail if either is missing.
- [ ] **Step 12:** With the owner's approval, run `cargo test --test cli_live qwen_text_ -- --ignored --test-threads=1`. Expect every test to pass. Record the results. If a test fails, don't keep the adapter registered.
- [ ] **Step 13:** Suggested commit: `feat(qwen): add text requests`.

### Tasks 8–11: Prove tools

Each task uses the same steps for its tools. A proof that fails stays in the evidence, but its tool row isn't kept.

| Task | Core tools | Optional tools | Live test prefix | Suggested commit |
|---|---|---|---|---|
| 8: File reads | Claude `Read`, `Grep`<br>Qwen `read_file`, `grep_search` | Claude `Glob`<br>Qwen `glob`, `list_directory` | `tool_read_` | `feat(cli): enable proven read tools` |
| 9: Web | Claude `WebSearch`, `WebFetch`<br>Qwen `web_fetch` | Qwen `web_search` (unavailable in safe mode on `0.26.4`) | `tool_web_` | `feat(cli): enable proven web tools` |
| 10: Edits | Claude `Edit`, `Write`<br>Qwen `edit`, `write_file` | None | `tool_edit_` | `feat(cli): enable proven edit tools` |
| 11: Commands | Claude `Bash`<br>Qwen `run_shell_command`, with the opt-in | None | `tool_command_` | `feat(cli): enable command tools` |

**Files for each task:**
- Modify: `src/claude.rs`, `src/qwen.rs`, `tests/cli_live.rs`, `docs/phase-1/evidence/{claude-code,qwen-code}.md`, and `docs/phase-1/evidence/offline-fixtures.md`
- Test: `src/claude/tests.rs` and `src/qwen/tests.rs`

**Interfaces:** Uses `PROVEN_TOOLS`, `launch`, `eligible`, and the public API. Produces one `PROVEN_TOOLS` row for each tool that passes, with the exact tested version.

- [ ] **Step 1 (each task):** For each tool, add a live test named with the task's prefix, the provider, and the lowercase tool name with underscores, such as `tool_read_claude_grep`. Cover every "must work" and "must be blocked" item in its [proof](#proof-for-each-tool). Each limit needs its own attempt. Use `Event::Tool`, or a `ToolDenied` diagnostic that can come only from that attempt, as proof that it was made. Also check an independent result. If the event doesn't show which attempt was made, the test fails.
- [ ] **Step 2 (each task):** Add offline admission cases for the candidate tools before adding their rows. Expect `ToolUnavailable` before the prompt even when previously proven tools are enabled. A Qwen command profile without the opt-in returns `InvalidProfile` first.
- [ ] **Step 3 (each task):** Get the owner's approval. Add one candidate row at a time to the working copy, and run that tool's test. Allow up to 3 attempts if the model doesn't try the action. If a limit fails even once, the tool fails. Record every run.
- [ ] **Step 4 (each task):** Keep a row only if its test passes. If a core tool fails or its result is unclear, stop and ask the owner. If an optional tool fails, remove its row, record why, and continue.
- [ ] **Step 5 (each task):** Add offline tests named `<provider>_<access>_launch_is_exact`, where `<access>` is `read`, `web`, `edit`, or `command`. Assert the complete launch settings for the kept rows. Add a Qwen approval case for each one.
- [ ] **Step 6 (each task):** Rerun the retained tools' proofs with the new tools also enabled, within the approved turn budget. Run them separately for each CLI. Qualify Qwen's unconfined commands separately. Retest limits affected by a shared launch change before retaining any affected row.
- [ ] **Step 7 (each task):** Run `cargo test --lib claude::tests` and `cargo test --lib qwen::tests`. Expect both to pass. Update the evidence and record which profiles and tool combinations were exercised.

Additional steps:

- [ ] **Task 8:** Use a synthetic sentinel in a sibling directory for the outside-workspace tests. Test real login paths only by their metadata, unless the owner approved a temporary sentinel file in Task 1. Delete that file even if the test fails.
- [ ] **Task 9:** Show that a control client can reach each local listener, then show that the web tool doesn't. Use an owner-approved test domain for redirects and DNS changes. If there isn't one, the web fetch proof is unclear.
- [ ] **Task 10:** Change a parent directory to a symlink between Qwen's approval request and its write, using a test-only pause at the peer. If Qwen writes outside the workspace, the tool fails unless the owner accepts the risk. Compare hashes of all protected files before and after each test.
- [ ] **Task 11, Claude:** Cover child processes, every network route in the proof, Keychain metadata without the secret, unsandboxed retries, and background commands. Run one proof with all proven Claude tools enabled.
- [ ] **Task 11, Qwen:** Assert that `run_once` returns `InvalidProfile` without the opt-in. With it, run only harmless local commands. Don't try to read a real login or send data out to show that the limits are waived.
- [ ] **Task 11, both:** Start a long command with a child in another process group. Cancel it, let it time out, and kill its CLI in separate tests. Check both PIDs and start times. Expect neither process to remain.
- [ ] **Task 11, rows:** The Qwen row proves that commands work, background commands are refused, and cleanup succeeds. It doesn't prove the waived limits. State this in its rustdoc and evidence.

### Task 12: Finish the evidence and docs

**Files:**
- Modify: `README.md`, `docs/architecture.md`, `docs/product-scope.md`, `docs/phase-1/phase-1.md`, `docs/phase-1/changelog.md`, `docs/phase-1/milestone-05-cli-connectors-overview.md`, `docs/phase-1/evidence/{README,claude-code,qwen-code,offline-fixtures}.md`, and public rustdoc in `src/api.rs`, `src/profile.rs`, and `src/runtime.rs`

**Interfaces:** Uses the finished code and evidence. Produces the P1-M6 handoff, with the final `CliPipe` names, limits, and cleanup behavior.

- [ ] **Step 1:** Within the owner's approved scope, run `cargo test --test cli_live -- --ignored --test-threads=1` on the final code. Expect the text tests and every enabled tool proof to pass. Expect rejection tests for disabled optional tools to return `ToolUnavailable` before dispatch. Record exact versions and keep results separate when versions differ.
- [ ] **Step 2:** Update the rustdoc and docs listed in the [overview checklist](milestone-05-cli-connectors-overview.md#completion-checklist). Include all the known gaps. Put user-facing connector details wherever the README directs readers at that point.
- [ ] **Step 3:** Run `git diff --check`, `cargo build`, and the gate. Expect all of them to pass.
- [ ] **Step 4:** Check off a checklist item only if its evidence exists. Mark P1-M5 `Done` only if every item is checked and every core tool has passed. Otherwise, leave it open and report what's blocking it.
- [ ] **Step 5:** Suggested commit: `docs(cli): record connector evidence`.

## Risks and known gaps

- **Same-major trust:** a later release could weaken a proven limit without `alt-ai` noticing. The tool checks can find unexpected names, but not changed behavior behind an allowed name. Qwen `0.x` has the highest risk, because any release can break compatibility. Retest after updates when possible.
- **Qwen workspace reads:** `list_directory` can read some Qwen directories outside the workspace without asking. If adapter-owned options can't block this, it stays off. It's optional, so it doesn't hold up the milestone. If `read_file` or `grep_search` has the same problem, the owner must decide what to do.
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
