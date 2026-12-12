# Web search across the six backend profiles

Status: Archived

As of 2026-12-12, Codex is the only alt-ai connector with a verified web search opt-in, and it uses cached results. This review compares the connector code at `5c2b5cf`, existing qualification runs and upstream documentation for [P2-M3](../archive/phases/phase-2/milestone-03-backend-capabilities-overview.md). No new inference or provider search calls were made.

## What an application can request today

| Profile | Web search through alt-ai | Evidence and limits |
|---|---|---|
| Codex App Server | **Verified cached search**, off by default. Add `web_search` to `cli.policy.allowed_tools` for one-shot text or streaming. | [App Server 0.172.0](../phase-1/evidence/codex.md#p1-m6-connector-qualification) exercised the search tool. The [connector](../../src/connector/codex/policy.rs) sets and checks `cached` or `disabled`. It exposes no live mode, required-search switch or search-count setting. |
| Claude Code print | **Off by default. Unknown under managed policy.** There is no search-only opt-in. | On [2.1.334 with managed tools](../phase-1/evidence/claude-code.md#p1-m14-managed-tools-qualification), initialization listed `WebSearch` and omitted `WebFetch`. Only [workspace Read](../phase-1/milestone-14-claude-managed-tools-overview.md#release-handoff) ran in qualification. Enabling `managed_tools` also delegates other tools and hooks. |
| Qwen Code ACP | **Built-in search disabled** by the [safe-mode launch](../../src/connector/qwen/mod.rs). | No client MCP servers are supplied. Qwen can still run other built-ins under its default approval policy. An empty alt-ai tool set gives no general network isolation guarantee. [ACP evidence](../phase-1/evidence/qwen-code.md#qwen-code-0284-requalification) |
| Qwen Code headless | **Disabled.** [Safe mode and a zero ordinary tool-call budget](../../src/connector/qwen/headless.rs) both apply. | The [headless probe](../phase-1/evidence/qwen-code.md#headless-fallback-evaluation) verified the ordinary tool cap. Its schema submission exception grants no search access. |
| Ollama chat | **Unavailable in this connector.** | The [chat request](../../src/connector/ollama/mod.rs) supplies no search tool and the connector has no loop to run one. An Ollama model that supports tool calling still needs a search service. |
| Ollama local-only | **Unavailable by design.** | The [local profile](../../src/connector/ollama/local.rs) requires an approved cloud-disabled loopback deployment. [Disabling Ollama cloud](https://docs.ollama.com/faq) also disables its web search. |

## Provider features and limits

These limits count different things. None describes the remaining allowance on a user's account.

| Provider | Upstream feature | Documented limit or control |
|---|---|---|
| [Codex](https://learn.chatgpt.com/docs/web-search) | Hosted search supports disabled, cached, indexed and live modes. Cached search reads an OpenAI-maintained index. Indexed mode can access external pages through the index. | The guide gives no fixed call count. [Local captures](../phase-1/evidence/codex.md#web-search) observed external web access enabled for indexed and live. Neither mode is qualified in alt-ai. |
| [Claude Code](https://code.claude.com/docs/en/tools-reference#websearch-tool-behavior) | `WebSearch` returns titles and URLs. Reading a page uses the separate `WebFetch` tool. | Up to eight backend searches per tool call. The [default cap](https://code.claude.com/docs/en/env-vars) is 200 tool calls, applied [per turn in print mode](https://code.claude.com/docs/en/tools-reference#session-search-limit). Registration alone does not establish permission. |
| [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/developers/tools/web-search/) | Eligible DashScope configurations and Qwen subscriptions can supply built-in search. Both [0.28.4](https://github.com/QwenLM/qwen-code/blob/v0.28.4/docs/developers/tools/web-search.md) and [0.29.4](https://github.com/QwenLM/qwen-code/blob/v0.29.4/docs/developers/tools/web-search.md) disable it in safe mode. | When enabled upstream, `maxPerSession` defaults to 200 calls and accepts up to 10,000. Neither alt-ai launch enables it. |
| [Ollama](https://docs.ollama.com/capabilities/web-search) | A separate hosted `POST https://ollama.com/api/web_search` requires an Ollama API key. The application can pass results to a model through a [tool loop](https://docs.ollama.com/capabilities/tool-calling). | `max_results` defaults to five and caps results at ten per query. [Rate limits](https://ollama.com/blog/web-search) apply separately. |

## Implications for P2-M3

- **Permission.** Report the effective profile policy and search mode separately from model metadata. [Readiness](../../src/api/check.rs) reports a tools stage. It cannot promise that a turn will search. Keep [Codex schema, image and retained modes](../../src/connector/codex/readiness.rs) tools-off under their current qualifications.
- **Execution.** A caller can observe `Event::Tool` for `web_search`. [Codex maps completion](../../src/connector/codex/turn.rs) to `Finished { succeeded: None }`. The [live test](../../tests/codex_live.rs) checks the tool event and final turn, without verifying the returned page. A missing event in a bounded stream is inconclusive if delivery overflowed.
- **Sources.** The [public outcome](../../src/api/outcome.rs) has no dedicated search results or citation records. A URL in assistant text cannot establish search execution, source accuracy or freshness. A future claim about live results needs separate evidence of the effective mode, a completed search and a checked source.
