# P2-M4 — Capability experiments

Status: Active

Find out whether Codex can return a schema result for an image, which other providers can retain a conversation, and what reduces waiting. The [architecture plan](milestone-04-capability-experiments-architecture.md) defines each experiment.

## Prerequisites

- Finish [P2-M2](milestone-02-model-selection-overview.md#completion-checklist) and [P2-M3](milestone-03-backend-capabilities-overview.md#completion-checklist). The experiments use the selected-model evidence and shared matcher from P2-M2.
- Recheck the [installed and pinned provider versions](milestone-02-model-selection-overview.md#prerequisites). Qwen ACP reload can use the local configuration from [P2-M1](milestone-01-model-discovery-overview.md#completion-checklist).
- Stay within the inference budget below.

**No release yet.** Results land without a package version change, tag or publish. When the owner decides to release Phase 2, choose the version then. Moving the model override breaks callers, so SemVer calls for `2.0.0`. An additive release that keeps the old fields could be `1.4.0`. P1-M9 shipped a source break as `1.1.0` because no project used the crate yet. GU and BU have since migrated, but each [vendors a pinned version](../phase-1/milestone-10-bu-ollama-migration-overview.md#owner-decisions), so neither changes until it upgrades. The owner chooses.

## Inference budget

Set by the owner on 2026-12-12.

- **Limit:** 500 turns per non-free provider across P2-M2 and P2-M3 together, and another 500 in P2-M4. Count every turn sent, including seeds, controls, warm-ups, failures and retries. Stop at the limit and ask before continuing.
- **Non-free:** Codex, Claude Code and Qwen Code when it uses a hosted model. Inference on the local Ollama server is free and has no turn limit.
- **Model:** Use the cheapest model that can answer the question. Follow the [live-test guidance](../contribution-guide.md#live-tests): GPT-5.6-Luna for Codex and Sonnet 4.6 for Claude Code, which are also the qualified models. For hosted Qwen, choose the cheapest suitable configured model and record it.

Plan the sample count before each comparison. The [decision rule](../research/session-retention-and-inference-performance.md#proposed-decision-rule) needs at least ten pairs, plus the turns that seed each history.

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

Link each checked item to evidence. For opt-in runs, record the revision, command, profile, version, requested and observed models, policy, synthetic fixture IDs, outcome and cleanup. Follow the [live-test guidance](../contribution-guide.md#live-tests).

- [ ] Record the turns used per provider against the [inference budget](#inference-budget).
- [ ] Record [combined Codex recognition](milestone-04-capability-experiments-architecture.md#1-qualify-one-combined-workflow) with both images, stream and final-only consumption, model, terminal and local schema validation, or the reproduced incompatibility.
- [ ] Report caller history, same-process continuity, fresh-process reload, application restart and compaction separately. Run the [session checks](milestone-04-capability-experiments-architecture.md#2-test-retention-candidates) for existing and newly qualified modes.
- [ ] Record Qwen ACP reload and recall or the first reproducible blocker, using an authenticated configuration. Verify one-shot recording stays off.
- [ ] Record Claude's pre-input policy result, including zero follow-up content on mismatches. Require independent reload and recall evidence before advertising any new retained mode.
- [ ] Publish [paired Codex measurements](milestone-04-capability-experiments-architecture.md#3-measure-and-reduce-waiting) with process counts, recall, eviction and cleanup results.
- [ ] Publish paired Ollama measurements separating load, prompt evaluation and generation. Report quality, failure rates and memory costs for both providers. Keep existing defaults.
- [ ] Update the [support matrix](../phase-1/evidence/README.md) and user guide for each promoted or withheld candidate. Verify test-only candidates are absent from normal builds.
- [ ] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and update phase status, changelog and index with evidence.

## Progress

No item above is complete. P2-M4 has used 0 turns on Codex, Claude Code and hosted Qwen. These direct CLI probes ran on 2026-12-12 with synthetic content and disposable homes. They do not qualify the public client.

- **Qwen ACP `0.29.4`, local `qwen3.6:35b-a3b`.** `session/load` and `session/resume` each recalled two different markers in new processes. Resume replayed no history, reported the default mode and the model, and rejected an unknown ID, a damaged recording and another workspace. Its reply carries no session ID. A second process could open the same session, so the client must serialize turns.
- **Claude Code `2.1.334` and `2.1.346`, loopback endpoint with a dummy key.** Before input, control replies reported the model and MCP servers. Tools appeared only as a token count. No reply to a resumed launch contained the session ID, so the policy cannot be established and the mode stays withheld. `get_context_usage` sent stored conversation text to the endpoint's token counter. No follow-up content was sent on the mismatched launches.

Candidate code for the Codex image-with-schema row and recorded Qwen sessions stays off unless a test build sets `ALT_AI_CANDIDATE` to `codex-image-schema` or `qwen-retained`. The retained Codex worker pool exists only in test builds. The new scripted and live experiment tests have not run.
