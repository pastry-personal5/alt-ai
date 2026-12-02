# P1-M12 — Claude and Qwen tool qualification

Status: Planned

Qualify allowlisted file reads, web access, edits, and commands for Claude Code and Qwen Code. A CLI can begin tool qualification once its own text-only route qualifies.

## Prerequisites and scope

- Use the independently qualified [Claude text route](milestone-05-cli-connectors-overview.md) or [Qwen ACP text route](milestone-11-qwen-acp-text-overview.md) for its own tool work.
- Use the approved [candidate tools and per-tool proof criteria](milestone-05-cli-connectors-architecture.md#candidate-tools), including the Qwen command opt-in.
- Keep unproven tools disabled. Any unqualified core tool requires an owner decision before this milestone closes.

## Completion checklist

- [ ] Offline tests cover tool version admission, readiness, approval validation and cancellation, denial and violation outcomes, and redaction of private tool data.
- [ ] Each core tool passes its individual and combined live proofs. Optional tools have recorded results. Only qualified tools have versioned entries in the adapter tables.
- [ ] On each CLI, verify denial without execution and continuation with `ToolDenied`. Independently verify command and helper cleanup after cancellation, timeout, and CLI termination, and verify background commands are refused.
- [ ] Qwen commands require the opt-in. Record the network and login exceptions in the evidence and rustdoc.
- [ ] Update the release matrix, public documentation, and evidence and pass the standard Cargo gate.
