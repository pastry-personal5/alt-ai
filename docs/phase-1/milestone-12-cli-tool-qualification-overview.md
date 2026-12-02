# P1-M12 — Claude Code text-only disposition

Status: Done

Keep the installed Claude Code CLI and its managed configuration. The project owner approved closing P1-M12 with the qualified tools-off, one-shot and streaming text route for 1.0.0. [P1-M14](milestone-14-claude-managed-tools-overview.md) plans a separate opt-in for Claude-managed tools and hooks.

## Candidate disposition

Core candidates `Read`, `Grep`, `WebSearch`, `WebFetch`, `Edit`, `Write`, and `Bash`, and optional `Glob`, were all excluded from the P1-M12 qualified profile. The managed `PreToolUse` hook on the reference installation prevented tool-enabled qualification. The tool-enabled launch settings, installed wire captures, individual and combined live proofs, and Bash cleanup checks were deferred under that plan. [Pre-dispatch investigation](evidence/claude-code.md#p1-m12-pre-dispatch-investigation) · [Archived tool plan](../archive/milestone-12-cli-tool-qualification-architecture.md).

## Completion checklist

- [x] Record the installed CLI version, managed-policy blocker, and disposition of all eight candidates. [Investigation and closure](evidence/claude-code.md#p1-m12-pre-dispatch-investigation).
- [x] Verify prompt-free readiness, the tools-off launch, and rejection of every candidate before prompt dispatch through the built-in connector. Keep scripted coverage for tool record correlation and redaction, denials, cancellation, and bounded violation handling. [Fixture inventory](evidence/offline-fixtures.md) · [Scripted tests](../../src/connector/claude/tests.rs).
- [x] Carry forward the P1-M5 live tools-off proof for Claude Code `2.1.333` with `claude-sonnet-5-5`. It covers readiness, one-shot text, streaming, cancellation, and tools-off side-effect checks. The `2.1.334` investigation supplied tools-off loopback evidence. [Live qualification](evidence/claude-code.md#p1-m5-public-connector-qualification).
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and record the results. [Validation record](evidence/claude-code.md#p1-m12-offline-validation).
- [x] Update the phase status, product scope, support matrix, and user guide. Carry forward the text-only profile and regression commands to P1-M13 and P1-M8. [Release handoff](#release-handoff).

## Release handoff

Run Claude’s offline regressions with `cargo test --lib connector::claude::tests` and the standard Cargo gate. P1-M8 reruns the [public Claude text suite](evidence/claude-code.md#p1-m5-public-connector-qualification) against its release candidate with the installed CLI, existing login, an empty `allowed_tools` set, and an approved live budget. Record the CLI version and effective model in the release evidence. [Release qualification](milestone-08-release-qualification-overview.md).
