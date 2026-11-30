# Offline fixture and acceptance inventory

Status: Active

This inventory records available protocol and runtime precedent and names the deterministic cases for P1-M3. Use synthetic content and replace IDs with stable placeholders when creating fixtures.

## Existing evidence

- [P1-M1 local checks](../milestone-01-research-findings.md#evidence-and-p1-m2-verification) record Qwen ACP initialization and rejection without a configured model profile, and Codex App Server initialization, ephemeral thread creation, and the generated protocol schema.
- [Local CLI runtime observations](../../research/cli-connector-runtime-research.md#evidence-and-verification) describe Codex thread isolation during offline load and unsubscribe checks.
- A disposable copy of GU's `agent-connectors` crate at revision `02d5a9f` passed `cargo test --offline` on the reference Mac (11 unit, 5 consumer, and 18 process tests). The tests exercised the recorded Qwen headless, Claude print, and Codex exec streams, additive events, missing terminal results, sanitization, bounded wire and result bytes, an allowlisted environment, local interruption, and process-group cleanup. See the [P1-M1 prior-art inventory](../milestone-01-research-findings.md#prior-art).
- A disposable decoder replayed 15 frames from the [live Ollama stream](ollama.md) in one-byte chunks. The complete replay preserved text order and terminal `stop`. The probe also preserved an injected multibyte delta with an additive field, rejected a duplicate terminal, detected a missing terminal, and classified an error after provisional text as a provider error.
- A disposable scheduling prototype exercised count and byte overflow separately. Adjacent text coalesced in order. At either limit, the other session completed before the overflowing operation resolved. Repeated reads of the final outcome retained the overflow diagnostic.
- The BU `buddi-ollama` wire tests cover success and malformed responses, explicit terminal validation, and structured content. See the [Ollama record](ollama.md#prior-art).

These probes cover prior adapters, selected framing, and the proposed scheduling behavior. P1-M3 will exercise the Rust supervisor, including provisional queue overflow and profile-bound session isolation.

## P1-M3 cases

| Fixture | Acceptance test | Expected outcome |
|---|---|---|
| `split-utf8-record` | `decodes_records_across_reads` | Splitting within a multibyte character, record, or delimiter still yields ordered events. Exercise each selected wire framing. |
| `additive-event` | `tolerates_additive_fields_and_events` | Unknown fields and notifications leave correlation and the known terminal outcome intact. |
| `handshake-only`, `model-override-outside-scope` | `keeps_readiness_and_capability_evidence_scoped` | A handshake can verify compatibility while inference is unknown. A model override outside verified optional-capability scope fails before turn dispatch. |
| `missing-terminal`, `duplicate-terminal`, `wrong-turn-id` | `requires_one_correlated_terminal` | EOF after acceptance leaves provider state uncertain. Conflicting records and terminals for another turn cannot establish success. |
| `post-acceptance-error` | `preserves_failure_after_partial_output` | An error after text or HTTP success becomes a failed final outcome. |
| `schema-invalid` | `validates_structured_results_locally` | Locally invalid output produces a failed final outcome while preserving the observed provider terminal. |
| `queue-count-overflow`, `queue-byte-overflow` | `preserves_final_result_after_overflow` | Coalesce only adjacent text and preserve order. Overflow ends provisional delivery. The provider can still complete within wire and time limits, the final outcome carries the overflow diagnostic, and an independent session can finish. |
| `reader-dropped` | `detaches_provisional_delivery` | Taking a second stream fails. A dropped reader leaves cancellation available and repeated result calls return the same outcome. |
| `cancel-while-queued` | `cancels_before_dispatch` | Cancellation before admission produces a terminal cancellation without provider work. |
| `cancel-ack-then-terminal`, `completion-wins-cancel-race` | `reconciles_cancel_with_terminal` | Acknowledgement alone leaves the operation pending. A correlated interruption confirms cancellation. A correlated completion that wins the race is retained. |
| `abort-without-terminal` | `reports_uncertain_after_local_abort` | Stopping delivery and reaping the worker leaves the accepted provider state uncertain without a qualifying terminal. |
| `rate-limit-with-retry-delay` | `surfaces_rate_limit_without_retry` | A terminal rate-limit failure with or without a provider delay hint returns promptly without a second dispatch. |
| `resume-scope-mismatch` | `rejects_cross_scope_resume_before_dispatch` | Wrong provider, transport, profile revision, or workspace prevents resume before provider work. |
| `same-native-session` | `serializes_mutations_across_local_handles` | Two local handles for the same native session and resolved scope share the one-active-mutation limit. |
| `codex-home-child-env` | `uses_profile_codex_home_for_probe_and_worker` | Fake Codex peers launched concurrently observe their own canonical home, including a path with spaces, while a profile using defaults sees no inherited `CODEX_HOME`. |
| `codex-home-invalid` | `rejects_invalid_codex_home_before_spawn` | Relative, missing, inaccessible, and non-directory paths return local configuration failures without a child launch. |
| `codex-home-scope` | `scopes_codex_reuse_to_resolved_home` | Changing the resolved home with a reused revision cannot reuse readiness evidence, a worker, or a native handle. An explicit revision change refreshes readiness and worker selection at the same path. |
| `cleanup-timeout` | `bounds_supervised_cleanup` | A child that ignores graceful shutdown triggers bounded escalation, reap, and a cleanup report. |
| `diagnostic-sentinels` | `redacts_private_diagnostic_fields` | Captured diagnostics omit synthetic prompt, output, secret, account, and private path markers on success and failure. |
| `profile-tool-denial` | `denies_unauthorized_tool_requests` | Requests outside the profile policy or with unknown approval methods cannot receive an implicit allow. |
