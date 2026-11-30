# Codex App Server verification

Status: Active

Live verification of App Server over stdio on Codex CLI `0.172.0` and model `gpt-5.6-luna`.

- Profile `codex-app-server-r1`: authenticated CLI configuration. The server reported `readOnly` and approval policy `never` when creating and resuming the test thread.
- Command shape: `codex app-server --listen stdio:// --disable shell_tool --disable unified_exec -c 'mcp_servers={}'`. The client exchanged newline-delimited RPC records.
- Workspace: reference Mac, disposable working directory. The thread persisted to support the restart test. Prompts and the generated image were synthetic.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | In a fresh thread, the assistant text matched the expected marker and a correlated `turn/completed` reported status `completed`. | Verified |
| Streaming | `item/agentMessage/delta` carried provisional text on the matching thread and turn before final completion. The schema probe emitted five deltas and the resumed turn emitted six. | Verified |
| Cancellation | After a text delta, the client sent `turn/interrupt` with both IDs. The server acknowledged it and emitted a correlated `turn/completed` with status `interrupted`. | Provider-confirmed |
| Structured output | `turn/start.outputSchema` requested a required string property with a fixed allowed value. The terminal result was `completed` and the object matched the schema. | Verified |
| Image input | An image data URL carried a generated 32×32 PNG. The assistant matched the visible color and the turn completed. | Verified |
| Native resume | After shutdown, a new App Server process called `thread/resume` with the same thread ID and working directory. The next completed turn recovered the seeded marker. | Verified |
| Compaction | On the resumed thread, `thread/compact/start` emitted `item/completed` with `contextCompaction` and the matching terminal turn with status `completed`. | Verified |
