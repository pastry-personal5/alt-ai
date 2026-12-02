# P1-M11 — Qwen ACP text qualification

Status: Planned

Qualify Qwen Code ACP independently for one-shot text, streaming, cancellation, and readiness. The recorded Qwen Code `0.26.4` preflight opens a session and rejects the operation before dispatch because complete session tool evidence is missing.

## Prerequisites and scope

- Reuse the [shared CLI supervision and pipe](milestone-05-cli-connectors-architecture.md#processes-and-io). Qwen qualification can proceed as soon as the [tooling gate](milestone-11-qwen-acp-text-architecture.md#tooling-gate) is met, independently of Claude.
- Verify a tool-free session, disabled MCP and hooks, and zero inference during startup before implementing the exchange. Text qualification uses an empty tool allowlist. [P1-M12](milestone-12-cli-tool-qualification-overview.md) owns tool activation, and [P1-M7](milestone-07-native-sessions-overview.md) owns optional capability qualification.
- Use the [existing preflight result](evidence/qwen-code.md#preflight-review) as the baseline. If no tested CLI passes the tooling gate, record the missing proof for the owner. Qwen remains unavailable through `Connector::new()` while the gate is open.

## Completion checklist

- [x] Record the installed CLI's missing session tool inventory and the pre-prompt rejection.
- [ ] Record sanitized candidate evidence proving the effective session tool inventory or enforced tool-free mode, MCP policy, disabled hooks, approval mode, model, and zero inference before the first poll. Include the CLI version and positive controls for the proof.
- [ ] Pass scripted checks for fail-closed startup, ACP framing, first-poll dispatch, terminal correlation, cancellation, process cleanup, and initialization-only readiness. Verify rejection of unproven tools and optional capabilities.
- [ ] Pass the live readiness, one-shot, streaming, cancellation, process cleanup, literal input, and tools-off checks through public request APIs with test-local registration.
- [ ] Register the qualified route in `Connector::new()` and repeat the live suite through the built-in connector. Update public availability, support evidence, and phase status when the [standard Cargo gate](../contribution-guide.md#required-validation) passes.
