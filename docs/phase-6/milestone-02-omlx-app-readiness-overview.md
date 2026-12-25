# P6-M2 oMLX application readiness

Status: Done

Close the gaps that stop an application such as buddi from moving its local Ollama captions and scripts to oMLX. This milestone fixes connector faults and adds temperature, an output limit, and model warm-up.

## Why

buddi sends one JPEG caption request or one text script request at a time through `ConnectorConfig::OllamaLocal`. It sets temperature and output length on each request, warms the model before a slideshow, and turns diagnostics into messages such as "can't reach the server". The oMLX connector already covers text, JPEG, history, thinking off, and JSON Schema. It lacks the rest.

## Findings

Checked on 2026-12-25 against alt-ai 6.1.0 source and the reference server at `127.0.0.1:8196`, which now reports oMLX 0.8.9. No inference request was sent.

| # | Finding | Effect | Plan |
|---|---|---|---|
| 1 | Health, catalog, and version replies are read under `Limits::wire_bytes`. `/openapi.json` is 171,063 bytes on 0.8.9. | A profile with a smaller wire limit can't send anything. buddi uses 64 KiB for captions and 16 KiB for scripts. | Fix |
| 2 | `open` reports every version-probe failure as `ToolUnavailable`. | A size limit or lost connection looks like a tool-policy failure. | Fix |
| 3 | A refused connection is `TransportFailed`. Local Ollama reports `ConnectionFailed`. | An app can't tell "server not running" from other transport failures. | Fix |
| 4 | A malformed catalog reply is `InvalidTerminal`, which describes a bad end to a generation. | An app can't tell "something else is on this port" from a bad model reply. | Fix |
| 5 | `OmlxOptions` has no temperature. | Requests use the server's setting, 0.7 on the reference model. buddi uses 0.2 for captions, 0.5 for scripts, and 0.8 when retrying a duplicate. | Add |
| 6 | `OmlxOptions` has no output limit. | The reference model allows 16,384 tokens. buddi caps replies at 300. | Add |
| 7 | There is no way to load a model without sending a prompt. | The first caption pays for a cold load. | Add |
| 8 | `Client::list_models` turns every oMLX failure into `Error::ModelListUnavailable`. | An app can't tell a stopped server from a rejected key or an oversized reply. | Fix |
| 9 | The live connector test requires version `0.8.5` exactly. | It can't pass on the installed 0.8.9, although the version rule accepts it. | Fix |

## Scope

**In:** the nine items above, the remaining common sampling settings, a seed, and stop strings, offline fixtures, live checks on the installed server, and user documentation.

**Out, with the reason:**

