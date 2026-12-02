# P1-M8 — Release qualification architecture plan

Status: Active

Verify the public Rust API from one clean 1.0.0 candidate. Use offline fixtures for deterministic failures and opt-in live checks for behavior that depends on the reference installation.

## Candidate and evidence

Use the [reference platform](../product-scope.md#decided--ask-before-changing). Record the full Git revision, host and architecture, Rust and Cargo versions, and the SHA-256 of the final `alt-ai-1.0.0.crate`. Run the source checks and live suites from that revision. Run the package and consumer checks against the exact archive recorded in the handoff.

For each matrix row, record the operation mode, evidence date, executed command or prior evidence link, result, and sanitized observations. Record the CLI version and protocol, or the Ollama server version and endpoint class, plus the requested and observed effective model, profile revision and policy, workspace scope, retention settings, and relevant helper or administrator policy. Use `pass`, `fail`, `blocked`, `disabled`, or `unsupported` as applicable. Mark whether evidence was run on the candidate or carried forward. Keep raw transcripts, local account paths, and credential values out of the published record.

Before live dispatch, confirm the authorized endpoint, account and profile, synthetic inputs, attempt ceiling, and any managed-hook or filesystem helper approval for this campaign. Count probes, failed attempts, and reruns toward the applicable budget. Codex integration tests use the external turn ledger described in their evidence. Count its optional-capability tests and standalone probes against the same authorized budget even when their harness does not write to that ledger. Honor the [live-test model guidance](../contribution-guide.md#live-tests) and record any qualified model substitution.

## Required live baseline

On each connector, call `Client::check` and assert the documented readiness stages, including stages that legitimately remain unknown. Run one request without taking its stream. For a second request, verify incremental text delivery and compare the drained text to the final outcome. Check final status, provider terminal evidence, and provenance including `Outcome::connector`, profile revision, and model observations. Use a separate request with observable in-flight progress for cancellation. A completion that wins the race is valid behavior and leaves the cancellation case to be repeated within budget.

| Connector | Reference baseline | Cancellation and cleanup evidence |
|---|---|---|
| Qwen Code | Stock ACP over stdio with Qwen's default tool policy and an empty alt-ai allowlist | The original prompt response confirms the stop reason. Confirm process-group exit. |
| Claude Code | Print-mode stream JSON with the default tools-off profile | Reconcile the terminal result and process exit. Confirm local cleanup. |
| Codex | App Server over stdio, tools off, with ephemeral one-shot threads | Match the terminal to the interrupted thread and turn. Verify isolation and worker reuse or retirement under the lifecycle contract. |
| Ollama | Native HTTP chat on the reference endpoint with `qwen3.6:35b-a3b` | Verify local HTTP abort and independent request progress. Expect an uncertain provider outcome when no server terminal is observed. |

Use the [public outcome and connector terminal contracts](../architecture.md#outcomes-and-provenance) for the assertions. Where a live harness lacks a required observation, add a targeted assertion or a bounded companion check.

## Scoped tools and optional capabilities

| Profile or mode | Acceptance evidence |
|---|---|
| Qwen stock ACP | Verify stock launch and permission posture against the qualified route. The CLI owns built-in tool selection and permissions. Reject nonempty alt-ai allowlists before launch. [Qwen qualification](evidence/qwen-code.md#qwen-code-0284-requalification). |
| Claude managed tools and prompt commands | Verify each exposed opt-in scope from P1-M14 separately from the tools-off baseline. Match the executable, model, administrator policy, configuration sources, and isolation flags. Use the handoff's tool, hook, prompt-command, and cleanup cases. [P1-M14 verification](milestone-14-claude-managed-tools-architecture.md#verification). |
| Codex cached search and read-only filesystem MCP | Verify the approved policy for each enabled combination. Link positive, negative, and boundary evidence for search, file reads, and scoped resource reads, plus helper cleanup where applicable. [Codex qualification](evidence/codex.md#p1-m6-connector-qualification). |
| Codex one-shot schema and PNG | Verify each mode with tools off. Check schema enforcement and local validation separately, and verify that image results reflect the synthetic inputs and their order. [P1-M7 scope](evidence/optional-capabilities.md#qualified-scope). |
| Codex retained text and compaction | Verify explicit retention, same-client handle scope, new-process resume, confirmed compaction, clear, and cancellation. [P1-M7 scope](evidence/optional-capabilities.md#qualified-scope). |
| Ollama PNG | Verify the qualified single text-then-PNG message against the reference endpoint and model. [P1-M7 scope](evidence/optional-capabilities.md#qualified-scope). |

Run the four baseline rows on the candidate. Carry forward optional-mode or tool-limit evidence only after checking that the candidate preserves the qualified behavior and that the observed version, model, transport, effective policy, scope, and feature combination still match. Rerun affected rows after any mismatch or qualification-relevant change. The approved same-major exception applies only to proven Codex tool limits. Check that unsupported or unverified required features fail before dispatch, including out-of-scope model overrides and unverified feature combinations. A required baseline or advertised mode without applicable passing evidence blocks release qualification.

### Live commands

List compiled matches with `cargo test --locked -- --ignored --list` before dispatch. Choose a named test or confirm the full filtered set and its budget. Add `--locked -- --ignored --test-threads=1` to the selected Cargo command. Some ignored entries are offline subprocess helpers used by the standard suite.

| Scope | Cargo selector | Setup and evidence |
|---|---|---|
| Claude tools-off text, stream, cancellation, and policy | `cargo test --lib connector::claude::tests::claude_text_` | Set `ALT_AI_LIVE_CLAUDE` and `ALT_AI_LIVE_CLAUDE_MODEL`. [Claude evidence](evidence/claude-code.md#p1-m5-public-connector-qualification). |
| Claude opt-ins | `cargo test --lib connector::claude::tests::claude_managed_tools_live` and `cargo test --lib connector::claude::tests::claude_prompt_commands_live` | Use the tools-off baseline's executable and model, plus the qualified managed policy. [P1-M14 handoff](milestone-14-claude-managed-tools-overview.md#release-handoff). |
| Qwen text, stream, and cancellation | `cargo test --lib connector::qwen::tests::qwen_text_` | Set `ALT_AI_LIVE_QWEN` and `ALT_AI_LIVE_QWEN_MODEL`. [Qwen evidence](evidence/qwen-code.md#qwen-code-0284-requalification). |
| Codex baseline | `cargo test --test codex_live live_text_stream_and_cancel` | Use the selected Codex home and model, with the campaign ledger and limit. [Campaign commands](evidence/codex.md#campaign-commands). |
| Codex policy and lifecycle | `cargo test --test codex_live <name>` | Select applicable cases from `live_tool_policy`, `live_filesystem_boundary`, `live_combined_tool_policy`, `live_reuse_isolation`, and `live_process_cleanup`. Set the pinned filesystem helper where required. The separate `live_reuse_timing` benchmark reserves 60 turns and requires budget for that run. [Codex evidence](evidence/codex.md#live-reruns). |
| Codex optional modes | `cargo test --lib runtime::tests::optional_live::<name>` | Select `codex_schema_live`, `codex_images_live`, or `codex_retained_live`. [Capability setup](evidence/optional-capabilities.md#release-handoff). |
| Ollama baseline and PNG | `cargo test --test ollama_live reference_ollama_connector` and `cargo test --lib runtime::tests::optional_live::ollama_images_live` | Use the reference loopback endpoint and model. The separate `reference_ollama_additional_checks` case covers a direct warm-up, default thinking, prediction limits, and a missing model. [Ollama evidence](evidence/ollama.md). |

## Offline acceptance and observability

Start with the [fixture inventory](evidence/offline-fixtures.md). Map each release requirement to a test and add targeted cases for gaps.

- Exercise profile validation and pre-dispatch admission, capability scope and model overrides, credential and workspace isolation, cutoffs for bounded output and streams, and typed failures. Cover missing or mismatched terminals, cancellation before and after dispatch, bounded cleanup, and healthy follow-up work after a failed or cancelled operation.
- Use controlled time or synchronized fake peers for queue cancellation, a long wait before first text, failure without text, and a provider rate limit with a delay hint. Check that queue cancellation prevents dispatch, protocol and text timings describe distinct observations, missing observations are absent, and rate limits return promptly with a single dispatch.
- Audit [`Timings`](../../src/api/outcome.rs) and the [supervisor's finalization trace](../../src/runtime/supervisor.rs) against the [1.0.0 timing requirements](../research/connector-operational-research.md#performance-metrics-and-delay-logging). The current summary has an operation ID and aggregate timings. Instrument common boundaries in the runtime and connector-specific observations in the adapters. Measure dispatch to the correlated terminal, terminal to validation and publication, and the stop and cleanup intervals where observed. Correlate stage records with operation and attempt IDs. A queued cancellation has no dispatch, and a Codex worker replacement during preparation is a local startup observation. Use a monotonic clock, label stable duration units, measure total directly, and report elapsed time and last known stage when a wait's cause is unknown.
- Review a sanitized live timing and outcome record per connector. Verify that the records distinguish library and provider measurements and exclude prompts, output, credentials, and raw provider errors. Use synthetic sentinel values in offline log tests.

## Package verification and GU handoff

1. Set `version = "1.0.0"` in [Cargo.toml](../../Cargo.toml), synchronize the lockfile, and preserve `publish = false`. Reconcile the resolved dependencies and license evidence under the [repository approval rules](../../AGENTS.md#dependencies). Review the shipped documentation against the intended candidate matrix before freezing the revision.
2. From a clean candidate revision, run the [standard Cargo gate](../contribution-guide.md#required-validation) and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps`. Use an environment that permits local loopback fixtures for the offline tests. Run `cargo package --locked --list`, then `cargo package --locked` with verification enabled. Inspect the actual archive for the manifest, lockfile, source, license, README, linked setup docs, tests, and fixture files. Check the archived version and VCS revision metadata and exclude local state and credentials. Record the artifact SHA-256.
3. Extract the archive into a fresh directory outside the checkout. Run `cargo test --locked` from the extracted package without provider access. In a separate Cargo project, declare a path dependency on the extracted package, compile the documented public setup examples, and verify readiness, streaming, and final-result reconciliation against a local fake peer. Keep the smoke project outside the artifact.
4. Review the README, public rustdoc, user and troubleshooting guides, architecture, and evidence index against the candidate matrix. In the [evidence index](evidence/README.md), link the artifact and sanitized qualification record. Capture the tested revision and digest in the handoff record outside the frozen artifact. If shipped files change, rebuild from a new clean revision, repeat the standard and package gates, and repeat affected live rows. Leave blocked completion items unchecked and record the command or evidence needed to clear each blocker.
5. Give P1-M9 the immutable revision and artifact reference with digest, supported profile/model and capability matrix, setup and public API examples, and known limits on cancellation, tool policy, and retention. [Phase 1 milestone order](phase-1.md#milestones).
