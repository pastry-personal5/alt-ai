# P1-M14 — Opt-in Claude Code tools and hooks

Status: Done

Add and qualify an explicit Claude Code profile opt-in for one-shot and streaming text with tools and hooks governed by Claude Code and its administrator. The qualified P1-M12 tools-off profile remains the default.

## Prerequisites and scope

- Start after the [P1-M13 refactor](milestone-13-refactoring-overview.md#completion-evidence) and hand qualified profiles to [P1-M8](milestone-08-release-qualification-overview.md).
- The owner settled the profile setting, tool events and check, configuration sources, and prompt rules. Prompt commands are a separate opt-in. [Changelog](changelog.md).
- The owner approved letting the reference host's managed `PreToolUse` command hook run, with a budget of at most 10 prompts. In P1-M12 that hook caused the approval reviewer to reject the tool-enabled launch before the process started. [P1-M12 evidence](evidence/claude-code.md#p1-m12-pre-dispatch-investigation).
- Use the installed Claude Code CLI, its existing login, and the active administrator policy. Record the effective configuration and obtain the approved live test budget before dispatching authenticated prompts. Use Sonnet 4.6 for [live tests](../contribution-guide.md#live-tests).
- Keep the opt-in profile’s alt-ai `allowed_tools` empty. Claude Code owns tool selection, permission decisions, and hook execution. The [architecture plan](milestone-14-claude-managed-tools-architecture.md) defines the qualification boundary.
- Review the [user guide warnings](../user-guide.md#security-warnings) before enabling the opt-in profile.
- Scope this milestone to one-shot text, streaming, and cancellation. Native sessions, compaction, structured output, and image input retain their existing qualification requirements.

## Completion checklist

Record live evidence in a P1-M14 section of the [Claude Code evidence](evidence/claude-code.md).

- [x] Default Claude profiles keep the exact P1-M12 tools-off launch. A scripted test compares the arguments. (`runs_exact_text_launch_through_connector`)
- [x] Scripted tests verify explicit opt-in, and that conflicting settings are rejected before launch: nonempty `allowed_tools`, a workspace that overlaps login paths, or `prompt_commands` without `managed_tools`. (`managed_profiles_reject_conflicts_before_launch`)
- [x] Scripted tests verify the opt-in decoder rules for tool, hook, MCP, subagent, and unfinished-call records, plus `check()` reporting `tools: Unknown`. (`managed_tools_*`, `hooks_and_unlisted_inventory_stay_violations_when_tools_are_off`)
- [x] Scripted tests verify that `prompt_commands` passes `@` and leading-slash prompts, drops `--disable-slash-commands`, and still rejects empty prompts. (`prompt_commands_are_a_separate_opt_in`)
- [x] Record the exact opt-in launch, installed CLI version, effective model, tool inventory, permission behavior, and active configuration sources. ([Evidence](evidence/claude-code.md#p1-m14-managed-tools-qualification))
- [x] Verify one-shot text, streaming, and `Client::check` through `Client::run` with a benign tool action. Observe hook activity independently of the connector's records. (`claude_managed_tools_live`; raw `--include-hook-events` and `--debug hooks` captures)
- [x] Verify cancellation through the operation handle. Record whether tool or hook descendant processes survive cancellation and shutdown. (`claude_managed_tools_live`: no tool was running, so there were no descendants; the CLI had exited by the time the result returned. Cancellation during a tool call is unobserved.)
- [x] Verify bounded output handling, outcome reconciliation, and redaction of tool diagnostics. Document which events and cleanup outcomes the connector can establish. Reconciliation was verified live. Bounds and redaction are covered by scripted tests. ([Evidence](evidence/claude-code.md#p1-m14-managed-tools-qualification))
- [x] Rerun the tools-off live baseline on the same executable. (`claude_text_` selector, 2 passed)
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation): fmt, clippy `-D warnings`, and 193 tests passed (13 ignored) after the live work on 2026-12-02.
- [x] Update rustdoc, `README.md`, the [user guide](../user-guide.md#security-warnings) opt-in warning, [troubleshooting](../troubleshooting-guide.md), the [glossary](../glossary.md), the Claude entry in [product scope](../product-scope.md), and the P1-M14 status in [Phase 1](phase-1.md).
- [x] Hand verified profiles and regression commands to P1-M8. ([Release handoff](#release-handoff))

## Release handoff

The qualified profile is `ClaudeConfig { managed_tools: true, prompt_commands: false }` with an empty `allowed_tools`. Its scope is one-shot text, streaming, and cancellation, on Claude Code `2.1.334` with `claude-sonnet-4-6` and the reference host's managed policy.
- The only tool exercised live was one workspace `Read`. The other 24 registered tools are unobserved, including `Edit`, `Write`, `NotebookEdit`, `WebSearch`, and `EnterWorktree`.
- Cancellation was observed only on a turn with no tool running. Cleanup of a running tool or hook process is unobserved.
- Turns that delegate to a subagent (`Agent`/`Task`) end as violations. They are outside the qualified scope.
- `prompt_commands` has scripted coverage only. Qualify it live before enabling it in a release.
- Before rerunning, P1-M8 records the release host's managed settings and hooks and obtains owner approval for any managed hook that can run. A different policy or CLI version needs a new inventory capture. [Evidence](evidence/claude-code.md#p1-m14-managed-tools-qualification).

Run the offline suite with `cargo test --lib connector::claude::tests`. The live selectors, which use about 6 prompts, are `connector::claude::tests::claude_managed_tools_live` and `connector::claude::tests::claude_text_`. Run them with `--ignored --test-threads=1`, `ALT_AI_LIVE_CLAUDE`, and `ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6`.
