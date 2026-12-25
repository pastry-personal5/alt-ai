# P6-M2 oMLX application readiness architecture

Status: Active

Extend the existing oMLX connector and leave the shared runtime lifecycle alone. The [overview](milestone-02-omlx-app-readiness-overview.md) lists the findings, scope, and owner decisions.

## Approaches

| Approach | Trade-off |
|---|---|
| **Extend `ConnectorConfig::Omlx`** (recommended) | Small additive change. Applications choose provider-specific options, as they do now. |
| Add a non-streaming `OmlxLocal` profile that mirrors `OllamaLocal` | Closer to buddi's current code, but duplicates authentication, catalog, version, and image admission for one consumer. |
| Add provider-neutral generation options | One set of settings for every backend, but too broad for this need, and each CLI connector would need its own support rules. |

Streaming stays. Applications that want only the final result already call `operation.result()`.

## Affected modules

| File | Change |
|---|---|
| `src/api/request.rs` | New `OmlxOptions` fields and `ProviderOptions::OmlxWarmup` |
| `src/api/outcome.rs` | Rustdoc on `ConnectionFailed`, which is no longer Ollama-only |
| `src/api/error.rs`, `src/client.rs` | New `Error::ModelListFailed(Diagnostic)` and `list_models` rustdoc |
| `src/runtime/request.rs` | Admit an empty message list for oMLX warm-up and mark it `OperationKind::Warmup` |
| `src/connector/omlx/mod.rs` | Control-reply limit, diagnostics, body fields, validation, warm-up dispatch |
| `src/connector/omlx/stream.rs` | Connection diagnostic and use of the shared HTTP status mapping |
| `src/connector/omlx/load.rs` | New warm-up exchange |
| `src/connector/omlx/tests.rs`, `tests/omlx_live.rs` | Offline and live coverage |

## Control replies

Health, catalog, version, and load replies are connector traffic, not model output. Read them under a private 1 MiB constant, `CONTROL_REPLY_BYTES`, about six times the current OpenAPI document. `Limits::wire_bytes` keeps bounding the chat stream.

This changes both directions. Profiles with small wire limits start working, and profiles with the default 32 MiB limit get a tighter bound on control replies. The limit isn't configurable.

## Diagnostics

| Condition | 6.1.0 | P6-M2 |
|---|---|---|
| Connection refused | `TransportFailed` | `ConnectionFailed` |
| Version route returns an HTTP error | `ToolUnavailable` | `HttpStatus`, `AuthenticationFailed`, or `RateLimited`, as the catalog already does |
| Control reply isn't valid oMLX JSON | `InvalidTerminal`, or `ToolUnavailable` for the version | `InvalidProtocol` |
| Control reply is over the limit | `WireLimit`, or `ToolUnavailable` for the version | `WireLimit` |
| Version is readable and unqualified | `ToolUnavailable` | Unchanged |
| Chat stream is malformed | `InvalidTerminal` | Unchanged |

The tool gate stays closed. Any version-probe failure still stops the request before the prompt is sent. Only the reported reason changes. `Client::check` keeps its stage results.

If the connection is refused at the chat POST itself, after the checks passed, the diagnostic is `ConnectionFailed` and the status stays `Uncertain`. The runtime counts the turn as dispatched by then, as it does for Ollama.

### Model-list errors

`Client::list_models` returns `Error`, which has no room for a cause today. Add one variant:

```rust
/// The provider's model list could not be read, for this reason.
ModelListFailed(Diagnostic),
```

The oMLX connector returns it for every failure in its lookup: credential, connection, HTTP status, size, and reply shape. `Error` is `#[non_exhaustive]` and `Diagnostic` is `Copy`, so the variant is source-compatible.

`ModelListUnavailable` still means that the connector can't list models. It also still covers the startup timeout, which `Client::list_models` applies to all connectors, and failures on the other connectors. An application that matches `ModelListUnavailable` to detect a failed oMLX lookup must also match the new variant, so the migration notes must say so.

## Generation settings

```rust
pub struct OmlxOptions {
    pub enable_thinking: Option<bool>,
    pub reasoning_effort: Option<OmlxReasoningEffort>,
    /// Finite nonnegative sampling temperature. Omission uses the server's setting.
    pub temperature: Option<f64>,
    /// Maximum generated tokens, at least one. Omission uses the server's setting.
    pub max_tokens: Option<u32>,
}
```

The struct is `#[non_exhaustive]`, so the new fields are source-compatible. Encode each field only when set. This keeps existing request bodies unchanged.

oMLX resolves `max_tokens` as request, then model setting, then global setting. Temperature follows the same order unless the server's `force_sampling` is on. In that case the server ignores the request value. The connector can't detect this, so the user guide must say so. The reference model has `force_sampling` off.

With thinking on, reasoning tokens may use up `max_tokens` before the answer starts. Confirm this in the live test and document it next to the field.

### Sampling settings

These optional fields follow the same rule: sent only when set, and checked before any network traffic.

