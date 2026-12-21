# Qwen Code verification

Status: Active

Initial direct ACP probes used Qwen Code `0.26.4`. The [0.28.4 requalification](#qwen-code-0284-requalification) records the current tested version. Earlier probes retain their original launch context.

- Profile `qwen-acp-r1`: configured loopback inference at port `8186`, reported model `qwen3.6:35b-a3b(openai-responses)`.
- Command shape: `qwen --safe-mode --acp`; newline-delimited JSON-RPC over stdio. Default session mode, with no MCP servers supplied by the client.
- Workspace: reference Mac, disposable working directory, synthetic prompts with no requested tool work.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | `initialize` and `session/new` succeeded. A matching `session/prompt` result returned `stopReason: end_turn`. | Verified |
| Streaming | The session emitted 31 ordered text chunks in `session/update` before the matching prompt result. The reconstructed text contained the synthetic marker. | Verified |
| Cancellation | The first `agent_message_chunk` triggered the `session/cancel` notification. After two scoped updates, the response matching the original `session/prompt` request returned `stopReason: cancelled`. | Provider-confirmed |
| Native resume | After the first process exited, a new ACP process loaded the same session with `session/load` in the disposable workspace. The follow-up recovered the synthetic marker and reached `end_turn`. | Verified |
| Compaction | On the loaded session, `/compress` emitted `update._meta.contextCompression` with phases `progress` and `done`, then the matching prompt returned `end_turn`. The marker carried an original and estimated new token count. | Verified |
| Structured output | The installed CLI exposes `--json-schema` for headless mode. No ACP structured output probe qualified. | Unknown, disabled |
| Image input | No qualifying ACP image result. | Unknown, disabled |

## Headless diagnostics

Qwen headless `stream-json` passed text and streaming on the same installed version and model. `SIGINT` ended the local invocation with exit `130` and no terminal result. Earlier headless probes exercised structured output, explicit resume, and a compaction completion marker. These are separate transport observations.

## P1-M5 preflight

On 2026-12-02, Qwen Code `0.26.4` started with `--acp --safe-mode --approval-mode default --chat-recording=false --model qwen3.6:35b-a3b`, an empty disposable workspace, and a cleared child environment containing `PATH`, `HOME`, `QWEN_HOME`, and `QWEN_TELEMETRY_ENABLED=0`. `initialize` with empty client capabilities returned protocol version `1` and `agentInfo.version: 0.26.4`. `session/new` with `mcpServers: []` returned `-32000` with an `authMethods` field in about half a second. The local inference server's version endpoint was reachable outside the restricted shell. The same session authentication failure occurred with a disposable Qwen config using a synthetic loopback credential and with the candidate's public-API smoke test. The tests sent no model prompt.

The CLI accepted `qwen/status/workspace/tools` and `qwen/status/workspace/mcp`. Both reported workspace state with no session ID. The tool response listed 34 tool names before exclusions. Passing all 34 names to `--exclude-tools` left zero enabled workspace tools. The installed ACP handler calls the workspace tool registry for that method. `qwen/status/session/tools` returned `-32601`. No verified per-session tool or MCP inventory was found. The candidate preflight rejects before prompt dispatch because a workspace inventory cannot establish the actual session policy.

The installed `0.26.4` source builds `session/new` results with `sessionId`, `modes.currentModeId`, and `models.currentModelId`. The live probe did not reach that response shape. The earlier model ID with an authentication suffix comes from a different launch. Model-suffix normalization, literal input, actual session policy, and tool qualification remain open.

A requested rerun on 2026-12-02 passed ACP readiness and again rejected the operation before dispatch with `TransportFailed`. A direct probe reproduced the `session/new` authentication error and the missing session tool status method.

### Configuration directory correction

On 2026-12-02, a controlled comparison on Qwen Code `0.26.4` reproduced `session/new` error `-32000` only when `QWEN_HOME` pointed at the login home. Leaving it unset or setting it to `login_home/.qwen` opened a session with the same cleared environment, model, and launch flags. Qwen interprets `QWEN_HOME` as the configuration directory itself. The connector now defaults to `login_home/.qwen` and still uses an explicit resolved override when supplied. [Qwen configuration documentation](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/settings/#environment-variables-table).

With the corrected path and all 34 tool exclusions, `session/new` returned a session ID, `modes.currentModeId: default`, and `models.currentModelId: qwen3.6:35b-a3b(openai-responses)`. The connector's model check now accepts this observed suffix when the bare ID matches the requested model. Fake peers cover the default and override paths, exact and decorated IDs, and rejection of different models or unknown suffixes.

The public-API live smoke test progressed through session creation and model validation, then returned `Rejected` with `ToolUnavailable` before dispatch. Both `qwen/status/session/tools` and `qwen/status/session/mcp` returned `-32601`. The available workspace methods showed zero enabled tools and zero MCP servers. The session-scoped context response contained model and approval state but no tool or MCP inventory. Prompt dispatch remains blocked by the session inventory requirement.

A requested rerun of `qwen_text_live` on 2026-12-02 again reached the session inventory gate and returned `Rejected` with `ToolUnavailable`. The connector sent no inference prompt.

The P1-M6 prerequisite check reproduced the same rejection with `cargo test --lib qwen_text_live -- --ignored`. The installed ACP status handler builds `qwen/status/workspace/tools` from the workspace configuration's registry.

### Session-scoped resources and usage

A direct stdio check on Qwen Code `0.26.4` used the launch above and repeated it with all 34 known tools excluded, then with only `read_file`, `skill`, or `tool_search` left out of the exclusions. In each disposable workspace, the client sent `initialize`, `session/new` with `mcpServers: []`, and status requests. The matching `qwen/status/session/stats` response recorded zero prompts on all four launches.

- `qwen/status/session/resources` returned the requested session ID and an initialized MCP section with zero configured servers and discovery state `not_started`. The installed handler builds this section from the session's configuration.
- `qwen/status/session/context_usage` with `detail: true` returned `read_file` and `tool_search` in their respective single-tool runs. It returned an empty built-in tool list both with all exclusions and with `skill` enabled in workspace status. The installed collector omits the skill tool, tools marked deferred and hidden, and tools hidden by its media policy. The handler also substitutes empty lists when collection fails. This response cannot establish the complete session tool inventory.

The connector still rejects before dispatch under the approved inventory requirement.

For a positive control, the same launch with all known tools excluded added a synthetic MCP entry to the `session/new` request. Its command only created a marker inside the disposable workspace. Within the pre-prompt check, the marker existed and session resources listed the synthetic server, with discovery `completed` and the server `disconnected`. When only the disposable workspace's `.qwen/settings.json` configured the same server and the request passed `mcpServers: []`, resources reported no server, discovery remained `not_started`, and no marker appeared. Both sessions recorded zero prompts. User configuration, hooks, and later discovery remain outside these controls.

### Preflight review

On 2026-12-02, a direct ACP probe on installed Qwen Code `0.26.4` used the corrected configuration path and `--model=qwen3.6:35b-a3b` with the connector's exact exclusions. `initialize` returned protocol version 1, and `session/new` returned the expected model and `default` mode. `qwen/status/session/tools` returned `-32601`. Workspace status reported zero enabled tools. Session resources matched the session ID and reported zero configured MCP servers and clients, with discovery `not_started`. Session stats reported `promptCount: 0`.

The candidate live smoke test passed readiness and then returned `Rejected` with `ToolUnavailable` before dispatch. The model option now binds its value in one argument. Scripted peers verify that the adapter rejects unproven tool names before spawning Qwen and refuses malformed handshake frames before session creation. At the time, P1-M11 required an independently verifiable CLI-enforced tool-free mode.

## P1-M11 tooling gate review

This section records the earlier tool-free design. The owner subsequently selected the [stock ACP launch policy](../milestone-11-qwen-acp-text-architecture.md#launch-and-tool-policy).

On 2026-12-02, the installed `0.26.4` reproduced the baseline using a disposable home and workspace, a synthetic OpenAI Responses configuration, and a loopback HTTP fixture. The launch was `qwen --acp --safe-mode --approval-mode default --chat-recording=false --model=qwen3.6:35b-a3b --exclude-tools` followed by these 34 excluded names.

```text
agent, ask_user_question, autofix_pr, cron_create, cron_delete, cron_list, edit, enter_plan_mode,
enter_worktree, exit_plan_mode, exit_worktree, get_goal, glob, grep_search, list_agents,
loop_wakeup, manage_memory, monitor, notebook_edit, read_file, read_mcp_resource, record_artifact,
report_findings, run_shell_command, search_memory, send_message, skill, task_stop, tool_call,
tool_search, update_goal, web_fetch, write_file, zoom_image
```

 The cleared child environment contained only `PATH`, the disposable `HOME`, `QWEN_HOME=$HOME/.qwen`, and `QWEN_TELEMETRY_ENABLED=0`. The client sent `initialize` with empty capabilities and `session/new` with an empty MCP server list.

The matching replies contained these fields after sanitization. The loopback fixture counted zero POSTs from launch through child exit. The client sent only startup and status frames.

| ID | Method | Relevant response fields |
|---|---|---|
| 1 | `initialize` | `{"protocolVersion":1,"agentInfo":{"version":"0.26.4"}}` |
| 2 | `session/new` | `{"sessionId":"<session>","modes":{"currentModeId":"default"},"models":{"currentModelId":"qwen3.6:35b-a3b(openai-responses)"}}` |
| 3 | `qwen/status/session/tools` | `error.code: -32601` |
| 4 | `qwen/status/session/resources` | `{"sessionId":"<session>","mcp":{"initialized":true,"discoveryState":"not_started","servers":[],"clientCount":0}}`. The same response listed bundled skills marked `modelInvocable: true`. |
| 5 | `qwen/status/session/stats` | `{"sessionId":"<session>","promptCount":0}` |
| 6 | `qwen/status/workspace/tools` | `{"initialized":true,"acpChannelLive":true,"tools":[]}`. The reply carried no session ID. |

The latest tagged release reviewed was `v0.29.2` (`223802c`). Its source was inspected in a temporary directory. The installed CLI was retained. These options were ruled out at source review, so there was no qualifying launch or wire capture for this release.

| Candidate control | Source finding |
|---|---|
| `--safe-mode`, `--bare`, and `--core-tools` | Safe and bare modes drop the configured core allowlist. Bare mode preserves a minimal toolset. Even outside those modes, the core allowlist only restricts core tools and an empty list disables nothing. [CLI config](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/cli/src/config/config.ts), [bare-mode tests](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/cli/src/config/config.test.ts), [permission manager](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/core/src/permissions/permission-manager.ts). |
| Named exclusions, `tools.disabled`, and `tools.eager` | CLI exclusions become named deny rules. The registry's disable set checks tool names and aliases. Eager selection can defer tools that remain callable. These controls provide no session-wide registration block for current and newly registered tools. [CLI config](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/cli/src/config/config.ts), [tool registry](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/core/src/tools/tool-registry.ts), [permission manager](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/core/src/permissions/permission-manager.ts). |
| Managed execution and external Tool Guard | The managed registry refuses host tools because managed sessions run tools in the runtime worker. The external guard mediates execution for managed prompts. Neither provides a tool-free stdio ACP session mode. [ACP session configuration](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/cli/src/acp-integration/acpAgent.ts), [tool registry](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/core/src/tools/tool-registry.ts), [external Tool Guard](https://github.com/QwenLM/qwen-code/blob/v0.29.2/docs/users/qwen-serve.md#required-external-tool-guard). |
| Request-scoped generation | The dedicated generation handler supplies an empty tool array to its inference call. It uses separate generation RPCs and bypasses the normal `session/prompt` path. Adopting it would require an owner decision on the exchange and tool-policy contract. [Generation handler](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/cli/src/acp-integration/generation.ts), [ACP method identifiers](https://github.com/QwenLM/qwen-code/blob/v0.29.2/packages/acp-bridge/src/status.ts). |

The earlier gate remained open. Under that design, a qualifying candidate needed a session-correlated mode that blocks tool registration and execution, with inert registration and invocation controls. User and workspace MCP and hook sentinels still need startup and controlled-turn verification, including positive controls. The zero-inference measurement covers the direct baseline preflight. The earlier preflight rejected text requests before dispatch.


## P1-M11 stock ACP qualification

On 2026-12-02, installed Qwen Code `0.26.4` ran with `qwen --acp --safe-mode --approval-mode default --chat-recording=false --model=qwen3.6:35b-a3b`. ACP initialization returned protocol `1` and agent version `0.26.4`. The fresh session returned a matching session ID, approval mode `default`, and effective model `qwen3.6:35b-a3b(openai-responses)`.

- **Public connector.** The owner-approved `cargo test --lib qwen_text_ -- --ignored --test-threads=1` passed both with test-local registration and through the built-in connector. The two tests cover initialization-only readiness, one-shot text, streamed text matching the final outcome, and cancellation after the first text chunk. Cancellation was confirmed by the original prompt response. All observed process groups exited after readiness, normal completion, and cancellation.
- **Loopback inference.** A disposable Responses fixture observed zero POSTs through initialization, session creation, and a 100 ms idle interval. The sole POST after prompt dispatch carried the exact synthetic text, including leading and trailing spaces, a blank line, `@missing-fixture.txt`, and `/literal`. The fixture returned a synthetic HTTP 400 and Qwen returned a correlated RPC error. This confirmed the general failure path without establishing a structured rate-limit or authentication mapping.
- **Mode mismatch and client permissions.** A separate stock launch with `--approval-mode plan` returned mode `plan` and the loopback fixture received zero POSTs. The scripted public API tests reject that mode and model mismatches before dispatch. Scripted tests also verify rejection of client-side permission and host filesystem requests while normal CLI tool updates can accompany streamed text.
- **Completion checks.** Both stock loopback probes reproduced those observations. `cargo test --lib qwen::tests` passed 15 tests with two live tests ignored. The [standard Cargo gate](../../contribution-guide.md#required-validation) passed with 172 tests passed and 12 ignored. The live results above come from the recorded qualification runs.

This qualification covers ACP text on the tested CLI and model. Qwen owns its tool policy. See the [user guide warning](../../user-guide.md#security-warnings).

### P1-M11 review validation

The exchange now tracks completed ACP writes and when each response or update was first read. Scripted peers verify that early startup responses are rejected, early turn records are ignored, and a cancellation response read before the complete cancel write cannot confirm cancellation. The built-in connector checks also verify that an update with an invalid request ID contributes no assistant text.

The standard Cargo gate passed with 175 tests passed and 12 ignored. The focused Qwen suite passed 18 tests with two ignored, and all 24 transport tests passed. Stock Qwen Code 0.26.4 reported ACP protocol 1 and agent version 0.26.4 in an initialization smoke check with empty disposable configuration. The review used no live inference.

### Qwen Code 0.28.4 requalification

On 2026-12-02, stock Qwen Code `0.28.4` started with the qualified launch flags and a disposable Responses endpoint. ACP initialization reported protocol `1` and agent version `0.28.4`. The fresh session supplied a session ID and reported `default` and `qwen3.6:35b-a3b(openai-responses)` as the effective mode and model.

- **Loopback inference.** The fixture counted zero POSTs through initialization, session creation, and a 100 ms idle interval. The sole POST after dispatch contained the exact text in one block, including whitespace, `@missing-fixture.txt`, and `/literal`. Qwen prepended three context blocks describing bundled skills, the workspace, and available tools. The synthetic HTTP 400 produced an RPC error matching the prompt ID. The CLI exited with status 0 after stdin closed.
- **Mode mismatch.** A separate launch reported `plan` mode with the same effective model and made zero POSTs through process exit. That CLI exited with status 1 on stdin close. Scripted tests continue to verify that the connector rejects a non-default mode before dispatch.
- **Public connector.** Both ignored `qwen_text_` tests passed against the existing reference endpoint at `127.0.0.1:8186` with `qwen3.6:35b-a3b`. They verified readiness, a nonempty one-shot result, exact parity between streamed and final text, cancellation confirmed by the original prompt response, and process-group cleanup. Earlier runs completed but the output sometimes omitted the requested marker. The Qwen smoke now checks for visible assistant text, and the loopback probe verifies exact input delivery.
- **Offline validation.** Formatting, Clippy, and the full Cargo suite passed with 175 tests passed and 12 ignored. The focused Qwen suite passed 18 tests with two ignored. All 24 transport tests passed.

The completion commands above record the P1-M11 run. In the current layout, use `cargo test --lib connector::qwen::tests` for the same offline suite. The ignored live selector `qwen_text_` still matches the built-in Qwen text and cancellation tests.

## P1-M9 GU parity probes

The installed Qwen Code `0.28.4` initialized ACP protocol 1 and opened a default-mode session both with and without `--max-tool-calls 0`. The disposable home and workspace used a synthetic OpenAI configuration. Neither startup case dispatched a model request.

- **D1, schema.** Adding `--json-schema '{"type":"object"}'` to the ACP launch exited with status 1. CLI help identifies that option as headless-only. Installed stock ACP session configuration exposes model, mode and related controls without a JSON Schema option. The GU headless schema route therefore has no qualified equivalent in stock ACP.
- **D3, tool cap.** Flag acceptance at startup shows that Qwen parsed the argument. The installed CLI's headless budget reads `getMaxToolCalls()`, while the ACP session tool loop reads the separate `getMaxToolCallsPerTurn()` setting backed by `model.maxToolCallsPerTurn`. That getter treats values at or below zero as unbounded. The argument therefore supplies no zero-tool guarantee for ACP. The runtime probe established startup behavior only. A follow-up route needs an offline tool-execution test before cutover.

### Headless fallback evaluation

After the owner asked to fix the blockers, a synthetic loopback endpoint exercised the installed 0.28.4 CLI with GU's headless flags. With the zero cap, the CLI advertised its ordinary tools and reported a proposed `read_file` call. It exited with status 55 before executing the call and made one provider request. The schema submission tool is exempt from the cap. The fixture's `structured_output` call produced a matching tool result, a terminal with `structured_result`, and exit 0. A delayed text run stopped on SIGINT with exit 130 and no provider terminal.

The remaining input gap is independent of the cap. The CLI expanded existing file references before inference and changed a synthetic email address. Both plain stdin and a typed SDK stream-JSON message reproduced the behavior. The draft headless profile withholds prompts containing `@` until the cutover can preserve them literally or has an accepted disposition. All probes used synthetic loopback traffic. The GU GPU exemption remains in effect.

An independent consumer drove the installed stock CLI through the initial `ConnectorConfig::QwenHeadless` implementation. The synthetic text turn streamed and completed. Both GU schemas completed with locally validated objects. The interrupted turn exited locally and returned `Uncertain` with no provider status. A mixed batch fixture observed no ordinary tool execution during schema submission. The captured launch path included `/usr/bin` and `/bin` for the executable's shell wrapper.

### Literal-input build

The [build script](../../../scripts/build-qwen-literal.py) copies the reference portable distribution and verifies the original headless bundle and launcher by SHA-256 before applying its changes. The build is `0.28.4-alt-ai-literal.1`. Its launcher checks the patched bundle digest before reporting the build or enabling literal mode. The connector sets `QWEN_ALT_AI_LITERAL_INPUT=1` and requires the build-specific version. The installed stock 0.28.4 distribution remains usable by ACP.

The independent consumer verified the patched text route through the public client. The loopback endpoint received the original leading and trailing whitespace, the synthetic email, and both existing-file reference forms. It received no fixture sentinel. The text turn completed successfully. Separate runs with GU's exact Generate candidate and Illustrated schemas each returned a provider-confirmed success and a locally validated structured object.

With the patched build, a proposed ordinary `read_file` call made one provider request, yielded no file contents or follow-up call, and ended with `ToolViolation` and `InvalidTerminal`. Cancellation of a delayed text request cleaned up the CLI and returned `Uncertain` with no provider status. The stock mixed-batch test and all patched tests used synthetic inputs and a loopback endpoint under the GU GPU exemption.

The candidate metadata is in `target/qwen-literal-candidate/alt-ai-build.json`. The patched headless bundle SHA-256 is `c6b0be6599eba9d4dd6839b6948ff70f1ed4835cde7c842ea4550df85072a911`. An independent rebuild produced identical metadata. Modifying the rebuilt bundle caused both the version probe and the literal launch to exit before dispatch. The stock launcher still reported 0.28.4.

## P5-M7 requalification

On 2026-12-17, stock Qwen Code `0.30.3` passed `qwen_retained_live` with `qwen3.6:35b-a3b` on the reference Ollama `0.40.3` endpoint. The run covered fresh-process recall, isolation, clear, cancellation, and stale-recording rejection. Native resume now applies from `0.29.4` through later `0.x` versions. The patched headless build stays pinned to `0.28.4-alt-ai-literal.1`. [P5-M7](../../archive/phases/phase-5/milestone-07-connector-requalification-overview.md)
