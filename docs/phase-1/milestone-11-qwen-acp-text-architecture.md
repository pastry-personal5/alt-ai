# P1-M11 — Qwen ACP text architecture

Status: Draft

Extend the existing Qwen ACP preflight into a text-only exchange after a CLI candidate passes the tooling gate. The [shared CLI architecture](milestone-05-cli-connectors-architecture.md) defines the API and process lifecycle.

## Tooling gate

Start with the [Qwen probe record](evidence/qwen-code.md#preflight-review) and the [Qwen launch and handshake](milestone-05-cli-connectors-architecture.md#qwen-launch). Reproduce the baseline with the recorded launch. Check candidate release documentation and source for the session registry and any tool-free mode, then probe viable candidates in disposable environments. Keep the reference installation in place during candidate evaluation.

| Check | Required evidence |
|---|---|
| Session identity and policy | Record the exact launch, protocol and CLI version, returned session ID, `default` approval mode, and effective requested model. Correlate each policy response with the session that would receive the prompt. Verify that the startup checks fit the shared deadline. |
| Built-in tools | Verify either a complete inventory from the effective session registry, including hidden and deferred tools, or a provider-enforced tool-free mode whose active state can be checked before dispatch. Use a positive control with an inert tool enabled to verify that the inventory detects it, or confirm that the mode blocks its registration and invocation in a synthetic fixture. Workspace tool status and filtered context usage leave this check open. |
| MCP and hooks | Check MCP separately for the same session, including discovery state. Place harmless MCP and hook sentinels in synthetic user and workspace settings. Verify that they stay inactive during startup and a controlled turn, and use a positive control to verify the sentinels can detect activation. |
| Dispatch and literal input | Count inference calls at a loopback fixture through startup and while the stream is unpolled. Require zero. After the gate is verified, capture the first dispatched prompt and compare whitespace and attachment- or command-like text with the expected literal text. Verify leading slash rejection at the public API and record any additional form that needs rejection under the shared request rules. |

Record the CLI version, model, launch, sanitised frames, observations, and result for each candidate in [Qwen evidence](evidence/qwen-code.md). If a check remains inconclusive, retain the pre-prompt rejection and give the owner the missing evidence and candidate results. Ask the owner before adopting a different transport or changing the approved tool-policy contract.

Use an empty proven-tools table throughout text qualification. Keep tool-enabled approval handling and activation in [P1-M12](milestone-12-cli-tool-qualification-architecture.md).

## Adapter implementation

**Files:**
- Extend `src/qwen.rs` and `src/qwen/tests.rs`. Store sanitized wire fixtures in `tests/fixtures/cli/qwen/` and reuse `src/cli/tests.rs` and `Connector::test_adapter` for candidate qualification.
- Update `src/runtime.rs` and affected runtime tests at registration. Update `README.md`, the user and troubleshooting guides, the [support matrix](evidence/README.md), the [offline fixture inventory](evidence/offline-fixtures.md), and the [Qwen evidence](evidence/qwen-code.md) with the qualified scope.

**Interfaces:** Uses `CliPipe`, `probe`, `check_tools`, `tool_stage`, shared CLI records and the recorded ACP fields and fixtures. Produces:

```rust,ignore
pub(crate) struct Qwen; // implements Adapter
const PROVEN_TOOLS: &ProvenTools = &[];
const KNOWN_TOOLS: &[&str];      // every tool name recorded at the tooling gate
fn arguments(profile: &ResolvedProfile, model: &str) -> Vec<OsString>;
fn environment(profile: &ResolvedProfile) -> Vec<(OsString, OsString)>;
async fn open_with(pipe: CliPipe, work: Work, proven: &ProvenTools)
    -> Result<QwenExchange, Diagnostic>;
```

Requests use numeric IDs starting with `1` for `initialize` and `2` for `session/new`. Allocate the next ID for each policy request. Store the session ID and the next request ID in the exchange for prompt and terminal correlation. Treat a missing, mismatched, or unverifiable tool or MCP result as `ToolUnavailable` and shut down the child before returning.

- [ ] **Step 1:** Add `qwen_launch_is_exact`. Assert the complete argument list and adapter variables from [Qwen launch](milestone-05-cli-connectors-architecture.md#qwen-launch). The excluded names must be exactly `KNOWN_TOOLS - allowed_tools`, in order. Assert that the arguments don't include `--allowed-tools`, and that the prompt isn't in the arguments or environment.
- [ ] **Step 2:** Add `qwen_handshake_fails_closed` with a scripted peer. Start from the recorded valid handshake, and change or remove each required field. Cover errors, malformed data, wrong IDs, EOF, the approval mode, the model, MCP, and a missing version with a failed fallback. Cover an unexpected enabled tool, missing session tool evidence, and a nonempty allowlist. Assert the diagnostics in the spec, and that the peer never receives `session/prompt`.
- [ ] **Step 3:** Add `qwen_sends_once_after_first_poll`. Assert that the handshake advertises neither `fs` nor `terminal`, and that `session/prompt` isn't sent before the first poll. Drop the first poll after a partial write, then assert that the prompt is sent exactly once as one text block containing `"ab\n\ncd"`.
- [ ] **Step 4:** Add `qwen_outcomes` using [Qwen outcomes](milestone-05-cli-connectors-architecture.md#qwen-outcomes). Use specific authentication or rate-limit mappings when a candidate probe confirms the structured fields. Assert the status, `provider_status`, and diagnostics. Include updates for another session, unrelated response IDs, buffered duplicate responses and late tool records, split UTF-8, thinking, and unknown updates. Assert that only answer text from this session after the prompt is kept. Reject unknown peer requests with JSON-RPC method not found. Keep every text-only permission request ineligible and treat evidence of an executed tool as `ToolViolation`.
- [ ] **Step 5:** For text-only cancellation test the correlated cancellation result, a completion that wins, no response, and cleanup.
- [ ] **Step 6:** Add `qwen_check_runs_no_prompt` for every row in [Readiness](milestone-05-cli-connectors-architecture.md#readiness). Include timeouts, malformed data, a dropped check, and cleanup. Assert that the peer gets only `initialize`, and that the version probe runs only if needed. Assert that requests requiring image input or structured output fail with `CapabilityUnavailable` and native session operations return `SessionUnavailable`. Verify that `check()` reports every optional capability as `Unknown`.
- [ ] **Step 7:** Extend the preflight into the exchange after the tooling gate passes. Reuse the resolved profile workspace and the shared pipe's dispatch, frame limits, cancellation queue, and process cleanup. Use three quarters of the cleanup budget for the adapter.
- [ ] **Step 8:** Run `cargo test --lib qwen::tests` with test-local registration.
- [ ] **Step 9:** Extend the ignored `qwen_text_*` tests in `src/qwen/tests.rs` with the candidate route. Reuse the shared live profile and text helpers for readiness, one-shot, streaming, and correlated cancellation after a text chunk. Verify the process group is gone after normal completion and cancellation. Cover literal input, tools-off sentinels, and a controlled session policy mismatch that receives zero inference calls. Require `ALT_AI_LIVE_QWEN` and `ALT_AI_LIVE_QWEN_MODEL`.
- [ ] **Step 10:** With the owner's approval for live inference, run `cargo test --lib qwen_text_ -- --ignored --test-threads=1` on the candidate and record the results. Register Qwen in `Connector::new()` after its offline and live text checks pass. Switch the live tests to the built-in connector and rerun them.
- [ ] **Step 11:** Update the availability and evidence docs, run the [standard Cargo gate](../contribution-guide.md#required-validation), and complete the [milestone checklist](milestone-11-qwen-acp-text-overview.md#completion-checklist) with links to the evidence. Update the [phase plan](phase-1.md) when the milestone is done.
