# Connector verification evidence

Status: Active

This index records the current support of built-in connectors and links to the versioned, sanitized evidence from the reference host. The [product scope](../../product-scope.md) defines the 1.0.0 target.

## Built-in connector support

| Connector | Route | Public connector qualification | Cancellation |
|---|---|---|---|
| [Ollama](ollama.md#p1-m4-connector-verification) | Native HTTP chat | Readiness, one-shot text, and streaming | Local abort. Provider outcome remains uncertain without a terminal. |
| [Codex](codex.md#p1-m6-connector-qualification) | App Server over stdio | Readiness, one-shot text, streaming, cached web search, and opt-in read-only filesystem MCP | Provider-confirmed in the live checks. |
| [Claude Code](claude-code.md#p1-m5-public-connector-qualification) | Print-mode stream JSON | Claude Code `2.1.333` with `claude-sonnet-5-5`. Readiness, one-shot text, and streaming with tools off. | Provider-confirmed in the live text check. |
| [Qwen Code](qwen-code.md#preflight-review) | ACP over stdio | Candidate preflight only. [P1-M11](../milestone-11-qwen-acp-text-overview.md) tracks the session tool-policy blocker. | Provider-confirmed in an earlier direct ACP probe. |

A valid one-shot Qwen Code submission returns `Error::AdapterUnavailable`. `Connector::check` can validate local configuration and leaves route-specific readiness and capabilities unknown for that route.

## Optional capability evidence

These capabilities are gated by the exact model, version, policy, and feature combination. See the [P1-M7 live scope and dispositions](optional-capabilities.md).

| Connector | Structured output | Image input | Native resume | Compaction |
|---|---|---|---|---|
| [Ollama](ollama.md) | Unsupported on the reference endpoint | One trailing PNG on the reference endpoint with `qwen3.6:35b-a3b` | Unsupported on native chat | Unsupported on native chat |
| [Codex](codex.md) | One-shot on `0.172.0` with `gpt-5.6-luna` and tools off | One-shot inline PNG under the same scope | Retained with explicit persistence opt-in | Confirmed in retained sessions |
| [Claude Code](claude-code.md) | Disabled under the qualified tool policy | Deferred | Disabled pending pre-dispatch policy proof | Deferred |
| [Qwen Code](qwen-code.md) | Blocked by P1-M11 | Blocked by P1-M11 | Blocked by P1-M11 | Blocked by P1-M11 |

The [offline fixture inventory](offline-fixtures.md) links deterministic tests and sanitized fixtures.
