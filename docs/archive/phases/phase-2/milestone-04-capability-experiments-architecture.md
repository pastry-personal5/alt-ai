# P2-M4 architecture — Capability experiments

Status: Done

Test one combined Codex workflow, two retention candidates and ways to reduce waiting. The [overview](milestone-04-capability-experiments-overview.md) gives the sequence, dispositions and completion criteria.

## 1. Qualify one combined workflow

Start from the [separate Codex scopes](../../../phase-1/evidence/optional-capabilities.md#qualified-scope). Limit the candidate to one ephemeral tools-off turn, restricted catalog, one user message with one text part then one PNG, and JSON Schema output. Pin the model, observed version and tested effort. Do not infer a maximum image count from a successful example.

1. **Before promotion**, reproduce the combined rejection with both individual capabilities verified. Confirm that preparation and Codex dispatch both use the [P2-M2 matcher](milestone-02-model-selection-architecture.md#2-match-the-whole-request). Test both feature permutations and a reversed part order.
2. **Script the exchange.** Inspect a single [`turn/start`](../../../../src/connector/codex/mod.rs) for decoded bytes, part order, `outputSchema`, model, effort and effective tool policy across launch and turn. Cover truncated images, wrong MIME, encoded overflow, rerouting, mismatched terminal, invalid final object and provisional JSON without completion.
3. **Run the [opt-in public-client suite](../../../../src/runtime/tests/optional_live.rs)** with the candidate enabled only in that test. Keep prompt and schema fixed. Swap a red circle for two blue squares with no answers in text, metadata or schema. For each image, drain the event stream on one run and await only the result on another. Require the selected effective model, matching completed terminal, locally valid final object and exact color, shape and count on all four runs.
4. **Promote only the proven combination.** Repeat the separate PNG and schema controls. A failed control invalidates the comparison. A reproducible combined failure keeps that case disabled. After success add the exact row to the normal qualification table and rerun without test-only evidence. JPEG, multi-image schema, retained and tools-enabled combinations remain unqualified.

## 2. Test retention candidates

Follow the [session identity rules](milestone-02-model-selection-architecture.md#3-keep-session-identity) from P2-M2.

Use disposable workspaces, synthetic facts and a separate test-only candidate for each [retention experiment](../../../research/session-retention-and-inference-performance.md#retention-opportunities-by-profile). Nothing in inspection or one-shot execution enables recording.

1. **Qwen ACP.** With both permissions, exercise recording on a dedicated retained launch. Check advertised load and resume paths independently. Verify the exact session, workspace, model, default approval mode and existing launch policy before follow-up content. Bound and discard replayed text, tools and usage. If replay cannot be separated from the new turn, withhold the mode.
2. **Claude Code.** Test the [known pre-input blocker](../../../phase-1/evidence/optional-capabilities.md#disabled-combinations-and-candidates) on an isolated launch against a controlled endpoint. Use an explicit session ID. Missing or conflicting session, model, tool or MCP proof must result in zero new user content. Stop there if the policy cannot be established.
3. **Qualification.** For any candidate that clears these checks, seed two conversations with different random markers. Terminate the original processes, resume each by its handle through a client clone and send only the same recall question. Require exact answers, no cross-session events and no recall after clear. Test cancellation, stale IDs, mismatched policy, concurrent aliases and cleanup. A direct CLI result alone cannot qualify the public client.

## 3. Measure and reduce waiting

Use the [paired comparison protocol](../../../research/session-retention-and-inference-performance.md#how-to-decide) and [existing timings and usage](../../../../src/api/outcome.rs). Collect caller-observed times from before the public call. Count launches, probes, warm-ups and retries, including work outside provider inference. Record any missing counters as unavailable.

| Experiment | Control and candidate | Primary measure and safeguards |
|---|---|---|
| Codex retained follow-up | Compare fresh-process reload with a worker reserved for one retained conversation. Use equivalent histories in independent sessions. | Time to first new visible text. Also measure final answer, launch count, peak memory and exact recall. Verify a fresh-process reload after clean eviction. |
| Ollama loading | Compare cold start with explicit preload and bounded residency on local-only. Keep model, context, generation and batch size fixed. | Time to final answer and full batch duration including warm-up. Verify starting residency for each run and record load time separately. |
| Ollama inference | On an already resident model, change one supported setting such as thinking or prediction limit. Keep the task, required output and history identical. | Valid answers per minute. Report prompt evaluation, generation time and throughput separately. Score truncation and incorrect answers as failures. |

For the Codex prototype, keep the [one-shot pool](../../../../src/connector/codex/pool.rs) isolated. Its worker key does not identify a conversation. Bind each retained worker to its session, scope, model and policy. Bound idle time and count independently of active admission. Recheck identity and policy on checkout. Evict on cancellation, drift, unexpected activity, expiry or capacity pressure. Verify shutdown and cleanup on eviction and client drop. Reuse requires independent safety and performance evidence and remains opt-in. Keep generation changes explicit.

## Acceptance cases

These extend the [P2-M2 cases](milestone-02-model-selection-architecture.md#acceptance-cases).

| Case | Expected result |
|---|---|
| Promoted Codex text then PNG to schema | Verify only the tested shape. Extra images or reversed parts stay `Unknown`. |
| Two sessions, one cancelled, then worker eviction | No duplicate send or cross-session recall. Only new events reach callers. A cleanly evicted session can reload in another process. |
