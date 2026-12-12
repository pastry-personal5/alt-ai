# P2-M1 architecture — Model discovery

Status: Active

How each connector lists models, and the public types it returns.

## Public contract

- `Client::list_models(&Profile) -> Result<Vec<ModelInfo>, Error>` resolves the profile, then asks its connector. Like `check`, it skips admission and is bounded by the profile's startup limit.
- `ModelInfo` holds `model`, the exact value for the matching `ProviderOptions` model field, an optional `display_name`, and `reasoning: ModelReasoning`.
- `ModelReasoning` is `Unreported`, `Codex { supported, default }`, or `Claude { supported }`. Each variant matches the `ProviderOptions` variant that sets the level.
- Connectors that can't list return `Error::ModelListUnavailable`. Provider failures return the same error.

## Connectors

| Connector | Source | Reasoning |
|---|---|---|
| Codex | `initialize`, then paginated `model/list`, on an App Server launched without `model_catalog_json`. The restricted catalog limits the list to the profile's model. | `supportedReasoningEfforts` and `defaultReasoningEffort`. Only `low`, `medium`, `high`, and `xhigh` map to `ReasoningEffort`. Others are dropped. |
| Claude Code | The `initialize` control request on a stream-json launch with the connector's isolation flags. The `default` picker entry is skipped, because the model it resolves to is also listed. | `supportedEffortLevels` mapped to `ClaudeReasoningEffort`. |
| Qwen Code ACP | `session/new` `models.availableModels`. Each `modelId` is reduced to the bare ID `--model` takes. Only bare IDs and `(openai-responses)` suffixes are kept, matching what the session check accepts, and duplicates are merged. | `Unreported`. |
| Ollama | `GET /api/tags` on remote profiles. Local-only profiles take no model override, so they return the error. | `Unreported`. Use `think` per request. |
| Qwen headless | Not supported. | — |

Readiness model checks share the Codex pagination helper.
