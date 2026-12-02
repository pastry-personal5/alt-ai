# P1-M11 — Qwen ACP text qualification

Status: Planned

Qualify Qwen Code ACP independently for one-shot text, streaming, cancellation, and readiness. The installed Qwen Code `0.26.4` preflight opens a session but cannot prove its complete tool inventory.

## Prerequisites and scope

- Reuse the [shared CLI supervision and pipe](milestone-05-cli-connectors-architecture.md#processes-and-io). Qwen qualification can proceed as soon as the [tooling gate](milestone-11-qwen-acp-text-architecture.md#tooling-gate) is met, independently of Claude.
- Verify a tool-free session and disabled MCP, then implement and qualify the text exchange. Tool-enabled requests are covered by [P1-M12](milestone-12-cli-tool-qualification-overview.md).
- Record the [existing preflight result](evidence/qwen-code.md#preflight-review) as the starting blocker. Qwen profiles continue to return `AdapterUnavailable` until qualification passes.

## Completion checklist

- [x] Record the installed CLI's missing session tool inventory and the pre-prompt rejection.
- [ ] Verify the effective tool-free session, MCP policy, approval mode, and model before writing any prompt. Record the CLI version and sanitized evidence.
- [ ] Verify ACP framing, prompt dispatch on first poll, terminal correlation, and cancellation in scripted tests. Verify readiness sends no inference and unproven tools are rejected.
- [ ] Pass live public-API readiness, one-shot, streaming, cancellation and process cleanup, literal input, and tools-off checks in disposable workspaces.
- [ ] Register the qualified Qwen route, update public availability and evidence, and pass the standard Cargo gate.