| Field | Type | Accepted values |
|---|---|---|
| `top_p` | `Option<f64>` | Above 0, up to 1 |
| `top_k` | `Option<u32>` | Any; 0 turns it off |
| `min_p` | `Option<f64>` | 0 to 1 |
| `repetition_penalty` | `Option<f64>` | Finite, above 0; 1.0 turns it off |
| `presence_penalty`, `frequency_penalty` | `Option<f64>` | Any finite value |
| `seed` | `Option<u64>` | Any; best effort |
| `thinking_budget` | `Option<u32>` | Any; sent only when the request turns thinking on, because the server can otherwise cut into the answer on models such as Gemma 4 |
| `stop` | `Vec<String>` | No empty strings; an empty list isn't sent |

`force_sampling` overrides only `temperature`, `top_p`, and `top_k`. The reference model's server settings are `top_p` 0.8, `top_k` 20, and `presence_penalty` 1.5, and an unset field keeps them. The ranges and precedence come from the installed 0.8.9 server source.

## Warm-up

| Option | Trade-off |
|---|---|
| **`ProviderOptions::OmlxWarmup` using `POST /v1/models/{id}/load`** (chosen) | Sends no prompt, returns `Completed`, and exposes load failures. Matches the `OllamaWarmup` precedent. Aliases and IDs that contain `/` don't work. |
| Send a chat with `max_tokens: 1` | Needs no API beyond the output limit and accepts aliases. It runs inference and normally ends as `Incomplete`, so each application must treat that as success. |
| Rely on server pinning | Needs no code. The app can't confirm readiness, and an unpinned model still loads cold. |

The variant carries no data, because the load route takes no context or residency setting. The request must have no messages and use `OutputMode::Text`.

1. `open` runs the same credential, catalog, and version checks as chat.
2. Build the load URL with percent-encoded path segments. A model ID is never inserted as raw text.
3. Return an exchange that sends the POST when first polled. The server replies only after loading finishes, so `no_progress` (90 seconds by default) and `wall_time` bound a cold load. `startup` doesn't. An application with a slower cold load must raise `no_progress`.
4. Accept `200` only with `status` of `ok` and the requested `model_id`. "Already loaded" also returns this shape.
5. Emit `Accepted`, then a `Completed` terminal with the effective model. Emit no text or usage.

| Server reply | Outcome |
|---|---|
| 401, 403 | `Rejected`, `AuthenticationFailed` |
| 404 | `Rejected`, `HttpStatus(404)`. The catalog lists the ID but the load route doesn't know it, as happens with an alias. A model's main alias replaces its own ID in the catalog, so the own ID then fails earlier with `ModelUnavailable`. |
| 405 | `Rejected`, `HttpStatus(405)`. The ID contains `/`. The server decodes `%2F` before routing, and its load route accepts one path segment. |
| 409 | `Rejected`, `HttpStatus(409)`. The model is loading, busy, or unavailable. |
| 429 | `Failed`, `RateLimited` |
| 507 and other 5xx | `Failed`, `HttpStatus`. 507 means the server lacks memory for the model. |

The table and success shape come from reading the installed 0.8.9 server source. Fixtures and the live test still have to confirm them.

The load route always enforces the server's API key policy. A server that allows unauthenticated inference can therefore accept a chat without a key and still answer warm-up with 401.

Cancelling closes the connection. The server may keep loading, so the outcome is `Uncertain`, as with chat. alt-ai never unloads a model.

Warm-up doesn't pin the model. Residency stays with the server.

## Verification

Offline tests use the existing loopback fixtures in `src/connector/omlx/tests.rs`. Live tests use the installed server with `Qwen4-35B-A3B-oQ6e-mtp`, the only oMLX model qualified for images and schema output. They must cover what fixtures can't: whether the server honors the settings, and whether a cold load finishes within the limits.

A cold-load test needs the model unloaded first. The reference model is pinned and may be in use by other clients, so the owner unloads it by hand. The automated test never unloads anything.

## buddi handoff

These are buddi changes and need their own plan and owner approval there.

- **Credential.** The reference server rejects requests without a key. buddi has no key setting today. It needs a source for one and a `CredentialResolver`.
- **Wire limit.** The chat stream repeats a JSON envelope for each chunk, so 300 tokens can exceed buddi's 16 KiB and 64 KiB `wire_bytes`. Raise `wire_bytes` to 1 MiB and keep `result_bytes` and `record_bytes` small.
- **Model.** Strict image admission requires `Qwen4-35B-A3B-oQ6e-mtp`, so prompts need a fresh comparison and cached captions will regenerate. Other vision models need `allow_unqualified_one_shot()`.
- **Settings.** `num_predict` becomes `max_tokens`. `num_ctx` and `keep_alive` become server settings. Decide how caption provenance should treat server settings that buddi can't see.
- **Schema.** Scripts can use `OutputMode::JsonSchema`. Keep buddi's repetition, politeness, and address checks.
- **Blockers.** Map `ConnectionFailed`, `InvalidProtocol`, `ModelUnavailable`, and `AuthenticationFailed` to user messages. The last one is new for buddi. If buddi lists models, read the same diagnostics from `Error::ModelListFailed`.
- **Decision gate.** Compare total time, valid-reply rate, and Korean quality against Ollama before switching. Keep Ollama until oMLX wins.
