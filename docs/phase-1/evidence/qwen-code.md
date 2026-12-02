# Qwen Code verification

Status: Active

Initial direct ACP probes used Qwen Code `0.26.4`. The [candidate preflight review](#preflight-review) records the blocker under the connector launch policy.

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

The candidate live smoke test passed readiness and then returned `Rejected` with `ToolUnavailable` before dispatch. The model option now binds its value in one argument. Scripted peers verify that the adapter rejects unproven tool names before spawning Qwen and refuses malformed handshake frames before session creation. Qwen text qualification continues in P1-M11 and needs a complete inventory or an independently verifiable tool-free mode. [P1-M11 tooling gate](../milestone-11-qwen-acp-text-architecture.md#tooling-gate).
