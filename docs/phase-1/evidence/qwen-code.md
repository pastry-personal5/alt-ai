# Qwen Code verification

Status: Active

Live probe record for Qwen Code. The installed executable and configured local endpoint accepted a bounded synthetic request.

- Version: `0.26.4`
- Transport: headless stream JSON probe; ACP/session capabilities remain unverified live
- Command shape: `qwen --safe-mode --output-format stream-json --include-partial-messages --max-tool-calls 0 --max-session-turns 1 --max-wall-time 120s --chat-recording=false --prompt <synthetic-marker>`
- Workspace: repository workspace, no files requested or modified by the probe
- Expected invariant: one terminal result correlated with the request and synthetic text
- Observed on 2026-12-01: endpoint `127.0.0.1:8186` accepted the request; exit code `0`; one successful terminal result; assistant and text-delta stream events observed; one turn; no tool calls; reported duration `5.302s` and `25` output tokens
- Additional probes on 2026-12-01: cancellation terminated a long synthetic generation with exit `130`, no terminal result, and `Operation cancelled`; structured output succeeded with a `structured_output` tool call and `structured_result: {"smoke":"SMOKE_OK"}` (the installed CLI counted that synthetic call against a zero tool budget, so the probe used a budget of `3`); a recorded two-turn session resumed successfully and recovered `RESUME_MARKER_7F3A`; native `/compress` resumed successfully and emitted a compression marker including `contextCompression`/`phase: "done"`
- Image probe: `@/Users/user1/work/gu/src/assets/send.png` caused `read_file` tool calls, not an image content block; the bounded run ended without a terminal result. Native image input is therefore `unknown` for this transport/profile
- Capability status: one-shot text, streaming, cancellation, structured output, native resume, and compaction are verified for this profile; image input is `unknown`
- Follow-up: do not claim image input until an image content block or a successful documented image-capable transport is observed
