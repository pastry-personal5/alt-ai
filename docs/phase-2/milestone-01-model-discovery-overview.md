# P2-M1 — Model discovery

Status: Done

Add `Client::list_models` so applications can list a profile's models and the reasoning levels each one accepts, then choose them per request through `ProviderOptions`. [Architecture plan](milestone-01-model-discovery-architecture.md)

## Owner decisions

Recorded 2026-12-10 in the [Phase 2 changelog](changelog.md).

- List models for Codex first, then for Claude Code, Qwen Code, and Ollama where possible.
- Keep `ReasoningEffort` unchanged. Release as `1.3.0`.

## Scope

**In scope:** the public `ModelInfo` and `ModelReasoning` types, `Client::list_models`, one implementation per connector that can list, offline tests, user docs, and the `1.3.0` version bump.

**Out of scope:** new `ReasoningEffort` variants, per-model Ollama capability lookups, Qwen headless listing, and tagging or publishing a release.

## Completion checklist

- [x] Public API: `Client::list_models`, `ModelInfo`, `ModelReasoning`, and `Error::ModelListUnavailable` have rustdoc, and connectors without listing return that error. `headless_qwen_cannot_list_models` covers the default without starting a process.
- [x] Codex lists through `model/list` on a launch without the restricted catalog and sends no thread or turn. `codex_lists_models_without_the_catalog_or_a_turn` covers pagination, dropped levels, and malformed entries. `codex_model_list_fails_on_a_failed_page` covers failure.
- [x] Claude Code lists through the stream-json `initialize` control request with the connector's isolation flags. `claude_lists_models_from_initialize_without_a_prompt` covers parsing, the skipped `default` entry, and no prompt.
- [x] Qwen Code ACP lists through `session/new` `models.availableModels`, as bare IDs that the session check accepts. `lists_available_models_from_a_new_session_without_a_prompt` covers parsing, the rejected suffix, and deduplication.
- [x] Ollama lists through `/api/tags` on remote profiles. `lists_tagged_models_without_reasoning_levels` and `model_list_fails_on_an_error_status` cover it.
- [x] Live probe, 2026-12-10, Codex 0.172.0: `model/list` returned one model with the restricted catalog and eight without it.
- [x] Live, 2026-12-10, Codex 0.172.0: `codex_model_list_and_selection_live` listed models under a `gpt-6-luna` profile, then completed a turn whose override selected `gpt-5.6-luna` and `ReasoningEffort::Low` from the list. The outcome reported `gpt-5.6-luna` as the effective model.
- [x] Live, 2026-12-10, Claude Code 2.1.340: `claude_model_list_live` listed models with effort levels, sent no prompt, and left no process group running.
- [x] Live, 2026-12-12, Qwen Code 0.29.4: `qwen_model_list_live` listed the profile's model and left no process group running. `qwen_text_live` then completed streamed and one-shot turns on that model. Both used a disposable `HOME` whose Qwen configuration defined two `openai-responses` models on the local Ollama server. An earlier run with the `openai` provider type listed nothing, because the connector accepts only bare IDs and `(openai-responses)` suffixes.
- [x] Live, 2026-12-12, Ollama 0.40.3: `ollama_model_list_and_selection_live` listed three models, then completed a turn whose override selected `qwen3.6:35b-a3b` from the list under a profile with an unavailable default.
- [x] README, user guide, architecture public contract, roadmap, docs index, and the `1.3.0` version updated. Release notes and the release archive are left for the release step.
- [x] Standard Cargo gate passes: `fmt --check` and `clippy -D warnings` are clean, and `cargo test` passed 213 with 18 ignored in the library tests. One earlier full run failed `cancel_reconciles_matching_results_and_times_out_without_one` (Uncertain instead of Cancelled). That timing test is outside the changed code and passed 5 times alone and in the rerun. Repeated on 2026-12-12 after adding the Ollama live test: 213 passed with 18 ignored.
