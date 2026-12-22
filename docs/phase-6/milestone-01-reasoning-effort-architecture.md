# P6-M1 reasoning effort architecture

Status: Active

Keep reasoning controls in typed provider options and translate them at the connector boundary. Off selects a native disable control, and selectable levels follow each model's capabilities.

## Implementation

- Extend Codex and Claude Code effort options with native disable controls.
- Add an explicit oMLX Off value for Qwen4 and keep the generic thinking toggle.
- Encode Ollama's boolean and named thinking settings on native and local-only chat.
- Use Qwen Code's session reasoning option over ACP and wire explicit headless settings through the literal-input build.
- Verify the connector requests, update the user guide, and run the Cargo gate.
