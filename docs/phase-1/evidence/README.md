# Connector verification evidence

Status: Active

Sanitized records from the macOS 27.2.1 arm64 reference host. Each linked record identifies the tested executable or endpoint, model, profile, workspace, and terminal evidence. Optional capabilities are enabled only for verified transport and model combinations.

| Record | 1.0.0 transport | One-shot and streaming | Cancellation |
|---|---|---|---|
| [Qwen Code](qwen-code.md) | ACP over stdio | Verified | Provider-confirmed |
| [Claude Code](claude-code.md) | Print-mode stream JSON | Verified | Provider-confirmed |
| [Codex P1-M6](codex.md#p1-m6-connector-qualification) | App Server over stdio | Verified through the public connector | Provider-confirmed |
| [Ollama](ollama.md) | Native HTTP chat | Verified | Local abort observed, provider state uncertain |

| Connector | Structured output | Image input | Native resume | Compaction |
|---|---|---|---|---|
| Qwen Code | Disabled | Disabled | Verified | Verified |
| Claude Code | Verified | Disabled | Verified | Disabled |
| Codex | Verified | Verified | Verified | Verified |
| Ollama | Disabled | Disabled | Unsupported | Unsupported |

The [offline fixture and acceptance inventory](offline-fixtures.md) links the deterministic evidence and names the P1-M3 cases.
