# Connector verification evidence

Status: Active

Sanitized records of connector versions, commands, observed protocol behavior, and implementation handoff requirements. These records contain no credentials, raw prompts, model output, or provider home contents.

| Record | Connector | Result |
|---|---|---|
| [qwen-code.md](qwen-code.md) | Qwen Code | One-shot, streaming, structured output, cancellation, resume, and compaction passed; image input remains unverified |
| [claude-code.md](claude-code.md) | Claude Code | Text, streaming, cancellation, structured output, and resume passed; image input and compaction remain unverified |
| [codex.md](codex.md) | Codex | One-shot passed; cancellation ended local process before terminal evidence |
| [ollama.md](ollama.md) | Ollama HTTP | Endpoint reachable; terminal frames observed; text probe did not qualify |
| [offline-fixtures.md](offline-fixtures.md) | Runtime fixtures | Required fixture inventory and acceptance tests |
