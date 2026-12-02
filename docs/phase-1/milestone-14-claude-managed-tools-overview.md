# P1-M14 — Opt-in Claude Code tools and hooks

Status: Planned

Add and qualify an explicit Claude Code profile opt-in for one-shot and streaming text with tools and hooks governed by Claude Code and its administrator. The qualified P1-M12 tools-off profile remains the default.

## Prerequisites and scope

- Start after the [P1-M13 refactor](milestone-13-refactoring-overview.md#completion-checklist) and hand qualified profiles to [P1-M8](milestone-08-release-qualification-overview.md).
- Use the installed Claude Code CLI, its existing login, and the active administrator policy. Record the effective configuration and obtain the approved live test budget before dispatching authenticated prompts.
- Keep the opt-in profile’s alt-ai `allowed_tools` empty. Claude Code owns tool selection, permission decisions, and hook execution. The [architecture plan](milestone-14-claude-managed-tools-architecture.md) defines the qualification boundary.
- Review the [user guide warnings](../user-guide.md#security-warnings) before enabling the opt-in profile.
- Scope this milestone to one-shot text, streaming, and cancellation. Native sessions, compaction, structured output, and image input retain their existing qualification requirements.

## Completion checklist

- [ ] Default and existing Claude profiles use the P1-M12 tools-off launch. Scripted tests verify explicit opt-in, rejection of conflicting tool settings before launch, and prompt-free readiness.
- [ ] Record the exact opt-in launch, installed CLI version, effective model, observed tool and hook behavior, and which configuration sources are active.
- [ ] Verify one-shot text, streaming, cancellation, and process cleanup through `Client::run` and its operation handle. Use a benign tool action and independently observe hook behavior under the installed policy.
- [ ] Verify bounded output handling, outcome reconciliation, and tool diagnostic redaction. Document which events and cleanup outcomes the connector can establish.
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation), update setup and security guidance, and hand verified profiles and regression commands to P1-M8.
