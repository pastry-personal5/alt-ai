# P6-M2 oMLX application readiness execution plan

Status: Active

Ordered, test-first tasks for the [architecture](milestone-02-omlx-app-readiness-architecture.md). Each task leaves the suite passing and fits one commit. Code here is a guide and has not been compiled.

## Before starting

- [x] Record the [owner decisions](milestone-02-omlx-app-readiness-overview.md#owner-decisions) in the [changelog](changelog.md).
- [x] Set the three P6-M2 docs and the phase entry to `Active`, and create a branch.
- [x] Run `cargo test --lib omlx` and confirm it passes before any change.

In each task, watch the new tests fail before changing the code, then rerun `cargo test --lib omlx`. No task adds a dependency.

## Task 1: Bound control replies separately

Fixes findings 1 and 2. Files: `src/connector/omlx/mod.rs`, `src/connector/omlx/tests.rs`.

- [x] Add a failing test, `large_control_replies_do_not_use_the_stream_limit`. Set `profile.limits.wire_bytes` to 16 KiB, pad the catalog and version fixtures with trailing spaces past 171,063 bytes, and expect a completed chat.
- [x] Add failing cases with a version reply and a catalog reply of `CONTROL_REPLY_BYTES + 1` bytes, under the default `wire_bytes`. Expect `WireLimit`, not `ToolUnavailable`, and no chat POST. Use exactly one byte over, so the fixture finishes writing before the client closes the connection.
- [x] Add the constant and use it in `health`, `version`, and `catalog`. Remove `Endpoint::wire_limit`.

```rust
/// Bounds health, catalog, version, and load replies. The chat stream uses `Limits::wire_bytes`.
const CONTROL_REPLY_BYTES: usize = 1024 * 1024;
```

- [x] In `open`, keep the probe's own diagnostic:

```rust
let version = endpoint.version().await?;
if !qualifies(&version, QUALIFIED_VERSION) {
    return Err(Diagnostic::ToolUnavailable);
}
```

- [x] Confirm that two existing tests still pass unchanged. `generation_is_withheld_for_missing_model_wrong_version_and_unqualified_images` covers `ToolUnavailable` for version `1.0.0`. `done_without_a_clean_http_end_does_not_confirm_completion` covers `WireLimit` on a chat stream over `wire_bytes`.
- [x] Commit: `fix(omlx): bound control replies separately`

## Task 2: Report connection and protocol failures

Fixes findings 3, 4, and 8. Files: `src/connector/omlx/mod.rs`, `src/connector/omlx/stream.rs`, `src/api/outcome.rs`, `src/api/error.rs`, `src/client.rs`, `src/connector/omlx/tests.rs`.

- [x] Add failing tests: bind a listener, drop it, and expect `ConnectionFailed`. Then return HTML from the catalog, and a wrong OpenAPI title from the version route, and expect `InvalidProtocol`. Return 500 from the version route and expect `HttpStatus(500)`. Assert that no chat POST arrives.
- [x] Add failing `Client::list_models` tests. Expect `Error::ModelListFailed` with `ConnectionFailed`, `AuthenticationFailed` for 401, `InvalidProtocol` for HTML, `WireLimit` for an oversized reply, and `CredentialUnavailable` without a resolver.
- [x] Move the status mapping in `Chat::response` into `http_failure(StatusCode) -> (FinalStatus, Diagnostic)` in `mod.rs`. Use its diagnostic for every non-200 reply in `version` and `catalog`. The catalog's current results don't change.
- [x] Add two more helpers in `mod.rs`. Use them for every control request, and use `send_error` in the `Sending` state in `stream.rs`.

```rust
fn send_error(error: reqwest::Error) -> Diagnostic {
    if error.is_connect() {
        Diagnostic::ConnectionFailed
    } else {
        Diagnostic::TransportFailed
    }
}

async fn control_json(reply: &mut reqwest::Response) -> Result<Value, Diagnostic> {
    http_json(reply, CONTROL_REPLY_BYTES)
        .await
        .map_err(|diagnostic| match diagnostic {
            Diagnostic::InvalidTerminal => Diagnostic::InvalidProtocol,
            other => other,
        })
}
```

- [x] Return `InvalidProtocol` from the shape checks in `health`, `version`, and `parse_catalog`. Leave the shared `http_json` and the stream parser unchanged.
- [x] Update the `ConnectionFailed` rustdoc to cover both local connectors.
- [x] Add `Error::ModelListFailed(Diagnostic)` with its `Display` arm, and update the `list_models` and `ModelListUnavailable` rustdoc. In the oMLX `models`, replace the `unavailable` closure with the variant itself:

```rust
let endpoint = self.endpoint(profile).map_err(Error::ModelListFailed)?;
```

- [x] Commit: `fix(omlx): distinguish connection and protocol failures`

## Task 3: Add temperature and output limit

Covers findings 5 and 6. Files: `src/api/request.rs`, `src/connector/omlx/mod.rs`, `src/connector/omlx/tests.rs`.

- [x] Add failing tests for the request body: both fields set, both unset with the keys absent, and temperature `0.0` sent as a value.
- [x] Add failing tests for `Error::InvalidRequest` with no network traffic: temperature NaN, infinite, or negative, and `max_tokens` of 0.
- [x] In `streaming_errors_do_not_complete`, extend the existing `finish_reason: "length"` case to assert that `Incomplete` keeps the partial text.
- [x] Add the two public fields with the rustdoc from the architecture. Add `..OmlxOptions::default()` to struct literals in the existing tests.
- [x] Encode the fields in `chat_body`:

```rust
if let ProviderOptions::Omlx(options) = &turn.request.options {
    if let Some(temperature) = options.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_tokens) = options.max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
}
```

- [x] Reject invalid values at the start of `validate_request`:

```rust
if let ProviderOptions::Omlx(options) = &request.options
    && (options.max_tokens == Some(0)
        || options
            .temperature
            .is_some_and(|value| !value.is_finite() || value < 0.0))
{
    return Err(Error::InvalidRequest);
}
```

- [x] Commit: `feat(omlx): add temperature and output limit`

## Task 4: Add model warm-up

Covers finding 7. Files: `src/api/request.rs`, `src/runtime/request.rs`, `src/connector/omlx/mod.rs`, `src/connector/omlx/stream.rs`, `src/connector/omlx/load.rs`, `src/connector/omlx/tests.rs`.

- [x] Add failing tests:
  - A loaded and a newly loaded model both return `Completed`, with empty text, no usage, and the effective model set.
  - The credential is sent, the POST body is empty, and no chat request arrives.
  - A model ID containing `/`, `?`, and `#` is percent-encoded into one path segment.
  - 401, 404, 405, 409, 429, and 507 map as in the [architecture](milestone-02-omlx-app-readiness-architecture.md#warm-up).
  - A different `model_id`, or a `status` other than `ok`, returns `InvalidProtocol` and never `Completed`.
  - Messages or a JSON Schema on a warm-up return `Error::InvalidRequest`. So does `OmlxWarmup` on an Ollama profile, and an empty message list with ordinary oMLX options.
  - A reply slower than `startup` still completes within `no_progress`. Cancelling an unanswered load returns `Uncertain`.
- [x] Add `ProviderOptions::OmlxWarmup` with `Provider::Omlx`.
- [x] In `runtime/request.rs`, map it to `OperationKind::Warmup` and allow its empty message list. Keep it out of `local_options`, which must stay Ollama-only.
- [x] In `validate_request`, require no messages and `OutputMode::Text` for the variant.
- [x] Add `load.rs` with an exchange that sends on first poll, maps HTTP errors with `http_failure`, reads the reply with `control_json`, and emits `Accepted` then the terminal. Follow the shape of `LocalExchange` in `src/connector/ollama/local.rs`.
- [x] In `open`, skip `chat_body` for a warm-up. After the shared catalog and version checks, build the URL and return the new exchange:

```rust
let mut url = reqwest::Url::parse(&endpoint.config.endpoint)
    .map_err(|_| Diagnostic::TransportFailed)?;
url.path_segments_mut()
    .map_err(|()| Diagnostic::TransportFailed)?
    .extend(["v1", "models", turn.model.as_str(), "load"]);
```

- [x] Commit: `feat(omlx): add model warm-up`

## Task 5: Verify on the installed server

Fixes finding 9. File: `tests/omlx_live.rs`. The owner supplies `OMLX_API_KEY` in the shell. Don't read it from oMLX's settings files or print it.

- [x] Replace the exact `0.8.5` assertion with a check for a reported version, and print it.
- [x] Add `reference_omlx_generation_settings`. Set `max_tokens` to 8 on a long-answer prompt, then expect `Incomplete` and at most 8 output tokens. Send the same prompt at temperature 0.0 and 0.8, and record the replies without asserting that they differ.
- [x] Remove `0.8.5` from the `#[ignore]` reasons, which name it as the required version.
- [x] Add `reference_omlx_warmup`. Expect `Completed`, and print the elapsed time.
- [x] Add `reference_omlx_app_workload`, with `wire_bytes` of 1 MiB, `result_bytes` of 64 KiB, and thinking off:
  - A synthetic JPEG with a caption prompt, temperature 0.2, and `max_tokens` 300.
  - A Korean two-speaker script with a JSON Schema, temperature 0.5, and `max_tokens` 300.
  - Print token counts and timings. Assert completion and valid JSON.
- [x] Run every live oMLX test:

```sh
ALT_AI_OMLX_MODEL=Qwen4-35B-A3B-oQ6e-mtp cargo test --locked --offline --test omlx_live -- --ignored --nocapture
```

- [ ] Ask the owner to unload the model, then run `reference_omlx_warmup` alone to record a cold load.
- [x] If the server ignores the temperature, check its `force_sampling` setting before changing the connector.
- [x] Commit: `test(omlx): cover application settings on the live server`

## Task 6: Document and close

- [x] [User guide](../user-guide.md#configure-omlx): the new options, the `force_sampling` and thinking caveats, a warm-up example, the alias and `/` limits, the API key rule for warm-up, and server-owned context and residency. Update [model listing](../user-guide.md#list-and-choose-models) for `Error::ModelListFailed`. Add an API migration entry for the changed diagnostics and the new variant.
- [x] [Troubleshooting guide](../troubleshooting-guide.md): remove the advice to check the wire limit for a large OpenAPI reply. Add the new diagnostics, `Error::ModelListFailed`, and the 404, 405, 409, and 507 load failures.
- [x] [Support matrix](../phase-1/evidence/README.md): the tested version, model, settings, and results, with sanitized evidence.
- [x] [Offline fixture inventory](../phase-1/evidence/offline-fixtures.md) and [architecture](../architecture.md): control-reply limit and warm-up.
- [x] Run the full gate:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

- [ ] Check the overview items against evidence, add a verification record there, and set P6-M2 to `Done`. Leave Phase 6 `Active`.
- [ ] Commit: `docs(omlx): record application readiness`

## Task 7: Plan the sampling settings

- [x] Move the sampling settings, seed, and stop strings into scope. Record the owner decision, the [design](milestone-02-omlx-app-readiness-architecture.md#sampling-settings), and a checklist item.

## Task 8: Add the sampling settings

Files: `src/api/request.rs`, `src/connector/omlx/mod.rs`, `src/connector/omlx/tests.rs`.

- [x] Extend the generation-settings tests: every field set, every field absent when unset, and each invalid value rejected before network.
- [x] Add the fields, encode them in `chat_body`, and check them in `validate_request`.
- [x] Commit: `feat(omlx): add sampling settings`

## Task 9: Verify and document the sampling settings

- [x] Add `reference_omlx_sampling_settings`. Send every setting in one request and expect completion. Check that a stop string ends the reply early. Run one seed twice and record the replies without requiring a match.
- [x] Add `thinking_budget`, requested by the owner during Task 8, with `reference_omlx_thinking_budget`. Compare reasoning progress events with and without a budget.
- [x] Update the user guide, support matrix, and offline fixture inventory, then rerun the full gate.

## Stop conditions

Stop and ask the owner if:

- the installed server doesn't honor `tool_choice: "none"` or returns a tool call;
- live JPEG or schema checks fail on the installed version, because the version rule would then be wrong;
- warm-up needs an admin route or an admin credential;
- a fix would need a source-breaking API change.
