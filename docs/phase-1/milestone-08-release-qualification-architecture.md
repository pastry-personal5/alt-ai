# P1-M8 — Release qualification architecture plan

Status: Draft

Exercise the packaged Rust API through the same entry points used by applications. Use deterministic tests for contract and failure cases, and use opt-in live checks to verify each supported connector against its actual installation and profile.

## Candidate and compatibility matrix

Qualify the candidate on the [reference platform](../product-scope.md#decided--ask-before-changing). Record its source revision, Rust and Cargo versions, and artifact identifier. For each row, record the observed CLI release and protocol where applicable, or the Ollama server version and endpoint class. Include the effective model, sanitized profile and workspace scope, tool and retention settings, evidence date, result, and terminal or cleanup observations.

| Connector | Required live baseline | Cancellation evidence |
|---|---|---|
| Qwen Code | Stock ACP over stdio with CLI-managed tools | The original prompt response confirms the stop reason. |
| Claude Code | Print-mode stream JSON with the qualified profile | Reconcile the interrupt result with process exit. |
| Codex | App Server over stdio with the qualified startup policy and ephemeral one-shot threads | Correlate the terminal with the interrupted thread and turn. Check worker reuse or retirement against the lifecycle contract. |
| Ollama | Native HTTP chat with `qwen3.6:35b-a3b` | Verify local abort and report uncertainty when provider-side cancellation is unconfirmed. |

For each baseline, call `Client::check`, then submit one request through `Client::run` and await the result without taking the stream. Submit a second request, consume incremental text events, and verify final reconciliation and provenance, including `Outcome::connector`. Use a separate in-flight request for cancellation. Reuse the connector-specific [terminal rules](../architecture.md#connectors-and-transports), existing live harnesses, and authorized synthetic inputs.

Add rows for every enabled tool and optional mode, including supported combinations of native continuation, compaction, structured output, and image input. Link applicable connector evidence and rerun rows affected by candidate changes or evidence mismatches. For Claude Code, verify the default tools-off profile and the qualified opt-in profile separately. Record the effective Claude and administrator policy for the opt-in profile. [P1-M12 handoff](milestone-12-cli-tool-qualification-overview.md#release-handoff) · [P1-M14 verification](milestone-14-claude-managed-tools-architecture.md#verification). Apply the approved same-major rule only to tool-limit evidence. Record failed, blocked, disabled, and unsupported rows explicitly. A blocked required connector, or an enabled capability with missing evidence, blocks qualification. Record provider rate limits and respect the authorized test budget.

Use the candidate's compiled test inventory to select the live suites. Apply the authorization, test budget, and environment in the linked evidence.

| Scope | Candidate selector | Evidence |
|---|---|---|
| Claude Code default text | `cargo test --lib connector::claude::tests::claude_text_ -- --ignored --test-threads=1` | [Claude qualification](evidence/claude-code.md#p1-m5-public-connector-qualification) |
| Qwen Code text and cancellation | `cargo test --lib connector::qwen::tests::qwen_text_ -- --ignored --test-threads=1` | [Qwen qualification](evidence/qwen-code.md#p1-m11-stock-acp-qualification) |
| Codex text, tools and lifecycle | `cargo test --test codex_live <name> -- --ignored --nocapture --test-threads=1` | [Codex live setup](evidence/codex.md) |
| Ollama baseline and PNG input | `cargo test --test ollama_live -- --ignored --test-threads=1 --show-output` and `cargo test --lib optional_live::ollama_images_live -- --ignored` | [Ollama setup](evidence/ollama.md) and [optional capabilities](evidence/optional-capabilities.md) |
| Codex optional capabilities | `cargo test --lib optional_live::codex_ -- --ignored --test-threads=1` | [Optional capabilities](evidence/optional-capabilities.md) |

Use the qualified P1-M14 selector for Claude Code's opt-in profile once recorded in its [handoff](milestone-14-claude-managed-tools-overview.md#completion-checklist).

## Offline contract and metrics

- Review the [fixture inventory](evidence/offline-fixtures.md) against the final public API. Reuse wire replays, fake peers, and public-API cases. Close specific gaps in admission, scoped policy, terminal correlation, cancellation and cleanup, bounded output, and typed failures. Verify that rate limits reach callers without provider-delay scheduling or automatic replay.
- Use the runtime's structured tracing and connector observations to cover the [timing contract](../architecture.md#observability-and-evidence). Correlate operation and attempt records. Measure preparation, local queueing, startup, first protocol event, first user-visible text, turn, finalization, and cleanup where observable. Measure end-to-end duration directly and keep provider-reported measurements separately labeled.
- Use controlled offline waits to verify queue cancellation, a long wait before text, and terminal failure without text. Check that unobserved fields are absent and unexplained waits record the last known stage. Review one sanitized live timing record per connector and verify that prompts, outputs, credentials, and raw provider errors stay out of metrics.

## Package and handoff

1. Set the candidate package version in [Cargo.toml](../../Cargo.toml) and keep the lockfile in sync. Preserve the current private package setting. Review the manifest, README, and Apache-2.0 license and reconcile the existing dependency evidence with the candidate's resolved dependencies. Follow the repository approval rules for any dependency or tooling change.
2. Run the standard gate on the candidate. Use `cargo package --list` to inspect the file set, then `cargo package` with verification enabled. Check that the archive contains the manifest, source, license, README, and fixtures needed by packaged tests. Keep local provider state and credentials out of the archive.
3. Build a separate Cargo project against the unpacked candidate with a path dependency. Compile the documented profile setup and request lifecycle against the public API. Exercise readiness, text streaming, and result handling using a local fake peer. Keep the smoke project outside the package.
4. Save the sanitized results under the [connector evidence index](evidence/README.md). Link the exact candidate to the package, offline gate, live matrix, and timing records. After a corrective change, rerun affected checks and verify the final candidate with the standard gate and package check. If a required check remains blocked, leave its milestone item unchecked and record what prevented qualification.
5. Give P1-M9 the candidate reference, supported profile and model matrix, integration examples, and known limitations. P1-M9 owns GU parity and cutover. [Phase 1 milestone order](phase-1.md#milestones)
