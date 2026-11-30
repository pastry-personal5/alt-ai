# Qwen Code verification

Status: Active

Live verification of the ACP stdio candidate on Qwen Code `0.26.4`, in addition to earlier headless diagnostics.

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
