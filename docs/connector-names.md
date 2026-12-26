# Canonical connector names

Status: Active

This reference lists the built-in connectors and the Rust identifiers used to configure and identify them in this checkout.

| Connector name | `ConnectorId` | `ConnectorConfig` | Protocol |
|---|---|---|---|
| Qwen Code ACP | `ConnectorId::QwenAcp` | `ConnectorConfig::Qwen` | Agent Client Protocol over stdio |
| Qwen Code headless | `ConnectorId::QwenHeadless` | `ConnectorConfig::QwenHeadless` | Isolated headless JSON stream |
| Claude Code print mode | `ConnectorId::ClaudePrint` | `ConnectorConfig::Claude` | Print-mode JSON stream |
| Codex App Server | `ConnectorId::CodexAppServer` | `ConnectorConfig::Codex` | App Server over stdio |
| Ollama native chat | `ConnectorId::OllamaChat` | `ConnectorConfig::Ollama`, `ConnectorConfig::OllamaLocal` | HTTP `POST /api/chat` |
| oMLX Chat Completions | `ConnectorId::OmlxChat` | `ConnectorConfig::Omlx` | Loopback HTTP `POST /v1/chat/completions`, and WebSocket `/v1/audio/transcriptions/realtime` for live transcription |

Call `ConnectorConfig::connector()` to get the typed connector identity. The Qwen Code configurations select distinct connectors. Both Ollama configurations select `ConnectorId::OllamaChat`, including the local-only configuration. [Connector ID definitions](../src/api/request.rs) · [Configuration mapping](../src/api/profile.rs)

For setup, tested versions, and qualified capabilities, see the [user guide](user-guide.md#choose-a-connector) and the [connector support matrix](phase-1/evidence/README.md).
