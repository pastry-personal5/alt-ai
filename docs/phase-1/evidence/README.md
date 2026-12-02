# Connector verification evidence

Status: Active

This index records the current support of built-in connectors and links to the versioned, sanitized evidence from the reference host. The [product scope](../../product-scope.md) defines the 1.0.0 target.

## Built-in connector support

| Connector | Route | Public connector qualification | Cancellation |
|---|---|---|---|
| [Ollama](ollama.md#p1-m4-connector-verification) | Native HTTP chat | Readiness, one-shot text, and streaming | Local abort. Provider outcome remains uncertain without a terminal. |
| [Codex](codex.md#p1-m6-connector-qualification) | App Server over stdio | Readiness, one-shot text, streaming, cached web search, and opt-in read-only filesystem MCP | Provider-confirmed in the live checks. |
| [Claude Code](claude-code.md#p1-m5-launch-and-readiness) | Print-mode stream JSON | Candidate only. [P1-M5](../milestone-05-cli-connectors-overview.md#implementation-status) tracks live text qualification. | Interrupt observed in earlier CLI and loopback probes. |
| [Qwen Code](qwen-code.md#preflight-review) | ACP over stdio | Candidate preflight only. [P1-M11](../milestone-11-qwen-acp-text-overview.md) tracks the session tool-policy blocker. | Provider-confirmed in an earlier direct ACP probe. |

A valid one-shot submission for Claude Code or Qwen Code returns `Error::AdapterUnavailable`. `Connector::check` can validate local configuration and leaves route-specific readiness and capabilities unknown when the adapter is unavailable.

## Optional capability evidence

No built-in route enables structured output, image input, native resume, or compaction. [P1-M7](../milestone-07-native-sessions-overview.md) tracks public connector qualification. The observations below come from direct provider probes.

| Connector | Structured output | Image input | Native resume | Compaction |
|---|---|---|---|---|
| [Ollama](ollama.md) | Rejected in tested profile | Rejected in tested profile | Unsupported on native chat | Unsupported on native chat |
| [Codex](codex.md) | Observed | Observed | Observed | Observed |
| [Claude Code](claude-code.md) | Observed | No qualifying probe | Observed | No qualifying probe |
| [Qwen Code](qwen-code.md) | No qualifying ACP probe | No qualifying ACP probe | Observed | Observed |

The [offline fixture inventory](offline-fixtures.md) links deterministic tests and sanitized fixtures.
