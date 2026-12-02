# P1-M12 — Claude Code tool qualification

Status: Planned

Qualify allowlisted file reads, web access, edits, and commands on the registered Claude Code print-mode text route. The [architecture plan](milestone-12-cli-tool-qualification-architecture.md) defines admission, launch, and the evidence required to enable each tool.

## Prerequisites and scope

- Build on the [P1-M5 public connector qualification](evidence/claude-code.md#p1-m5-public-connector-qualification) and shared CLI supervision. Confirm readiness for the selected version, model, and login before authenticated tool tests.
- Qualify seven core tools (`Read`, `Grep`, `WebSearch`, `WebFetch`, `Edit`, `Write`, and `Bash`) and record a disposition for optional `Glob`. Use the [approved proof criteria](milestone-05-cli-connectors-architecture.md#proof-for-each-tool). A change to the core set requires the owner's approval.
- Scope qualification to one-shot and streaming text. [P1-M7](milestone-07-native-sessions-overview.md) covers tools used with optional modes. [P1-M11](milestone-11-qwen-acp-text-overview.md) covers stock Qwen ACP text.

## Completion checklist

- [ ] Record the effective launch controls and managed policy, along with sanitized Claude records for attempts, denials, and execution.
- [ ] Offline tests verify versioned admission, readiness without a prompt, exact launch settings, and rejection before dispatch. The established tools-off route passes its regression checks.
- [ ] Offline tests verify call correlation, data redaction, denial with continuation, and violation with bounded stop and reconciled outcome.
- [ ] Each core tool passes its individual and combined live proofs through the public connector, or has an explicit owner-approved disposition. Record the optional tool's result. Enable only tools with passing proofs and exact versioned entries.
- [ ] If `Bash` qualifies, independently verify refusal of background commands and cleanup of commands and helpers after cancellation, timeout, and CLI termination.
- [ ] Update the Claude evidence, support matrix, fixture inventory, user-facing docs, and phase status. Hand the qualified tool/version and profile evidence to P1-M7 and P1-M8.
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation).
