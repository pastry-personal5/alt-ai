# P1-M5 — Shared CLI supervision and Claude Code text

Status: Done

Qualify Claude Code print mode for text-only use through the existing connector API and finish the shared CLI supervision work. Each route qualifies independently. Qwen ACP text and CLI tool qualification have separate [follow-up milestones](phase-1.md#milestones).

## Scope

- Claude Code one-shot text, streaming, cancellation, and readiness without inference.
- The CLI's own login and configuration. `alt-ai` passes no resolved secrets.
- A tools-off launch that refuses nonempty tool allowlists, uses no MCP servers, and suppresses hooks and other customizations.
- Shared process supervision, including [shutdown and helper cleanup](../archive/milestone-06-codex-app-server-design-notes.md#before-p1-m6), plus the CLI pipe and diagnostics already used by Codex.
- Offline tests with scripted CLIs and opt-in live Claude tests.

[Qwen ACP text](milestone-11-qwen-acp-text-overview.md), [Qwen and Claude tool qualification](milestone-12-cli-tool-qualification-overview.md), and [native sessions and optional capabilities](milestone-07-native-sessions-overview.md) have their own acceptance criteria.

## Sequence

1. Verify shared CLI supervision and the Claude startup and tools-off checks in the [architecture plan](milestone-05-cli-connectors-architecture.md#stage-1-checks).
2. Complete offline and live qualification of Claude text. Register the built-in route only after its own checks pass.
3. Record the version and evidence, update the user-facing docs, and run the standard Cargo gate.

## Implementation status

Claude Code is registered for tools-off text. Claude Code `2.1.333` with `claude-sonnet-5-5` passed readiness, one-shot text, streaming, cancellation, and the tools-off checks on the reference Mac. See the [live qualification record](evidence/claude-code.md#p1-m5-public-connector-qualification) and the [offline fixture inventory](evidence/offline-fixtures.md#p1-m5-cases).

[P1-M11](milestone-11-qwen-acp-text-overview.md) owns Qwen preflight follow-up.

## Completion checklist

Review and hardening

- [x] Claude distinguishes attempted, denied, and executed tools using correlated records. Tests cover concurrent attempts and ambiguous error results. [Wire evidence](evidence/claude-code.md#tool-denial-wire-check)
- [x] Claude validates terminal correlation through EOF and exit. Tests cover a stalled exit, late invalid records, a nonzero exit, and cancellation races through the public connector. [Offline fixture inventory](evidence/offline-fixtures.md#p1-m5-cases)
- [x] Readiness probes remain bounded and supervise their processes while reading output. Tests cover malformed and oversized responses and dropping a running check. [Offline fixture inventory](evidence/offline-fixtures.md#p1-m5-cases)
- [x] Authenticated text, streaming, cancellation, and tools-off checks pass on the qualified Claude version after the review. [Live review evidence](evidence/claude-code.md#tool-denial-wire-check)
- [x] The standard Cargo gate and affected documentation checks pass after the review fixes. All 145 offline tests passed with loopback available. The three guide examples compiled as a path-dependency consumer, and the local documentation link and index audit found no issues.

CLI checks

- [x] Each applicable [Claude text launch check](milestone-05-cli-connectors-architecture.md#stage-1-checks) has a recorded result with version, command, and sanitized output. Record failed or inconclusive checks in the evidence and keep the route unavailable until it qualifies.

Supervision (offline)

- [x] A test reproduces the `EPERM` shutdown problem with a child that has exited but hasn't been reaped. After the fix, shutdown reaps that child, still stops any remaining helpers, and still reports real permission errors.
- [x] Tests cover observed helpers after normal exit, crash, forced stop, and exchange drop. They include a helper in another process group that ignores stdin closure. The awaited cleanup path reports `CleanupFailed` if an owned process remains or its exit cannot be verified. See the [process rules](milestone-05-cli-connectors-architecture.md#processes-and-io).
- [x] Interrupting Claude targets the unreaped CLI leader. Cleanup skips stale descendant identities. Tests cover both cases.
- [x] A prompt larger than the pipe buffer can't deadlock with CLI output. Dropping `next()` during a partial write loses no data and never sends the prompt twice.
- [x] No prompt bytes are written before the first poll of `next()`. A stop before dispatch is `Cancelled`.
- [x] A failed Claude open is `Rejected`. An unconfirmed dispatch after the first poll follows the [finalization rules](milestone-05-cli-connectors-architecture.md#finalization).

Profiles and adapter (offline)

- [x] Claude profiles with a credential reference or [blocked variable](milestone-05-cli-connectors-architecture.md#profile-rules) fail before spawn or credential resolution.
- [x] Claude rejects system and assistant messages before admission.
- [x] An unproven Claude tool request returns `ToolUnavailable` before prompt dispatch.
- [x] Claude readiness sends no prompt and reports unknown optional capabilities. Requests requiring those capabilities fail before opening the adapter.
- [x] A scripted peer verifies the Claude arguments, workspace, and environment, and receives the prompt through stdin.
- [x] Claude covers the [outcome table](milestone-05-cli-connectors-architecture.md#claude-outcomes), including framing, correlation, additive events, and incomplete terminal evidence.
- [x] Claude completes only after a matching successful result and exit code `0`. An unexpected tool or MCP server in init triggers `ToolViolation`.
- [x] Cancellation covers provider-confirmed stop, completion winning the race, and unconfirmed stop.
- [x] Finalization tests cover `ToolViolation` with valid and invalid terminals and retain both tool and cleanup diagnostics when both occur.

Live Claude text

- [x] Record the installed Claude version and effective model for the resumed authenticated qualification run.
- [x] Readiness, one-shot, and streaming pass through the public API on the qualified version. Streaming delivers text before the final outcome.
- [x] Claude runs with the documented child environment, including any caller-supplied variables needed for login.
- [x] Cancelling an active response records provider confirmation or its absence. Independent process observations confirm cleanup.
- [x] With `allowed_tools` empty, file, web, edit, and command attempts have no effect. Configured MCP servers and hooks do not start.
- [x] Leading slash commands, `@path`, and `!{command}` reach the model literally or are rejected before dispatch.
- [x] Claude is registered in the built-in connector after the live and offline checks pass.

Documentation and gate

- [x] The user guide shows how to configure the built-in routes and run text requests, and explains current caveats and security boundaries.
- [x] The troubleshooting guide maps public readiness stages and outcomes to checks, and both guides are linked from the README and documentation index.
- [x] The user guide's three Rust examples compile in a separate Cargo project using alt-ai as a path dependency. Local links and anchors resolve in both guides and their updated entry points.
- [x] The repository documentation index covers every doc under `docs/`, and local links and anchors resolve.
- [x] README, architecture, and the evidence matrix agree with the built-in adapters, with earlier transport probes distinguished from public connector qualification.
- [x] The phase plan, milestone docs, and contributor guides link to the authoritative scope, decisions, and validation instructions.
- [x] Rustdoc covers the new public types, the opt-in's risk, what a tool event proves, and what `ToolDenied` and `ToolViolation` mean.
- [x] Record final Claude qualification and update the [support matrix](evidence/README.md), [fixture inventory](evidence/offline-fixtures.md), README, and phase status when the route is registered.
- [x] No dependencies were added, or the owner approved them and their licenses are recorded.
- [x] `cargo build` passes.
- [x] `cargo fmt --all -- --check` passes.
- [x] `cargo clippy --all-targets -- -D warnings` passes.
- [x] `cargo test` passes without provider access. Live tests run only when requested.
