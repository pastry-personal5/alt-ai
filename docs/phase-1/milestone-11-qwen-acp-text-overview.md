# P1-M11 — Qwen ACP text qualification

Status: Done

Qualify stock Qwen Code ACP for one-shot text, streaming, cancellation, and readiness. Qwen Code applies its own built-in tool policy in default approval mode. The [user guide](../user-guide.md#security-warnings) describes the resulting execution and data-access boundary.

## Prerequisites and scope

- Reuse the [shared CLI supervision and pipe](milestone-05-cli-connectors-architecture.md#processes-and-io). Verify startup identity and mode under the [stock ACP launch policy](milestone-11-qwen-acp-text-architecture.md#launch-and-tool-policy).
- Require an empty Qwen profile allowlist and send no prompt during startup or readiness. Use stock CLI-managed tools and reject requests for client-side approvals. Optional capabilities remain subject to their own qualification.
- Use the earlier preflight and direct ACP results as evidence. Register the route after the scripted and live text checks pass.

## Completion checklist

- [x] Record the previous preflight result and its missing session tool inventory.
- [x] Reproduce the baseline launch and record candidate release and source findings. [Tooling gate review](evidence/qwen-code.md#p1-m11-tooling-gate-review).
- [x] Verify that Qwen profiles with any allowed tool fail validation before launch and remove the Qwen-only command permission option. [Offline fixtures](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange).
- [x] Record the stock ACP design decision and warn about CLI-managed tools in the user guide. [Phase changelog](changelog.md), [security warnings](../user-guide.md#security-warnings).
- [x] Record the stock launch, session identity, approval mode, model, and CLI version. Confirm zero inference before sending the prompt in a loopback probe and zero prompt bytes before the exchange is polled in a scripted check. [Stock ACP qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification) · [Offline fixtures](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange).
- [x] Pass scripted checks for fail-closed startup, ACP framing, first-poll dispatch, terminal correlation, cancellation, process cleanup, and initialization-only readiness. Verify client-side permission handling and rejection of leading slash commands, nonempty Qwen tool allowlists, and unqualified optional capabilities. [Offline fixtures](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange).
- [x] Pass live readiness, one-shot text, streaming, cancellation, and process cleanup through the public API with test-local registration. Confirm literal prompt text and the effective mode in controlled loopback probes. [Stock ACP qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification).
- [x] Register the qualified route in `Connector::new()` and repeat the live suite through the built-in connector. Update public availability, support evidence, and phase status. [Stock ACP qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification) · [Support matrix](evidence/README.md#built-in-connector-support).
- [x] Pass the standard Cargo gate for the stock ACP implementation. [Validation record](evidence/qwen-code.md#p1-m11-stock-acp-qualification).

## Review checklist

- [x] Verify that startup responses, turn output, and cancellation results are correlated with complete ACP writes, including when frames share a read buffer or span multiple reads. [Offline fixtures](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange).
- [x] Verify that malformed request IDs cannot turn peer requests into assistant text updates. [Offline fixtures](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange).
- [x] Pass the standard Cargo gate for the fixes and record the results. [Review validation](evidence/qwen-code.md#p1-m11-review-validation).

## Qwen Code 0.28.4 requalification

- [x] Confirm protocol, version, session identity, effective model, approval modes, zero inference before dispatch, and literal input on a disposable loopback endpoint. [Requalification evidence](evidence/qwen-code.md#qwen-code-0284-requalification).
- [x] Pass built-in readiness, one-shot text, streaming, cancellation, and process cleanup on the reference endpoint. [Requalification evidence](evidence/qwen-code.md#qwen-code-0284-requalification).
- [x] Verify that the live Qwen smoke checks nonempty assistant text and stream/final parity independently of model wording. [Live test helper](../../src/testing.rs).
- [x] Pass the standard Cargo gate.
