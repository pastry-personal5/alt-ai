# Offline fixture and acceptance inventory

Status: Active

This inventory links the offline tests and fixtures for the shared runtime, built-in connectors, and CLI candidates. Use synthetic content and replace IDs with stable placeholders when creating fixtures.

## Existing evidence

- [P1-M1 local checks](../milestone-01-research-findings.md#evidence-and-p1-m2-verification) record Qwen ACP initialization and rejection without a configured model profile, and Codex App Server initialization, ephemeral thread creation, and the generated protocol schema.
- [Local CLI runtime observations](../../research/cli-connector-runtime-research.md#evidence-and-verification) describe Codex thread isolation during offline load and unsubscribe checks.
- A disposable copy of GU's `agent-connectors` crate at revision `02d5a9f` passed `cargo test --offline` on the reference Mac (11 unit, 5 consumer, and 18 process tests). The tests exercised the recorded Qwen headless, Claude print, and Codex exec streams, additive events, missing terminal results, sanitization, bounded wire and result bytes, an allowlisted environment, local interruption, and process-group cleanup. See the [P1-M1 prior-art inventory](../milestone-01-research-findings.md#prior-art).
- A disposable decoder replayed 15 frames from the [live Ollama stream](ollama.md) in one-byte chunks. The complete replay preserved text order and terminal `stop`. The probe also preserved an injected multibyte delta with an additive field, rejected a duplicate terminal, detected a missing terminal, and classified an error after provisional text as a provider error.
- A disposable scheduling prototype exercised count and byte overflow separately. Adjacent text coalesced in order. At either limit, the other session completed before the overflowing operation resolved. Repeated reads of the final outcome retained the overflow diagnostic.
- The BU `buddi-ollama` wire tests cover success and malformed responses, explicit terminal validation, and structured content. See the [Ollama record](ollama.md#prior-art).

These probes cover prior integrations, selected framing, and the scheduling behavior. The P1-M3 cases exercise the Rust supervisor, including provisional queue overflow and profile-bound session isolation.

## P1-M3 cases

| Fixture | Acceptance test | Expected outcome |
|---|---|---|
| `scripted-one-shot` | [`completes_one_shot_through_public_api`](../../../src/runtime/tests.rs) | `run` accepts a valid request, delivers ordered text, and returns a completed outcome with operation and profile provenance. The final result is also available when the caller never takes the stream. |
| `invalid-request`, `connector-unavailable` | [`rejects_before_returning_operation`](../../../src/runtime/tests.rs) | Invalid input or an unavailable built-in connector returns a typed submission error without dispatch. Failures after the caller receives a handle are reported through its final outcome. |
| `split-utf8-record` | [`decodes_records_across_reads`](../../../src/transport/tests.rs) | Splitting within a multibyte character, record, or delimiter still yields ordered events. Exercise each selected wire framing. |
| `additive-event` | [`tolerates_additive_fields_and_events`](../../../src/runtime/tests.rs) | Unknown fields and notifications leave correlation and the known terminal outcome intact. |
| `handshake-only`, `model-override-outside-scope` | [`keeps_readiness_and_capability_evidence_scoped`](../../../src/runtime/tests.rs) | A handshake can verify compatibility while inference is unknown. A model override outside verified optional-capability scope fails before turn dispatch. |
| `missing-terminal`, `duplicate-terminal`, `wrong-turn-id` | [`requires_one_correlated_terminal`](../../../src/runtime/tests.rs) | EOF after acceptance leaves provider state uncertain. Conflicting records and terminals for another turn cannot establish success. |
| `post-acceptance-error` | [`preserves_failure_after_partial_output`](../../../src/runtime/tests.rs) | An error after text or HTTP success becomes a failed final outcome. |
| `wire-read-failure`, `failure-after-terminal`, `failure-during-stop` | [`preserves_exchange_read_failures`](../../../src/runtime/tests.rs) | Read failures reach the final diagnostics. Malformed terminal evidence yields uncertainty, and failure of a required transport check blocks success even after provider completion. |
| `schema-invalid` | [`validates_structured_results_locally`](../../../src/runtime/tests.rs) | Locally invalid output produces a failed final outcome while preserving the observed provider terminal. |
| `queue-count-overflow`, `queue-byte-overflow` | [`preserves_final_result_after_overflow`](../../../src/runtime/tests.rs) | Coalesce adjacent text and adjacent progress while preserving their order. Overflow ends provisional delivery. The provider can still complete within wire and time limits, the final outcome carries the overflow diagnostic, and an independent session can finish. |
| `reader-dropped` | [`detaches_provisional_delivery`](../../../src/runtime/tests.rs) | Taking a second stream fails. A dropped reader leaves cancellation available and repeated result calls return the same outcome. |
| `cancel-while-queued` | [`cancels_before_dispatch`](../../../src/runtime/tests.rs) | Cancellation before admission produces a terminal cancellation without provider work. |
| `timing-boundaries` | [`measures_turn_wait_and_finalization_at_their_observed_boundaries`](../../../src/runtime/tests.rs) | A controlled clock verifies distinct first-protocol, first-text, terminal, finalization, cleanup, and total timing boundaries. |
| `timing-deadline-redaction` | [`redacts_private_diagnostic_fields`](../../../src/runtime/tests.rs) | The trace reports the last known stage and elapsed wait at the deadline. Unobserved terminal, text, and provider timings remain absent. |
| `claude-headless-command` | [`reconciles_correlated_headless_command_rejection`](../../../src/connector/claude/tests.rs) | A matching local unavailable-command record and zero-turn terminal classify a slash prompt as rejected. A mismatched session, text, or prompt shape leaves the outcome uncertain. |
| `queue-full`, `shared-origin-limit` | [`admits_bounded_work_per_profile_and_origin`](../../../src/runtime/tests.rs) | An origin-saturated profile rejects waiting work when its queue is disabled or full. Cancellation frees a queue slot, and a different origin can still make progress. |
| `shared-worker-limit` | [`admits_waiting_work_when_a_shared_worker_frees`](../../../src/runtime/tests.rs) | Client-wide saturation queues work at a separate origin. Releasing a worker admits the waiting operation. |
| `cancel-ack-then-terminal`, `completion-wins-cancel-race` | [`reconciles_cancel_with_terminal`](../../../src/runtime/tests.rs) | Acknowledgement alone leaves the operation pending. A correlated interruption confirms cancellation. A correlated completion that wins the race is retained. |
| `abort-without-terminal` | [`reports_uncertain_after_local_abort`](../../../src/runtime/tests.rs) | Stopping delivery and reaping the worker leaves the accepted provider state uncertain without a qualifying terminal. |
| `runtime-shutdown` | [`publishes_uncertainty_if_the_runtime_stops`](../../../src/runtime/tests.rs) | Dropping the supervisor's runtime closes the stream and publishes an uncertain outcome. |
| `queue-deadline`, `wall-deadline`, `no-progress-deadline` | [`enforces_independent_deadlines`](../../../src/runtime/tests.rs) | Queue expiry prevents dispatch. Wall time and lack of meaningful progress trigger reconciliation for active work. Reconciliation and cleanup run under their own budgets, even if the wall deadline has expired. |
| `oversized-record`, `wire-budget-exhausted`, `final-result-too-large` | [`enforces_limits_after_stream_detaches`](../../../src/runtime/tests.rs) | Each limit is enforced at its own boundary even without a provisional reader. The operation stops and reconciles with a diagnostic for the exceeded limit. |
| `rate-limit-with-retry-delay` | [`surfaces_rate_limit_without_retry`](../../../src/runtime/tests.rs) | A terminal rate-limit failure with or without a provider delay hint returns promptly without a second dispatch. |
| `resume-scope-mismatch` | [`rejects_cross_scope_resume_before_dispatch`](../../../src/runtime/tests.rs) | Wrong provider, connector identity, profile revision, or workspace prevents resume before provider work. |
| `same-native-session` | [`serializes_mutations_across_local_handles`](../../../src/runtime/tests.rs) | Two local handles for the same native session and resolved scope share the one-active-mutation limit. Waiting turns count against the profile queue while a separate session can use spare active capacity. |
| `codex-home-child-env` | [`uses_profile_codex_home_for_probe_and_worker`](../../../src/transport/tests.rs) | Fake Codex peers launched concurrently observe their own canonical home, including a path with spaces, while a profile using defaults sees no inherited `CODEX_HOME`. |
| `codex-home-invalid` | [`rejects_invalid_codex_home_before_spawn`](../../../src/transport/tests.rs) | Relative, missing, inaccessible, and non-directory paths return local configuration failures without a child launch. |
| `codex-home-scope` | [`scopes_codex_reuse_to_resolved_home`](../../../src/runtime/tests.rs) | Changing the resolved home with a reused revision cannot reuse readiness evidence, a worker, or a native handle. An explicit revision change refreshes readiness and worker selection at the same path. |
| `cleanup-timeout` | [`bounds_supervised_cleanup`](../../../src/transport/tests.rs) | A child that ignores graceful shutdown triggers bounded escalation, reap, and a cleanup report. |
| `cleanup-failure-after-terminal` | [`reports_cleanup_failure_independently_of_terminal_integrity`](../../../src/runtime/tests.rs) | Cleanup failure prevents success. An exchange with unresolved terminal integrity still reports uncertainty when cleanup fails. |
| `stderr-flood` | [`drains_stderr_with_a_bounded_tail`](../../../src/transport/tests.rs) | A fake child can finish while emitting more stderr than the retained tail budget. Diagnostics omit raw stderr content. |
| `diagnostic-sentinels` | [`redacts_private_diagnostic_fields`](../../../src/runtime/tests.rs) | Captured diagnostics omit synthetic prompt, output, secret, account, and private path markers on success and failure. |
| `profile-tool-denial` | [`denies_unauthorized_tool_requests`](../../../src/runtime/tests.rs) | Requests outside the profile policy or with unknown approval methods cannot receive an implicit allow. |


## P1-M4 cases

These tests use scripted exchanges or a local TCP listener and run as part of `cargo test`. No provider access is required.

| Coverage | Evidence |
|---|---|
| Public API, history, options, split UTF-8 and buffered thinking | `sends_history_options_and_streams_with_or_without_a_reader` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Progress merging at capacity and final result after overflow | `merges_progress_at_capacity_and_preserves_event_order` in [operation.rs](../../../src/operation.rs), `preserves_final_result_after_overflow` in [runtime tests](../../../src/runtime/tests.rs), and `overflow_detaches_events_and_metadata_has_a_separate_wire_budget` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Frame, HTTP, post-terminal, connection-loss, and bounded-body tables | `handles_all_ollama_frame_types_without_partial_malformed_records`, `maps_chat_status_without_exposing_or_waiting_for_unneeded_error_bodies`, `verifies_post_terminal_contract_for_all_terminal_statuses`, `distinguishes_unreachable_interrupted_and_terminal_free_chat`, `treats_connection_refused_after_version_as_post_dispatch_uncertainty`, `enforces_wire_record_and_result_budgets_without_an_event_reader`, and `bounds_http_json_even_when_data_arrives_in_chunks` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Rejection with a stalled 404 body, 404 wire limit, and contiguous result text | `keeps_chat_rejection_when_the_404_body_stalls`, `bounds_chat_404_bodies_by_the_wire_limit`, and `preserves_the_text_prefix_during_result_limit_reconciliation` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Limit precedence across chunk boundaries | `reports_the_first_exceeded_limit_across_chunk_boundaries` in [transport tests](../../../src/transport/tests.rs) |
| First poll, cancellation, deadlines, and read resumption | `skips_the_first_poll_when_cancelled_or_expired_at_open` and `cancellation_after_provider_completion_waits_for_clean_end` in [runtime tests](../../../src/runtime/tests.rs). `waiting_for_chat_headers_uses_wall_and_progress_deadlines`, `cancels_before_headers_and_mid_body_and_keeps_other_stream_live`, `terminal_before_stop_needs_clean_eof_for_completion`, and `unpolled_and_dropped_reads_resume_the_same_http_exchange` in [Ollama tests](../../../src/connector/ollama/tests.rs). |
| Endpoint normalization and per-origin limits | `normalizes_ollama_scope_and_origin` and `rejects_invalid_ollama_endpoints_and_unsafe_credential_hosts` in [profile.rs](../../../src/profile.rs) and `admits_bounded_work_per_profile_and_origin` in [runtime tests](../../../src/runtime/tests.rs) |
| Proxies, redirects, and no duplicate POST | `ignores_environment_proxies`, `maps_chat_status_without_exposing_or_waiting_for_unneeded_error_bodies`, and the reused-connection case in `distinguishes_unreachable_interrupted_and_terminal_free_chat` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Credential scope, lookup, rotation, timeout, and redaction | `resolves_a_fresh_sensitive_credential_per_operation_or_check`, `fails_missing_or_invalid_credentials_before_using_the_network`, `checks_loopback_before_resolution_and_skips_lookup_without_a_reference`, `drops_inflight_credential_lookups_on_cancel_and_timeout`, `reports_401_and_403_with_a_resolved_credential`, and `redacts_ollama_secrets_inputs_and_outputs` in [Ollama tests](../../../src/connector/ollama/tests.rs) |
| Readiness and capability gates | `version_failure_short_circuits_chat_and_readiness`, `reports_model_readiness_without_chat_with_bounded_metadata`, `rejects_optional_capabilities_and_native_sessions_without_chat`, and `handles_client_construction_failure_without_dispatch` in [Ollama tests](../../../src/connector/ollama/tests.rs) |

## P1-M5 cases

| Coverage | Evidence |
|---|---|
| macOS `EPERM` before reap and genuine permission errors | `shutdown_reaps_an_exited_child` and `preserves_group_permission_errors` in the [transport tests](../../../src/transport/tests.rs) |
| Pipe cleanup after an unreaped normal exit or crash, a forced stop, and a dropped pipe. The fixture has helpers in two process groups that ignore stdin closure. | `cleanup_stops_helpers` and `drop_stops_known_helpers` in the [transport tests](../../../src/transport/tests.rs) |
| Surviving or unverifiable helpers, stale process identities, and the public cleanup diagnostic | `reports_unstoppable_helpers` in the [transport tests](../../../src/transport/tests.rs) and `reports_cleanup_failure_independently_of_terminal_integrity` in the [runtime tests](../../../src/runtime/tests.rs) |
| Bounded pipe reads and writes | [Transport tests](../../../src/transport/tests.rs) |
| Bounded readiness probes and cleanup of a helper in another group after the probe leader exits | `bounds_readiness_and_distinguishes_invalid_auth_output` in the [Claude tests](../../../src/connector/claude/tests.rs) and `dropping_a_probe_stops_an_observed_helper_after_its_parent_exits` in the [transport tests](../../../src/transport/tests.rs) |
| CLI profile resolution, tool version eligibility, and login directory overlap | [Profile tests](../../../src/profile.rs) |
| Joined CLI request validation, event redaction, denial continuation, violation finalization, and progress deadlines | [Runtime tests](../../../src/runtime/tests.rs) and [event delivery tests](../../../src/operation.rs) |
| Claude built-in launch, request bytes, readiness, capability gates, spawn and post-dispatch failures, text deduplication, terminal correlation, and tool rejection | [Claude scripted tests](../../../src/connector/claude/tests.rs) and sanitized frames under `tests/fixtures/cli/claude/` |
| Claude cancellation races, a stalled CLI exit, invalid trailing events, and tool attempts versus confirmed denials and ambiguous error results | [Claude scripted tests](../../../src/connector/claude/tests.rs) and the [unavailable-tool frame](../../../tests/fixtures/cli/claude/unavailable-tool.ndjson) |
| Claude tool version admission, interleaved calls, denial deduplication, violation reconciliation, redaction, and cancellation during a call | [Claude scripted tests](../../../src/connector/claude/tests.rs) and [synthetic tool records](../../../tests/fixtures/cli/claude/scripted-tool-results.ndjson). Use `cargo test --lib connector::claude::tests`. |
| Qwen stock ACP launch, initialization-only readiness, malformed handshakes, permission requests, text filtering, terminal correlation, and cancellation | [Qwen scripted tests](../../../src/connector/qwen/tests.rs) and [sanitized startup frames](../../../tests/fixtures/cli/qwen/startup.ndjson) |

The Claude terminal table combines sanitized observed frames and synthetic test frames. The Qwen successful session shape in the fake peer comes from the installed handler. Its failed startup fixture preserves the observed error controls and omits authentication method data. The opt-in Claude tests use the registered connector. The opt-in Qwen tests use the built-in connector.

## P1-M11 Qwen profile and exchange

- In [`src/profile.rs`](../../../src/profile.rs), `qwen_requires_an_empty_tool_allowlist` covers an empty set, a read tool, a command tool, and an unknown name.
- The [Qwen scripted tests](../../../src/connector/qwen/tests.rs) verify initialization-only readiness, rejection of nonempty `allowed_tools` sets and leading slash commands before spawn, version fallback, and rejection of invalid startup IDs, models, or approval modes before dispatch. They check exactly-once dispatch after a partial write, text split across UTF-8 byte boundaries, and matching terminal and cancellation responses. They cover unqualified capabilities and process-group cleanup. Client permission requests are declined even when the peer offers only approval. Ordinary CLI-managed tool events and unknown updates leave the exchange running.
- The same tests cover early startup and turn records, including a frame split across the prompt write. They verify that a cancellation response already read before the cancel write cannot confirm it, and that a peer request with an invalid ID contributes no assistant text.

## P1-M6 cases

| Coverage | Evidence |
|---|---|
| Profile normalization, roles, process keys, and model catalog ownership | `validates_codex_filesystem`, `scopes_workers_to_process_settings`, and `rejects_unsupported_codex_roles` in the [Codex scripted tests](../../../src/connector/codex/tests.rs) and `selects_one_model_and_owns_its_restricted_catalog` in the [catalog tests](../../../src/connector/codex/catalog.rs) |
| Large prompts and simultaneous output, framing resets, CRLF wire counts, response IDs, and split records | [Codex scripted tests](../../../src/connector/codex/tests.rs) and [transport tests](../../../src/transport/tests.rs) |
| First poll, early notifications, cumulative usage, terminal outcomes, and cancellation | [Codex scripted tests](../../../src/connector/codex/tests.rs) |
| Thread policy checks, tool request denial, idle retirement, reuse, and readiness | [Codex scripted tests](../../../src/connector/codex/tests.rs) |
| Readiness retires invalid RPC streams, preparation rejects disallowed tool activity, and transport loss is retried only when kept events show no applicable policy violation | `codex_readiness_retires_an_invalid_rpc_stream`, `policy_rejects_unconfirmed_threads`, `codex_does_not_retry_transport_loss_after_observing_a_policy_violation`, and `codex_retries_once_if_a_reused_worker_loses_transport_before_thread` in the [Codex scripted tests](../../../src/connector/codex/tests.rs) |

## P1-M7 cases

- [Runtime fixtures](../../../src/runtime/tests.rs) verify client-bound handles, serialized aliases, authoritative structured output, rejection of external schema retrieval, optional readiness checks subject to admission capacity, ambiguous evidence, and evidence changes while a request is queued.
- [Codex scripted peers](../../../src/connector/codex/tests.rs) verify structured results when provisional text differs, ordered image encoding, WebP data URLs, and exact frame bounds, retained first-send cancellation and rejection, native ID preservation after ambiguous dispatch, compaction marker and turn correlation, and model reroutes during optional work.
- [Ollama fixtures](../../../src/connector/ollama/tests.rs) verify the trailing-PNG input shape, the encoded request body limit, and rejection of a model mismatch during an image response. [Media fixtures](../../../src/media.rs) check PNG container boundaries.
- The standard offline gate exercises the existing one-shot, stream, cancellation, process cleanup, and tool policy regressions. The separate [live evidence](optional-capabilities.md) records the enabled scopes.

## P1-M13 cases

| Coverage | Evidence |
|---|---|
| Implicit and explicit Codex homes remain distinct scopes even when they identify the same path | `distinguishes_implicit_codex_home_from_explicit_default` in [profile tests](../../../src/profile.rs) |
| Profile and request validation precede connector lookup and admission | `validates_profile_and_request_before_connector_lookup` in [runtime tests](../../../src/runtime/tests.rs) |
| Exact and over-limit request sizes count CLI separators and schema bytes | `request_byte_boundaries_include_cli_separators_and_schema` in [runtime tests](../../../src/runtime/tests.rs) |
| Final Codex home handling overrides caller and connector overlays in both launch paths | `codex_home_overrides_launch_environment_for_pipe_and_probe` in [transport tests](../../../src/transport/tests.rs) |
| Built-in registry extension exercised from the public client | [Echo one-shot and streaming tests](../../../src/connector/echo/mod.rs) |

### oMLX Chat Completions

The loopback fixtures exercise the built-in connector through the public client. They cover credentialed discovery and inspection, rejected endpoints, proxy and redirect suppression, model and version checks before chat, tools-off framing, SSE fragmentation and reconciliation, request and record limits, secret redaction, and disconnect cancellation. Image fixtures send PNG, JPEG, WebP, and AV1 HEIF as data URLs on the qualified version and model. Another version, catalog type, layout, or container, or an encoded body over the request limit, produces no chat request. [HEIF container checks](../../../src/media.rs)

Readiness fixtures exercise a stalled health route, an unavailable inference credential, and an empty version. Stream fixtures verify that trailing data or a response left open after `[DONE]` keeps the outcome uncertain. Record and wire limits count raw CRLF bytes in SSE events. Schema fixtures check the `response_format` body and validate the reply. A split valid object returns `structured`, and plain text or schema-breaking JSON returns `SchemaInvalid`. An unqualified model or version, or an image with a schema, is refused before chat. Control fixtures check the fixed 1 MiB reply limit against smaller and larger profile limits, and the reported cause of refused connections, HTTP errors, and malformed replies. Generation fixtures check that each generation setting is sent only when set, that a thinking budget is left out when thinking is off, and that invalid values are rejected before any request. Warm-up fixtures check the encoded load URL, the reply shape, HTTP failures, a load longer than startup, and cancellation. [oMLX fixtures](../../../src/connector/omlx/tests.rs)

### oMLX WAV transcription

The file cases in `src/connector/omlx/tests/live.rs` exercise RIFF validation, admission, encoded limits, authenticated upload, cancellation, HTTP failures, split UTF-8, transcript consistency, usage and event overflow. [Verification](../../phase-6/milestone-04-omlx-file-transcription-overview.md#verification)

Prompt cases cover exact Unicode multipart text, omission, debug redaction, encoded size boundaries, and rejection before upload for bad inputs or unqualified deployments. [P6-M5 verification](../../phase-6/milestone-05-transcription-context-overview.md#completion-checklist)

### oMLX live transcription

The fixtures check start message size, fresh client masks, ping and pong payload accounting, and the capacity of queued sample vectors. [Supervisor tests](../../../src/runtime/supervisor.rs) distinguish the WebSocket transport from HTTP in operation traces.

A loopback WebSocket peer exercises `Client::transcribe_live`. The fixtures cover the start message, text before the recording ends, pings while loading, silent, and finishing, failures before and after the connection, refused upgrades, and a dropped input. One test blocks the client's writes, drops the read future repeatedly, and checks that 400 chunks arrive once and in order. The peer also pings during that block. Another test captures the WebSocket library's trace logs and checks that they don't contain the key. [Fixtures](../../../src/connector/omlx/tests/live.rs) · [Runtime tests](../../../src/runtime/tests/live.rs)

### Local Ollama images

The local Ollama fixtures verify literal loopback address validation, separate warm-up and caption requests, exact JPEG, PNG, and WebP bytes on both digests and the reference profile, generation settings, format-specific digest checks, typed HTTP and terminal failures, and cumulative non-streaming reply limits. [Ollama tests](../../../src/connector/ollama/tests.rs) · [WebP framing tests](../../../src/media.rs)

## P6-M4 review cases

- [Profile validation](../../../src/profile.rs), [image parsing](../../../src/media.rs) and [Codex catalog parsing](../../../src/connector/codex/catalog.rs) reject unrepresentable CLI settings, inconsistent HEIF item tables and malformed model catalogs.
- [Runtime tests](../../../src/runtime/tests.rs) check the serialized UTF-8 size of structured results. [Codex](../../../src/connector/codex/tests.rs) and [Qwen ACP](../../../src/connector/qwen/tests.rs) check line-feed accounting and buffered records after completion.
- [Claude](../../../src/connector/claude/tests.rs), [Qwen headless](../../../src/connector/qwen/headless/tests.rs) and Codex exercise responses before a complete request write. Other cases cover Claude cancellation, conflicting Qwen schema results and [oMLX response headers](../../../src/connector/omlx/tests/live.rs).
- [Ollama tests](../../../src/connector/ollama/tests.rs) check unexpected tool calls on both chat routes, the local reply size limit and retention of text and usage after a length stop.
- The [Qwen builder tests](../../../scripts/test-build-qwen-literal.py) use a synthetic distribution to check ordinary builds and symlinks at the bundle, launcher directory and build record.

## Model discovery cases

| Connector | Offline evidence |
|---|---|
| Claude Code | `claude_lists_models_from_initialize_without_a_prompt` in [Claude tests](../../../src/connector/claude/tests.rs). |
| Codex | `codex_lists_models_without_the_catalog_or_a_turn` in [Codex tests](../../../src/connector/codex/tests.rs). |
| Qwen Code | `lists_available_models_from_a_new_session_without_a_prompt` and `headless_qwen_cannot_list_models` in [Qwen tests](../../../src/connector/qwen/tests.rs). |
| Ollama | `lists_tagged_models_without_reasoning_levels` and `model_list_fails_on_an_error_status` in [Ollama tests](../../../src/connector/ollama/tests.rs). |

## P2-M2 model selection cases

| Coverage | Evidence |
|---|---|
| Qualified override under an unqualified default, and the reverse rejected without a turn | `codex_png_uses_selected_model_and_never_borrows_schema_evidence` and `codex_schema_validates_the_completed_item_independently_of_streamed_text` in [Codex tests](../../../src/connector/codex/tests.rs), `schema_admission_is_scoped_and_final_output_is_validated` in [Claude tests](../../../src/connector/claude/tests.rs), `schema_requires_the_correlated_result_and_local_validation` in [Qwen headless tests](../../../src/connector/qwen/headless/tests.rs) and `qualifies_selected_png_model_and_rechecks_the_endpoint` in [Ollama loopback tests](../../../src/connector/ollama/tests.rs). |
| Shared admission, ordered parts, ambiguous or expired rows, changed queued observation, model and provider validation | `optional_preflight_respects_admission_capacity`, `optional_evidence_requires_an_exact_unambiguous_mode_and_feature_set`, `rechecks_optional_evidence_after_waiting_in_queue` and `rejects_invalid_model_choices_and_wrong_provider_settings_before_preflight` in [runtime tests](../../../src/runtime/tests.rs). This matcher test uses synthetic evidence. |
| Post-dispatch model mismatch | `codex_optional_mode_remembers_a_scoped_model_reroute` in [Codex tests](../../../src/connector/codex/tests.rs) retains the actual model and provider terminal and rejects a successful qualified result. The interrupted case retains the last reroute and stays uncertain. The Claude and Qwen schema fixtures above check assistant model changes and missing terminals. `ollama_image_output_requires_a_consistent_reported_model` checks conflicting stream and terminal identities. |
| Image probe integrity | `qualifies_selected_png_model_and_rechecks_the_endpoint` and `local_jpeg_rejects_contradictory_model_probes` in [Ollama tests](../../../src/connector/ollama/tests.rs) withhold chat after incomplete, changed or contradictory metadata. |
| Wire boundaries and typed options | `codex_preserves_inline_image_order_and_enforces_the_encoded_limit` and the four Codex effort values in [Codex tests](../../../src/connector/codex/tests.rs), `projects_each_claude_effort_and_keeps_omission` in [Claude tests](../../../src/connector/claude/tests.rs), `acp_bounds_the_encoded_prompt_before_dispatch` in [Qwen ACP tests](../../../src/connector/qwen/tests.rs), and `sends_history_options_and_streams_with_or_without_a_reader`, `validates_ollama_image_layout_and_encoded_body` and `local_warmup_and_jpeg_are_non_streaming_and_preserve_settings` in [Ollama tests](../../../src/connector/ollama/tests.rs). |
| Original default and pinned model through clone resume, compaction and clear | `session_resume_keeps_selected_model_and_original_default` in [runtime tests](../../../src/runtime/tests.rs) plus the [retained Codex live fixture](../../../src/runtime/tests/optional_live.rs). |
| Redaction and credential lookups | `redacts_private_diagnostic_fields` in [runtime tests](../../../src/runtime/tests.rs), `codex_diagnostics_are_private` in [Codex tests](../../../src/connector/codex/tests.rs), and `redacts_ollama_secrets_inputs_and_outputs` and `resolves_a_fresh_sensitive_credential_per_operation_or_check` in [Ollama tests](../../../src/connector/ollama/tests.rs). |

## P2-M3 capability inspection cases

| Coverage | Evidence |
|---|---|
| Fixed restrictions with the provider offline, compared with submission, with no content delivered on a refusal | `connector_and_policy_limits_hold_while_the_provider_is_offline` and `unrepresentable_shapes_return_the_submission_error` in [inspection tests](../../../src/runtime/tests/inspect.rs). |
| Exact rows, ambiguity, expiry, a failed combination, unchanged single-capability summaries and retained compaction | `lookup_uses_exact_current_evidence_and_keeps_summaries` in [inspection tests](../../../src/runtime/tests/inspect.rs). |
| Local access and history for six profiles, no process start, and redacted debug output | `access_is_local_and_reports_hide_private_values` in [inspection tests](../../../src/runtime/tests/inspect.rs). |
| Codex declarations, combinations, tool versions and a missing catalog entry | `codex_inspection_agrees_with_submission`, `codex_missing_catalog_entry_is_a_model_failure` and the existing readiness timeout and drop cases, which share the code, in [Codex tests](../../../src/connector/codex/tests.rs). |
| Claude effort levels, schema scope and no managed metadata launch | `claude_inspection_reads_levels_and_skips_managed_launches` in [inspection tests](../../../src/runtime/tests/inspect.rs). |
| Qwen ACP model, mode, ambiguous provider, stalled session and cleanup. Headless build | `qwen_inspection_checks_the_session_and_sends_no_prompt` and `headless_text_needs_the_literal_build` in [inspection tests](../../../src/runtime/tests/inspect.rs). |
| Ollama digest, stalled or malformed metadata, one credential lookup and rejected login | `local_image_support_follows_the_observed_digest`, `inspection_keeps_the_version_when_model_metadata_fails` and `credentialed_inspection_resolves_once_and_reports_rejection` in [Ollama tests](../../../src/connector/ollama/tests.rs). |
| Private draft, public lookup and reviewed edit | [Consumer example](../../../tests/private_draft.rs), plus `codex_search_receives_only_the_public_topic` in [Codex tests](../../../src/connector/codex/tests.rs). |
