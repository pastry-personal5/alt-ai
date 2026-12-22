# P6-M1 explicit reasoning effort

Status: Done

Expose per-request reasoning effort through each connector, including an explicit Off setting where the selected model can disable thinking.

## Completion checklist

- [x] Codex, Claude Code, Ollama, oMLX, and both Qwen Code connectors encode explicit reasoning controls and keep the defaults for requests that omit them.
- [x] Targeted regression tests cover native encodings and rejection where supported values are known.
- [x] The [user guide](../user-guide.md#set-reasoning-effort) describes backend and model limits.
- [x] The standard Cargo gate passes.

## Verification

The formatting check and Clippy passed. The full offline suite passed on rerun with 266 passing tests and 32 ignored live tests. The first run hit a transient Claude cancellation failure that passed both the targeted retry and the full rerun.

The Qwen headless build passed both pinned source hash checks, reported `0.28.4-alt-ai-literal.2`, and passed the bundled JavaScript syntax check. A local mock captured `chat_template_kwargs.enable_thinking: false` for Off on Qwen 3.8 Flash and Qwen4, and the selected `reasoning.effort` for Low, High, and ExtraHigh on Qwen4 Max.
