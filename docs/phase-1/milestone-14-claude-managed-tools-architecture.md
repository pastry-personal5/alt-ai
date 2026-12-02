# P1-M14 — Opt-in Claude Code tools and hooks architecture

Status: Done

Two Claude-only profile opt-ins: managed tools, which delegate tool and hook policy to Claude's managed settings, and prompt commands. Both reuse the existing print-mode transport, credentials, limits, and operation lifecycle. The owner's decisions are in the [changelog](changelog.md).

## Profile and policy

- `ConnectorConfig::Claude` carries [`ClaudeConfig`](../../src/api/profile.rs) with three fields: `cli`, `managed_tools`, and `prompt_commands`. `From<CliConfig>` builds the tools-off default. Qwen keeps `CliConfig` and has no new rejection path.
- Tools-off keeps the exact P1-M12 launch and its pre-dispatch rejection of a nonempty `allowed_tools`.
- `managed_tools` also requires an empty `allowed_tools`; a nonempty set is withheld with `ToolUnavailable`. Profile resolution rejects a workspace that overlaps the login paths (`overlaps_login` in [cli.rs](../../src/connector/cli.rs)), because Claude's tools can read the workspace.
- `prompt_commands` requires `managed_tools`; profile resolution rejects it otherwise. The owner confirmed this requirement; see the [changelog](changelog.md). With it set, prompts skip the leading-slash and `@` rejections. The empty-prompt and size checks still apply.
- Never pass `bypassPermissions` or another broader permission mode. A tool that Claude's policy enables doesn't count as an alt-ai tool-policy violation. Preserve diagnostic and log redaction.

## Launch arguments

`arguments()` in the [Claude connector](../../src/connector/claude/mod.rs) starts from the tools-off list.

| Argument | Opt-in |
|---|---|
| Print, stream-JSON, partial messages, `--no-session-persistence`, `--model=`, inline `--settings` | Kept. |
| `--permission-mode dontAsk`, `--permission-prompts none` | Kept. Readiness stays prompt-free, and a tool the policy doesn't allow is denied rather than left waiting. |
| `--safe-mode`, `--restricted`, `--setting-sources ""`, `--strict-mcp-config` | Kept. Only managed policy loads. |
| `--tools` | Omitted with `managed_tools`, so managed policy chooses the inventory. |
| `--disable-slash-commands` | Omitted with `prompt_commands`. |

Hook-specific flags come from the installed `--help` and live behavior, not from memory.

## Wire decoding

These are the opt-in deltas in `ClaudeExchange::decode`:

- **Init tools:** every valid name is accepted as the registered inventory, which then replaces `allowed_tools` for completion reconciliation. A `Completed` terminal with an unfinished or errored call is still a violation.
- **`Event::Tool`:** names come from the registered inventory. The runtime supervisor forwards them through `connector::managed_tools`.
- **Hook records:** top-level `hook_started`, `hook_progress`, and `hook_response` become `Progress`, and their payloads are dropped. Tools-off still treats them as violations.
- **Still violations:** a nonempty `mcp_servers`, `task_*` records, and any record with a non-null `parent_tool_use_id`, including nested hooks.
- **`check()`:** the tools stage reports `Unknown` with `managed_tools`.
- **Hook timing:** hooks are accepted without a session or terminal check. On `2.1.334` the managed `PreToolUse` hook records arrived only between init and the result, which matches the scripted coverage. [P1-M14 evidence](evidence/claude-code.md#p1-m14-managed-tools-qualification).

## Verification

1. Scripted peers verify launch arguments, conflict rejection, prompt rules, inventory events, hook handling, and the violations that remain. [Tests](../../src/connector/claude/tests.rs).
2. Confirm the effective launch on the reference installation. Record the tool inventory, permission behavior, active configuration sources, and the managed hook's activity, using benign controls in a disposable workspace.
3. Run approved live one-shot, streaming, and cancellation checks through `Client::check` and `Client::run` with Sonnet 4.6. Confirm tool and hook activity through a side channel, such as a marker file or the hook's own output. Record whether descendant processes survive cancellation and shutdown. Rerun the tools-off baseline.
4. Qualify only the observed scope. Record the executable version, effective model, reproduction commands, and limitations for the release matrix.