- **JSON Schema with an image.** The combination is unqualified. buddi can keep parsing caption JSON from text, as it does today.
- **Context length and residency per request.** oMLX sets these on the server through `max_context_window`, pinning, and idle timeout.
- **Specialist settings.** XTC, n-gram blocking, `repetition_context_size`, `logit_bias`, and `ignore_eos` have no current need. Log probabilities need a new result type. GPU power and SpecPrefill are server tuning.
- **Caching the version probe.** Each turn re-reads the catalog and version. The version download took about 4 ms on loopback.
- **Control lookups on other connectors.** `ConnectorConfig::Ollama` also reads its version and model list under `wire_bytes` and hides some causes. `OllamaLocal`, which buddi uses, already has a fixed 64 KiB probe limit and typed diagnostics.
- **Speech, transcription, unload, and server settings.** Outside a chat connector.
- **buddi changes and publishing a release.** Separate work. See the [handoff](milestone-02-omlx-app-readiness-architecture.md#buddi-handoff).

## Owner decisions

Decided by the project owner on 2026-12-25.

1. **Warm-up.** Add a typed `ProviderOptions::OmlxWarmup` that calls oMLX's load route. [Alternatives](milestone-02-omlx-app-readiness-architecture.md#warm-up)
2. **Version target.** `6.2.0`. The API additions are source-compatible. The changed diagnostics need a release note.
3. **Phase scope.** Phase 6 is now "Request controls and application readiness". It stays open after P6-M2, until the owner explicitly approves closure.
4. **Control lookups.** The version and model-list lookups get their own fixed limit of 1 MiB and report the real error. For `Client::list_models`, this plan does that with a new `Error::ModelListFailed(Diagnostic)`. The owner approved that public variant on 2026-12-25. [Design](milestone-02-omlx-app-readiness-architecture.md#model-list-errors)
5. **Sampling settings.** Add `top_p`, `top_k`, `min_p`, the repetition, presence, and frequency penalties, `seed`, `stop`, and `thinking_budget`. This replaces the earlier plan to wait for buddi's comparison. [Design](milestone-02-omlx-app-readiness-architecture.md#sampling-settings)
6. **Aliased models.** Warm-up keeps the same model-list check as chat, so a model that the server lists only by an alias can't be warmed up. [Design](milestone-02-omlx-app-readiness-architecture.md#warm-up)

## Completion checklist

- [x] The owner decisions above are recorded in the [changelog](changelog.md).
- [x] A profile with `wire_bytes` of 16 KiB completes a short chat when `/openapi.json` is larger than that limit. The chat stream still obeys the caller's limit.
- [x] A version or model-list reply over 1 MiB reports `WireLimit`, whatever the profile's `wire_bytes`.
- [x] Before chat, a refused connection reports `ConnectionFailed`, a malformed control reply `InvalidProtocol`, an HTTP error its own status, and an unsupported version `ToolUnavailable`. No prompt is sent in any of these cases.
- [x] `Client::list_models` on oMLX returns `Error::ModelListFailed` with the same diagnostics. Other connectors are unchanged.
- [x] `temperature` and `max_tokens` reach the request body when set and are absent when unset. Invalid values return `Error::InvalidRequest` before any network traffic.
- [x] The added sampling settings, seed, stop strings, and thinking budget follow the same rules. Live, one request accepts all the sampling settings, a stop string ends the reply, and a budget shortens reasoning.
- [x] Reaching `max_tokens` returns `FinalStatus::Incomplete`.
- [x] Warm-up completes for a loaded model, sends no prompt, and reports load failures and cancellation correctly. The owner exempted the live cold-load test.
- [x] Existing requests that omit the new options send the same body as in 6.1.0.
- [x] Live tests pass on the installed oMLX version, including a JPEG caption and a Korean script under buddi's settings. The [support matrix](../phase-1/evidence/README.md) records the result.
- [x] The user guide, troubleshooting guide, and offline fixture inventory match the code.
- [x] The standard Cargo gate passes.

Added when the milestone was reopened for review:

- [x] `thinking_budget` is sent only when the request turns thinking on.
- [x] The docs say that a model the server lists only by an alias can't be warmed up.
- [x] The full Cargo gate passes on the final review changes.
- [x] The live oMLX tests pass again after the review changes.
- [x] The project owner decided whether warm-up should support a model listed only by an alias: it doesn't.

## Verification record

Recorded on 2026-12-25, before the milestone was reopened.

- **Offline.** `cargo fmt`, `cargo clippy`, `cargo doc`, and `cargo test` pass, with 281 tests passed. The [oMLX fixtures](../../src/connector/omlx/tests.rs) cover the control limit, diagnostics, generation settings, and warm-up.
- **Timing flakes.** Across this milestone's full runs, two process-timing tests outside the oMLX connector failed once each: `cancel_reconciles_matching_results_and_times_out_without_one` and `drop_stops_known_helpers`. Each passed five of five alone, and the last four full runs were clean. The unmodified 6.1.0 code also failed one of four runs, on `cleanup_stops_helpers`.
- **Live.** All nine oMLX tests have passed on 0.8.9. `reference_omlx_image_formats` is intermittent: it failed in two of eight runs, each time on the count in the last HEIF image. It sends no sampling settings, so the server samples at its own temperature. The [support matrix](../phase-1/evidence/README.md#omlx-reference-verification) has the results.
- **Exempted.** The project owner exempted the live cold-load test on 2026-12-25. Loading an unloaded model through warm-up, and how long that takes, remain untested on a real server. Offline fixtures cover a load that outlasts `startup`.
- **After reopening, 2026-12-25.** The full Cargo gate passes with 281 tests, and all nine live oMLX tests passed in one run on the reference model. The review findings themselves weren't reproduced live: no test uses a Gemma 4 model or a model with a server alias.

See the [architecture](milestone-02-omlx-app-readiness-architecture.md) and [execution plan](milestone-02-omlx-app-readiness-execution-plan.md).
