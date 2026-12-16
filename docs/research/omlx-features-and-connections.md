# oMLX features and connections

Status: Archived

Snapshot dated 2026-12-17 for P5-M2. The upstream inventory uses the oMLX v0.8.5 tag. Reference-system observations are recorded separately.

## Features at v0.8.5

| Area | Upstream behavior | Relevance to alt-ai |
|---|---|---|
| Models | oMLX discovers local models, manages loading and eviction, and can publish aliases and named profiles in the catalog. Model types and chat settings can be configured on the server. | Preserve the advertised identifier. An alias or model type alone does not identify the backing checkpoint. |
| Generation | OpenAI-compatible chat supports text, streamed deltas and usage, separate reasoning content, and model-dependent vision input. The server also implements structured output and tool calling. | Use Chat Completions for P5-M2 text. Qualify each still-image format independently using the selected vision configuration. |
| Tools | Chat can merge tools from the server's MCP configuration. The chat request accepts a tools-off choice. | Send `tool_choice: "none"` and treat any returned tool call as a policy violation. |
| Scheduling and reuse | Continuous batching schedules concurrent requests and tiered prefix caching reuses computation. | Observe timings per operation and keep history with the caller. Cache behavior is controlled by the server. |

[Versioned feature inventory and settings](https://github.com/jundot/omlx/blob/v0.8.5/README.md) · [Catalog](https://github.com/jundot/omlx/blob/v0.8.5/omlx/server.py#L3590-L3757) · [Tool handling and chat](https://github.com/jundot/omlx/blob/v0.8.5/omlx/server.py#L4709-L4774)

## API and client connections

| Connection | Upstream contract | P5-M2 treatment |
|---|---|---|
| OpenAI-compatible clients and SDKs | Point the base URL at the server's `/v1` prefix. The catalog is available at `GET /v1/models` and chat at `POST /v1/chat/completions` supports JSON and SSE. The server also documents Responses, legacy Completions and embeddings routes. | Use the catalog and SSE chat. The final result can be awaited independently of consuming provisional events. |
| Anthropic-compatible clients | Use the oMLX origin for the Messages API. The tagged documentation describes Claude client setup and model aliases. | Outside the Chat Completions connector scope. |
| oMLX app and server administration | The macOS app and server settings manage listening address, models, credentials, and operations. Administrative and inference routes can have different credential requirements. | Use a caller-managed server and inference access over literal loopback. Default to port 8196. |

[Versioned API compatibility and client setup](https://github.com/jundot/omlx/blob/v0.8.5/README.md#api-compatibility) · [Health and administrative status](https://github.com/jundot/omlx/blob/v0.8.5/omlx/server.py#L3186-L3285)

The upstream app lists OpenClaw, OpenCode, Codex, and other agent clients among its setup integrations. Its launcher supplies the server’s chat catalog to Codex CLI and the Codex app starting with Codex 0.148, and to Copilot CLI starting with 1.0.83. Both launchers need a restart to reflect changes in the server catalog. The Mistral Vibe launcher requires Vibe 2.26.0 or later and configures the provider for that process through environment variables. These are upstream integration claims. P5-M2 exercised the direct HTTP connection. [oMLX integrations](https://github.com/jundot/omlx/blob/v0.8.5/README.md#integrations)

The tagged quickstart uses port 8000, while alt-ai defaults to the reference installation’s port 8196. Upstream supports a LAN bind when a main API key is configured, with separate controls for unauthenticated inference and administrative access. P5-M2 admits only literal loopback origins and scopes its credential to catalog and chat requests. [oMLX CLI and bind configuration](https://github.com/jundot/omlx/blob/v0.8.5/README.md#cli-configuration)

## Reference observations and qualification

The installed app bundle reports 0.8.5. The reference loopback server returned `healthy` from `GET /health`. The companion OpenAPI response identified the serving version as 0.8.5. The unauthenticated catalog returned HTTP 401 and the authorized catalog exposed `Qwen4-35B-A3B-oQ6e-mtp` as `vlm`. [Live evidence](../phase-1/evidence/README.md#omlx-reference-verification)

A chat response's `model` field can echo the request. For an attributed fallback, the tagged server sets `x-omlx-serving-model` and also exposes `serving_model_id` in the JSON completion. Verify this behavior on the installed server. Public image support requires both recognition and a prompt-free observation that binds the deployment and backing model to the tested configuration. [Serving attribution](https://github.com/jundot/omlx/blob/v0.8.5/omlx/server.py#L1694-L1708) · [P5-M2 qualification plan](../archive/milestone-02-omlx-connector-overview.md)
