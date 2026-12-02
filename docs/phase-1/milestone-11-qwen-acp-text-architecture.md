# P1-M11 — Qwen ACP text architecture

Status: Draft

Extend the existing Qwen ACP preflight into a text-only exchange once the installed CLI can prove that the session has no tools or MCP servers. The [shared CLI architecture](milestone-05-cli-connectors-architecture.md) defines the API and process lifecycle.

## Tooling gate

Start with the [Qwen probe record](evidence/qwen-code.md#preflight-review) and the [Qwen launch and handshake](milestone-05-cli-connectors-architecture.md#qwen-launch). On a candidate release, reproduce the blocked case and verify a complete session inventory, including deferred and hidden tools, or an independently verifiable provider-enforced tool-free mode. Verify MCP separately. Use synthetic workspaces and a loopback fixture to confirm that startup sends zero prompts and that user or workspace settings cannot activate tools, MCP servers, or hooks. Ask the owner before adopting a different transport or changing the approved tool-policy contract.

Keep the existing pre-prompt rejection until this gate passes. Use an empty tool table throughout text qualification. Tool-enabled approval handling and activation belong to [P1-M12](milestone-12-cli-tool-qualification-architecture.md).

## Adapter implementation

**Files:**
- Modify: `src/qwen.rs`, `src/qwen/tests.rs`, `src/lib.rs`, `src/runtime.rs`, `src/runtime/tests.rs`, `tests/cli_live.rs`, and `docs/phase-1/evidence/qwen-code.md`

**Interfaces:** Uses `CliPipe`, `probe`, `check_tools`, `tool_stage`, shared CLI records and the recorded ACP fields and fixtures. Produces:

```rust,ignore
pub(crate) struct Qwen; // implements Adapter
const PROVEN_TOOLS: &ProvenTools = &[];
const KNOWN_TOOLS: &[&str];      // every tool name recorded at the tooling gate
const TOOL_EXCEPTIONS: &[&str];  // only names proven safe at the tooling gate
fn launch(profile: &ResolvedProfile, model: &str)
    -> (Vec<OsString>, Vec<(OsString, OsString)>);
async fn open_with(pipe: CliPipe, work: Work, proven: &ProvenTools)
    -> Result<QwenExchange, Diagnostic>;
```

Requests use numeric IDs: `1` for `initialize`, `2` for `session/new`, and `3` for the tool list. Each additional preflight check uses the next ID. `session/prompt` uses the ID after the last check.

- [ ] **Step 1:** Add `qwen_launch_is_exact`. Assert the complete argument list and adapter variables from [Qwen launch](milestone-05-cli-connectors-architecture.md#qwen-launch). The excluded names must be exactly `KNOWN_TOOLS - allowed_tools`, in order. Assert that the arguments don't include `--allowed-tools`, and that the prompt isn't in the arguments or environment.
- [ ] **Step 2:** Add `qwen_handshake_fails_closed` with a scripted peer. Start from the recorded valid handshake, and change or remove each required field. Cover errors, malformed data, wrong IDs, EOF, the approval mode, the model, MCP, and a missing version with a failed fallback. Cover an unexpected enabled tool, missing session tool evidence, and a nonempty allowlist. Assert the diagnostics in the spec, and that the peer never receives `session/prompt`.
- [ ] **Step 3:** Add `qwen_sends_once_after_first_poll`. Assert that the handshake advertises neither `fs` nor `terminal`, and that `session/prompt` isn't sent before the first poll. Drop the first poll after a partial write, then assert that the prompt is sent exactly once as one text block containing `"ab\n\ncd"`.
- [ ] **Step 4:** Add `qwen_outcomes`, with one case for each kept row in [Qwen outcomes](milestone-05-cli-connectors-architecture.md#qwen-outcomes). Assert the status, `provider_status`, and diagnostics. Include updates for another session, unrelated response IDs, buffered duplicate responses and late tool records, split UTF-8, thinking, and unknown updates. Assert that only answer text from this session after the prompt is kept. Reject unknown peer requests with JSON-RPC method not found.
- [ ] **Step 5:** For text-only cancellation test the correlated cancellation result, a completion that wins, no response, and cleanup.
- [ ] **Step 6:** Add `qwen_check_runs_no_prompt` for every row in [Readiness](milestone-05-cli-connectors-architecture.md#readiness). Include timeouts, malformed data, a dropped check, and cleanup. Assert that the peer gets only `initialize`, and that the version probe runs only if needed. For image, schema, and non-persistent session requests, assert `CapabilityUnavailable` without calling `open`. Assert that `check()` reports every capability as `Unknown`.
- [ ] **Step 7:** Extend the preflight candidate after the tooling gate passes. Compare canonical paths by component and use three quarters of the cleanup budget for the adapter.
- [ ] **Step 8:** Run `cargo test --lib qwen::tests` with test-local registration.
- [ ] **Step 9:** Add ignored live tests named `qwen_text_*` for the same cases as `claude_text_*`, plus a deliberate session policy mismatch. Check independently that tools have no side effects, and use the verified session policy as proof that they were off. Read `ALT_AI_LIVE_QWEN` and `ALT_AI_LIVE_QWEN_MODEL`, and fail if either is missing.
- [ ] **Step 10:** With the owner's approval, run `cargo test --test cli_live qwen_text_ -- --ignored --test-threads=1`. Expect every test to pass. Record the results. Register Qwen in the built-in connector only after its offline and live text checks pass.
- [ ] **Step 11:** Suggested commit: `feat(qwen): add text requests`.
