# P2-M4 — Capability experiments

Status: Done

Codex qualified a one-shot PNG-to-schema workflow and Qwen ACP qualified retained text reload. Claude resume remains withheld. The [findings](milestone-04-capability-experiments-findings.md) record those results and the Codex and Ollama timing comparisons.

## Prerequisites

- Finish [P2-M2](milestone-02-model-selection-overview.md#completion-checklist) and [P2-M3](milestone-03-backend-capabilities-overview.md#completion-checklist). The experiments use the selected-model evidence and shared matcher from P2-M2.
- Recheck the [installed and pinned provider versions](milestone-02-model-selection-overview.md#prerequisites). Qwen ACP reload can use the local configuration from [P2-M1](milestone-01-model-discovery-overview.md#completion-checklist).
- Stay within the inference budget below.

**No release yet.** Results land without a package version change, tag or publish. When the owner decides to release Phase 2, choose the version then. Moving the model override breaks callers, so SemVer calls for `2.0.0`. An additive release that keeps the old fields could be `1.4.0`. P1-M9 shipped a source break as `1.1.0` because no project used the crate yet. GU and BU have since migrated, but each [vendors a pinned version](../../../phase-1/milestone-10-bu-ollama-migration-overview.md#owner-decisions), so neither changes until it upgrades. The owner chooses.

## Inference budget

Set by the owner on 2026-12-12.

- **Limit:** 500 turns per non-free provider across P2-M2 and P2-M3 together, and another 500 in P2-M4. Count every turn sent, including seeds, controls, warm-ups, failures and retries. Stop at the limit and ask before continuing.
- **Non-free:** Codex, Claude Code and Qwen Code when it uses a hosted model. Inference on the local Ollama server is free and has no turn limit.
- **Model:** Use the cheapest model that can answer the question. Follow the [live-test guidance](../../../contribution-guide.md#live-tests): GPT-5.6-Luna for Codex and Sonnet 4.6 for Claude Code, which are also the qualified models. For hosted Qwen, choose the cheapest suitable configured model and record it.

Plan the sample count before each comparison. The [decision rule](../../../research/session-retention-and-inference-performance.md#proposed-decision-rule) needs at least ten pairs, plus the turns that seed each history.

## Scope

Evaluate recognition, retention and performance independently. **Each experiment needs a recorded result. Enabling a new capability is conditional.** A single candidate's failure must not broaden another candidate's scope.

| Evidence | Disposition |
|---|---|
| Qualified under the intended launch, model, policy and request combination | Add only that case to normal builds and repeat the public-client checks without test-only evidence. |
| Reproduced incompatibility with passing controls, or measured lack of benefit | Record the limitation and preserve the baseline. Distinguish an established restriction from missing proof. |
| Failed control, incomplete run or inconclusive result | Leave the item open and the candidate disabled. A failed existing regression requires a fix. |
| Missing access, such as no login, build or endpoint | Keep the candidate disabled. Close the item only with evidence from a later run or an owner deferral recorded in the [changelog](changelog.md). Missing access is not a reproducible blocker. |

**Outside P2-M4** are public API changes beyond the P2-M2 and P2-M3 contracts, new tool grants, other image combinations, application restart recovery, changed defaults and a release.

## Completion checklist

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Follow the [live-test guidance](../../../contribution-guide.md#live-tests).

- [x] Record the turns used per provider against the [inference budget](#inference-budget). [Turn accounting](#turn-accounting)
- [x] Record combined Codex recognition for both images, stream and final-only consumption, model, terminal and local schema validation. Verify the matcher limits the combination to the tested effort. [Codex checks](milestone-04-capability-experiments-findings.md#codex-recognition-and-retention)
- [x] Report caller history, same-process continuity, fresh-process reload, application restart and compaction separately. [Session state](#session-state) and [live regressions](milestone-04-capability-experiments-findings.md)
- [x] Record Qwen ACP reload and recall using an authenticated configuration. Verify one-shot recording stays off. [Qwen reload](milestone-04-capability-experiments-findings.md#qwen-acp-fresh-process-reload)
- [x] Record Claude's pre-input policy result, including zero follow-up content on mismatches. [Claude pre-input policy](milestone-04-capability-experiments-findings.md#claude-pre-input-policy)
- [x] Publish ten pairs of Codex measurements in two batches of five with process counts, recall, eviction and cleanup results. [Paired worker experiment](milestone-04-capability-experiments-findings.md#paired-worker-experiment)
- [x] Publish paired Ollama measurements separating load, prompt evaluation and generation. Run ten pairs per comparison in two batches of five, with three scored answers per arm. Report quality, failure rates and memory costs. [Ollama measurements](milestone-04-capability-experiments-findings.md#ollama-paired-measurements)
- [x] Update the [support matrix](../../../phase-1/evidence/README.md) and [user guide](../../../user-guide.md#optional-capabilities) for the promoted and withheld candidates. Verify the retained-worker prototype is absent from normal builds. [Cargo gate](#cargo-gate)
- [x] Pass the standard Cargo gate and update [phase status](phase-2.md), [changelog](changelog.md) and [index](../../../README.md) with evidence. [Cargo gate](#cargo-gate)

## Turn accounting

| Non-free provider | Turns charged against 500 | Accounting |
|---|---:|---|
| Codex | 103 | 13 recognition and control turns, 6 retained regression turns including compaction, and 42 turns for each paired benchmark run. The first benchmark budget also includes 12 attempts rejected before provider dispatch, for a conservative count. |
| Claude Code | 0 | Synthetic loopback endpoint with a dummy key. |
| Hosted Qwen | 0 | Qwen ACP used the local Ollama server. |

Ollama was local and outside the paid budget. The paired Ollama runs made 121 inference requests, including the shared thinking warm-up, and ten additional preload requests. Qwen's three successful public-client runs made another 33 local prompts. Preflight and protocol-only controls used no hosted inference.

## Direct probes

These direct CLI probes ran on 2026-12-12 with synthetic content and disposable homes. The [findings](milestone-04-capability-experiments-findings.md) record the separate public-client checks.

- **Qwen ACP `0.29.4`, local `qwen3.6:35b-a3b`.** `session/load` and `session/resume` each recalled two different markers in new processes. Resume replayed no history, reported the default mode and the model, and rejected an unknown ID, a damaged recording and another workspace. Its reply carries no session ID. A second process could open the same session, so the client must serialize turns.
- **Claude Code `2.1.334` and `2.1.346`, loopback endpoint with a dummy key.** Before input, control replies reported the model and MCP servers. Tools appeared only as a token count. No reply to a resumed launch contained the session ID, so the policy cannot be established and the mode stays withheld. `get_context_usage` sent stored conversation text to the endpoint's token counter. No follow-up content was sent on the mismatched launches.

## Session state

| State | Public client contract |
|---|---|
| Caller history | Ollama callers resend ordered system, user and assistant messages. CLI one-shot routes take user-role input, so callers supply any needed context in that input. [Ordered Ollama wire check](../../../../src/connector/ollama/tests.rs) and [profile access checks](../../../../src/runtime/tests/inspect.rs). |
| Same-process continuity | The Codex experiment reserves a process for one conversation and resumes its provider thread before each turn. The existing one-shot pool starts a fresh ephemeral thread for each turn. [Worker isolation test](../../../../src/connector/codex/tests/candidates.rs). |
| Fresh-process reload | Codex and qualified Qwen ACP profiles store the retained conversation with both persistence opt-ins. The client reloads through an in-memory handle on itself or a clone. [Live retention checks](milestone-04-capability-experiments-findings.md). |
| Application restart | The handle is bound to the creating client and has no serialization interface. Applications can persist and resend their own Ollama history. [Handle scope](../../../../src/client.rs) and [user guide](../../../user-guide.md#caveats). |
| Compaction | Codex qualifies compaction for the retained text scope. It requires a correlated completion and a completed compaction item. [Compaction scope](../../../phase-1/evidence/optional-capabilities.md#qualified-scope). |

## Cargo gate

On the final working tree, `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo build` passed. The unit suite passed 238 tests and skipped 26 opt-in tests. Three offline integration tests passed. The normal library contained neither experiment flag strings nor retained-worker prototype symbols.
