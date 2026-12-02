# P1-M8 — 1.0.0 release qualification

Status: Done

Qualify a single private `alt-ai` 1.0.0 Cargo package on the reference Mac. Give P1-M9 the artifact, the tested connector configurations, and the evidence needed to start GU parity work. See the [architecture plan](milestone-08-release-qualification-architecture.md) for execution and acceptance criteria.

## Prerequisites

- P1-M14 is complete. Take the qualified Claude profile scopes, exact regression commands, and managed-hook authorization conditions from its [release handoff](milestone-14-claude-managed-tools-overview.md#release-handoff).
- Use the [connector support matrix](evidence/README.md), [P1-M7 capability handoff](evidence/optional-capabilities.md#release-handoff), and [P1-M13 API handoff](milestone-13-refactoring-architecture.md#task-9--update-documentation-and-handoffs) to build the candidate matrix. Confirm installed versions, endpoint, model, policy, disposable workspaces, and campaign authorization before any live dispatch.
- The owner authorized up to 16 Claude, 12 Qwen, 40 Codex, and 16 Ollama requests on 2026-12-02, including retries, with synthetic inputs and disposable workspaces. The authorization covers the existing reference logins and Ollama endpoint, Claude's managed hooks, and the pinned Codex filesystem helper. For the 2026-12-03 requalification, the owner first authorized up to 8 Claude, 6 Qwen, 10 Codex, and 8 Ollama requests for tools-off baseline reruns. The owner then removed the attempt ceiling and asked for a full requalification. The campaign ran on the 2026-12-02 terms, with synthetic inputs and disposable workspaces.

## Scope

- Verify readiness, one-shot text, streaming, cancellation, and cleanup through the public Rust API on Qwen Code, Claude Code, Codex, and Ollama. Reconcile each enabled optional capability and tool policy with its qualified scope.
- Verify structured operation timings, observed waits, and outcomes on all four connectors. Address release-blocking gaps within the approved product scope.
- Verify the package from a clean candidate revision and exercise a downstream consumer against the unpacked artifact. Update supported configurations, setup instructions, and known limitations. P1-M9 owns GU parity and cutover. P1-M10 owns BU migration. Registry publication is outside Phase 1 release qualification.

## Sequence

1. Review prerequisite evidence, map the supported profiles and modes to acceptance cases, and identify gaps in observability, offline coverage, or packaging.
2. Close release-blocking gaps and freeze the candidate. Run the standard Cargo gate, verify the package and embedded fixtures, and exercise an independent consumer.
3. Run the opt-in live matrix against the candidate on the reference Mac. Record what ran, which scoped evidence applies, and any failed or blocked rows.
4. Reconcile the matrix with the public docs, readiness, and admission. Any change to shipped contents requires a new artifact and re-verification. Record the qualified candidate and hand it to P1-M9.

## Completion checklist

- [x] P1-M14 is complete. The [candidate record](#candidate-record) identifies the source revision, artifact digest, toolchain, reference host, and campaign authorization.
- [x] All four public connectors pass readiness, one-shot text, streaming, and in-flight cancellation. The [live matrix](#live-matrix) records reconciliation and cleanup.
- [x] Enabled tool policies and optional modes have scoped live evidence. [Offline fixtures](evidence/offline-fixtures.md) verify out-of-scope model overrides and admission of supported combinations, and the [live matrix](#live-matrix) records the exposed Claude opt-ins.
- [x] The offline gate covers failure, resource limits, isolation, lifecycle, rate limits, and timing boundaries. The [timing samples](#timing-samples) cover all four connectors.
- [x] Cargo verifies the private package. The [package and consumer checks](#package-and-consumer-checks) passed from the unpacked artifact.
- [x] The user documentation, rustdoc, architecture, and support matrix reflect the qualified scope. [P1-M9 handoff](#p1-m9-handoff).
- [x] `cargo fmt --all -- --check` passed on the clean candidate.
- [x] `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the clean candidate.
- [x] `cargo test --locked --offline` passed on the clean candidate with 195 tests and 23 ignored cases.

## Candidate record

Requalified on 2026-12-03 on macOS 27.2.1 (26B131), Mac17,7, Apple M5 Max, arm64. Rust was `1.98.0 (88d9e12ae 2026-08-18)` and Cargo was `1.98.0 (797e8a9bc 2026-08-05)`.

| Item | Identifier |
|---|---|
| Clean source revision | `04db35d85b046c7a291967cd723f012f574a16e5` |
| Private archive | [alt-ai-1.0.0.crate](../../target/release-qualification/04db35d85b046c7a291967cd723f012f574a16e5/alt-ai-1.0.0.crate) |
| SHA-256 | `f576ca8d99ab86f1fbf7380102686f89e76df4ee217710afc4a6f3c015caf37c` |
| Source snapshot | [Git bundle](../../target/release-qualification/04db35d85b046c7a291967cd723f012f574a16e5/source.bundle) with complete history and the candidate at `HEAD` |

This candidate supersedes `7eb5c0456fb74502976908d27db5029cc6cff42c`, which was qualified on 2026-12-02 with archive SHA-256 `c3f4696cdb7b694a7fe47187830783606cc47a63ce1cac5aa96bf842ed004bc4`. The new revision adds review fixes only. It removes lint allowances and two unused login-path helpers with their test assertions, rewords one module comment, and corrects documentation links and wording. The release build compiles the same behavior.

The first campaign accounted for 16 Claude invocations, 6 Qwen requests, 33 Codex reservations, and 14 Ollama requests, including probes and failed attempts. The requalification used 9 Claude, 3 Qwen, 27 Codex, and 9 Ollama requests, with no retries or failed attempts. The Codex ledger recorded 17 reservations and no rejections. The 10 Codex optional-mode turns don't write to the ledger. Claude used the existing login and the reference managed policy. Codex used the existing reference home and the pinned filesystem server 2.4.1, whose test lockfile SHA-256 was `b0d562042c5d414392a124c9ac6308bdc4a2a57608e588f39c39c9ccf5ef3b49`, on Node `26.8.1`. Workspaces and all test input were disposable and synthetic.

## Live matrix

The [live commands](milestone-08-release-qualification-architecture.md#live-commands) identify the harness and setup for each row. Every row ran on `04db35d` on 2026-12-03. No evidence is carried forward from earlier candidates.

| Connector and scope | Result and evidence |
|---|---|
| Qwen Code 0.28.4, stock ACP protocol 1, `qwen3.6:35b-a3b` | Passed initialization-only readiness, one-shot text, stream parity, cancellation confirmed by the original prompt response, and process-group exit on `04db35d`. The effective model was `qwen3.6:35b-a3b(openai-responses)`. Qwen owned its tools and default approvals. |
| Claude Code 2.1.334, print mode, `claude-sonnet-4-6`, tools off | Passed readiness, one-shot text, stream parity, matched interrupt result, process-group exit, and the workspace isolation regression on `04db35d`. |
| Claude managed tools, same version and model | Passed readiness with tools `Unknown`, a streamed workspace `Read`, final-only text with `Read`, and interrupt and process cleanup on a turn without a running tool. The CLI had no descendant processes before cancellation and had exited when the result returned. The host had the managed policy observed in P1-M14: an empty base file and one drop-in with `BASH_MAX_TIMEOUT_MS` and a single `PreToolUse` matcher for `Bash\|Agent\|Task`. [Managed-policy and hook evidence](evidence/claude-code.md#p1-m14-managed-tools-qualification). |
| Claude prompt commands, same version, model, and managed policy | Passed. The synthetic `@` file mention returned the marker. `/help` in print mode reported a local unavailable command and a zero-turn terminal, yielding `Rejected` with `PromptCommandUnavailable`. |
| Codex 0.172.0, App Server over stdio, `gpt-5.6-luna`, ephemeral text | Passed readiness, one-shot text, stream parity, `xhigh` effort, and matching thread/turn cancellation alongside an independent success on `04db35d`. Reuse isolation, and process and helper cleanup after cancellation and connector drop, also passed. |
| Codex cached search and read-only filesystem MCP, same version and model | Search-only and filesystem-only profiles passed. The pinned helper passed workspace and extra-root text and media reads, a scoped resource read, and direct read-only, traversal, symlink, and confinement controls. A single turn passed with both cached search and an in-scope text read in the same profile. |
| Codex optional profiles, same version and model | Passed tools-off one-shot schema validation and ordered PNG input, and retained text, new-process resume, confirmed compaction, clear, and cancellation reconciliation. Retention was explicitly enabled for the retained profile. Schema with image, media or schema in retained sessions, and tools-enabled optional combinations remain disabled. [Qualified optional scope](evidence/optional-capabilities.md#qualified-scope). |
| Ollama 0.40.3, native HTTP, reference loopback, `qwen3.6:35b-a3b` | Passed readiness, one-shot text, stream parity, and local abort with no provider terminal on `04db35d`. A concurrent request completed. The single trailing PNG, default thinking, prediction limit, and missing-model cases also passed. Native sessions and compaction are unsupported. |

## Timing samples

These completed one-shot operations ran on `04db35d`. Values are library observations in milliseconds, rounded for the table. The connectors reported matching provider completions.

| Connector / operation | First protocol | First text | Dispatch to terminal | Finalization | Cleanup | Total |
|---|---:|---:|---:|---:|---:|---:|
| Qwen / 1 | 22.28 | 292.86 | 347.61 | 23.48 | 23.44 | 750.06 |
| Claude / 1 | 165.44 | 1,216.51 | 2,024.64 | 0.03 | 0.005 | 2,025.85 |
| Codex / 0 | 1.39 | 3,427.82 | 3,777.43 | 0.49 | 0.46 | 3,884.83 |
| Ollama / 0 | 1,680.52 | 1,681.07 | 1,687.37 | 0.26 | 0.002 | 1,689.20 |

The Ollama model was not loaded before this run. The server separately reported 1,687.08 ms total, 1,608.25 ms model loading, 52.25 ms prompt evaluation, and 25.89 ms generation. The warm concurrent request that followed completed in 35.25 ms. The offline timing cases verify a three-second wait after acceptance, absent text and terminal observations on deadline, and a queued cancellation with no dispatch. Sentinel tests verify redaction, and the rate-limit fixtures verify a single dispatch without honoring provider retry delays. [Offline fixtures](evidence/offline-fixtures.md).

## Package and consumer checks

- `RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps`, `cargo package --locked --offline --list`, and `cargo package --locked --offline` passed. The archive matched the 115-file list and contained the private manifest, exact VCS metadata, license, source, guides, tests, and fixtures.
- `cargo test --locked --offline` passed again from a fresh extraction with 195 tests. Both source and archive runs enabled local loopback for synthetic HTTP fixtures.
- An independent Cargo project used a path dependency on the extracted archive. Its four user-guide examples compiled. Its loopback fake peer verified readiness without inference, ordered text events, matching one-shot and streamed results, and repeated retrieval of the final outcome.
- The release lockfile contains the same 143 dependency versions as the P1-M4 snapshot. The resolved reference graph covered 124 dependencies, with matching declared license expressions. [Dependency evidence](evidence/ollama-dependencies.md).

## P1-M9 handoff

Use the [candidate archive or source bundle](#candidate-record), verify the archive digest, and use a Cargo path dependency on the extracted directory. Use [the setup examples](../user-guide.md) for profile construction, streaming, and result handling. Carry the [qualified profile/model matrix](#live-matrix) into the GU parity run.

Handle cancellation using the final outcome. Ollama local abort leaves provider execution uncertain without a terminal. Codex retained sessions require explicit persistence and a handle from the same client or a clone. Claude's managed tool scope covers workspace `Read` and text cancellation without an active tool, and slash commands depend on print-mode availability. Qwen applies its stock CLI tool permissions. Keep GU parity and cutover within P1-M9.
