# P1-M14 — Opt-in Claude Code tools and hooks

Status: Active

Add and qualify an explicit Claude Code profile opt-in for one-shot and streaming text with tools and hooks governed by Claude Code and its administrator. The qualified P1-M12 tools-off profile remains the default.

## Prerequisites and scope

- Start after the [P1-M13 refactor](milestone-13-refactoring-overview.md#completion-evidence) and hand qualified profiles to [P1-M8](milestone-08-release-qualification-overview.md).
- The owner settled the profile setting, tool events and check, configuration sources, and prompt rules. Prompt commands are a separate opt-in. [Changelog](changelog.md).
- Obtain owner approval to let the reference host's managed `PreToolUse` command hook run. In P1-M12 that hook caused the approval reviewer to reject the tool-enabled launch before the process started. A live test budget alone does not cover it. [P1-M12 evidence](evidence/claude-code.md#p1-m12-pre-dispatch-investigation).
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
- [ ] Record the exact opt-in launch, installed CLI version, effective model, tool inventory, permission behavior, and active configuration sources.
- [ ] Verify one-shot text, streaming, and `Client::check` through `Client::run` with a benign tool action. Observe hook activity independently of the connector's records.
- [ ] Verify cancellation through the operation handle. Record whether tool or hook descendant processes survive cancellation and shutdown.
- [ ] Verify bounded output handling, outcome reconciliation, and redaction of tool diagnostics. Document which events and cleanup outcomes the connector can establish.
- [ ] Rerun the tools-off live baseline on the same executable.
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation): fmt, clippy `-D warnings`, and 193 tests passed on 2026-12-02 (scripted only; rerun after live work).
- [x] Update rustdoc, `README.md`, the [user guide](../user-guide.md#security-warnings) opt-in warning, [troubleshooting](../troubleshooting-guide.md), the [glossary](../glossary.md), the Claude entry in [product scope](../product-scope.md), and the P1-M14 status in [Phase 1](phase-1.md).
- [ ] Hand verified profiles and regression commands to P1-M8.
