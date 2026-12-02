# P1-M11 — Qwen ACP text architecture

Status: Active

Extend the existing Qwen ACP preflight into a text exchange with stock Qwen Code. Qwen Code owns permissions for its built-in tools. The [shared CLI architecture](milestone-05-cli-connectors-architecture.md) defines the API and process lifecycle.

Implementation steps record the source layout and API at the time of this milestone. For the current modules and public contract, see [Software architecture](../architecture.md). For renamed APIs and selector changes, see [P1-M13](milestone-13-refactoring-architecture.md).

## Launch and tool policy

Launch the installed Qwen Code with `--acp --safe-mode --approval-mode default --chat-recording=false --model=<model>`. Keep the existing cleared environment and configuration directory handling. Pass `mcpServers: []` and advertise neither filesystem nor terminal client capabilities. Use Qwen's normal built-in tools in this launch mode and remove the version-specific tool exclusions.

Validate the protocol version, CLI version, session ID, effective model, and `default` approval mode before sending the prompt. The stock CLI's tool policy is the trust boundary for calls it handles itself. Session tool inventories and an attested tool-free mode are no longer prerequisites. Keep the [earlier qualification findings](evidence/qwen-code.md#p1-m11-tooling-gate-review) as evidence of the limits of the stock CLI.

Reject nonempty Qwen profile allowlists during profile validation. The library supplies no client-side tools or approvals. For a correlated `session/request_permission`, choose an offered `reject_once` option or return the ACP cancellation outcome if none is offered. Stock Qwen tool updates can accompany the answer. Ordinary CLI-managed tool activity is not an alt-ai policy violation. A valid Qwen profile leaves the readiness tool stage `Unknown` because initialization does not establish the available tools or their permissions.

Document that Qwen may act without consulting alt-ai, including reading files outside the workspace and, where the CLI permits, writing files, running commands, or accessing the network. The workspace is the starting directory. Safe mode and an empty client MCP list suppress ambient customizations and client-supplied servers, respectively. They do not provide a tool-free or OS sandbox guarantee. See the [user guide warning](../user-guide.md#security-warnings).

## Dispatch verification

Record the launch, CLI version, protocol, session ID, mode, model, and sanitized observations in [Qwen evidence](evidence/qwen-code.md). Use a loopback fixture to verify zero inference calls through stock CLI startup and session creation. Use the scripted exchange to verify zero prompt bytes before its first poll. Compare whitespace and attachment-like or command-like text with the literal text received at the model endpoint. Verify leading slash rejection at the public API.

## Adapter implementation

See the [offline fixture inventory](evidence/offline-fixtures.md#p1-m11-qwen-profile-and-exchange) and [stock ACP qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification) for the completed checks.

**Files:**
- Extend `src/qwen.rs` and `src/qwen/tests.rs`. Store sanitized wire fixtures in `tests/fixtures/cli/qwen/` and reuse the test helpers in `src/cli.rs` and `Connector::test_adapter` for candidate qualification.
- Update Qwen profile validation in `src/profile.rs`.
- Update `src/runtime.rs` and affected runtime tests at registration. Update `README.md`, the user and troubleshooting guides, the [support matrix](evidence/README.md), the [offline fixture inventory](evidence/offline-fixtures.md), and the [Qwen evidence](evidence/qwen-code.md) with the qualified scope.

**Interfaces:** Uses `CliPipe`, `probe`, shared CLI records and the qualified ACP fields and fixtures. Produces:

```rust,ignore
pub(crate) struct Qwen; // implements Adapter
fn arguments(model: &str) -> Vec<OsString>;
fn environment(profile: &ResolvedProfile) -> Vec<(OsString, OsString)>;
```

Requests use numeric IDs starting with `1` for `initialize` and `2` for `session/new`. Use ID `3` for `session/prompt`. Store the session ID for update and cancellation correlation. Compare each frame's first read with the completed writes for the request or cancellation. Frames that share a read buffer or span multiple reads retain the checkpoint of their first byte. Shut down the child when startup validation fails.

- [x] **Step 1:** Verify the launch in the scripted readiness check. Assert the complete argument list and adapter variables from the qualified launch. Assert that the connector uses the stock launch and keeps prompt text on ACP stdin.
- [x] **Step 2:** Verify fail-closed startup with scripted peers. Cover errors, malformed data, wrong IDs, EOF, invalid approval mode or model, empty session ID, and a missing version with a failed fallback. Separately verify that a nonempty allowlist returns `InvalidProfile` before spawn. Assert the diagnostics in the spec, and that the peer never receives `session/prompt`.
- [x] **Step 3:** Verify exactly-once dispatch in the scripted exchange. Assert that the handshake advertises neither `fs` nor `terminal`, and that `session/prompt` isn't sent before the first poll. Drop the first poll after a partial write, then assert that the prompt is sent exactly once as one text block containing `"ab\n\ncd"`.
- [x] **Step 4:** Verify the terminal mappings using [Qwen outcomes](milestone-05-cli-connectors-architecture.md#qwen-outcomes). Use specific authentication or rate-limit mappings when a candidate probe confirms the structured fields. Assert the status, `provider_status`, and diagnostics. Include updates for another session, unrelated response IDs, buffered duplicate responses and ordinary tool records, split UTF-8, thinking, and unknown updates. Assert that only answer text from this session after the prompt is kept. Reject unknown peer requests with JSON-RPC method not found. Verify rejection of client-side permission requests and that ordinary stock tool records neither contaminate answer text nor abort the exchange.
- [x] **Step 5:** For text-only cancellation test the correlated cancellation result, a completion that wins, no response, and cleanup.
- [x] **Step 6:** Verify initialization-only [transport, authentication, model, and inference readiness](milestone-05-cli-connectors-architecture.md#readiness). Report tools as `Unknown` for valid Qwen profiles. Include timeouts, malformed data, a dropped check, and cleanup. Assert that the peer gets only `initialize`, and that the version probe runs only if needed. Assert that requests requiring image input, structured output, or a nonpersistent native session fail with `CapabilityUnavailable` before the exchange or adapter session starts. Verify that `check()` reports every optional capability as `Unknown`.
- [x] **Step 7:** Extend the preflight into the stock ACP exchange. Reuse the resolved profile workspace and the shared pipe's dispatch, frame limits, cancellation queue, and process cleanup. Use three quarters of the cleanup budget for the adapter.
- [x] **Step 8:** Run `cargo test --lib qwen::tests` with test-local registration.
- [x] **Step 9:** Extend the ignored `qwen_text_*` tests in `src/qwen/tests.rs` with the candidate route. Reuse the shared live profile and text helpers for readiness, one-shot, streaming, and correlated cancellation after a text chunk. Verify the process group is gone after readiness, normal completion, and cancellation. Require `ALT_AI_LIVE_QWEN` and `ALT_AI_LIVE_QWEN_MODEL`. Use controlled ACP loopback probes for literal input and the zero-inference approval-mode mismatch.
- [x] **Step 10:** With the owner's approval for live inference, run `cargo test --lib qwen_text_ -- --ignored --test-threads=1` on the candidate and record the results. Register Qwen in `Connector::new()` after its offline and live text checks pass. Switch the live tests to the built-in connector and rerun them.
- [x] **Step 11:** Update the availability and evidence docs, run the [standard Cargo gate](../contribution-guide.md#required-validation), and complete the [milestone checklist](milestone-11-qwen-acp-text-overview.md#completion-checklist) with links to the evidence. Update the [phase plan](phase-1.md) when the milestone is done.
