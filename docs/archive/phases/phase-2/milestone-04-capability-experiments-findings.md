# P2-M4 findings — Capability experiments

Status: Archived

Results from the synthetic recognition, retention and timing experiments on the reference host. The [overview](milestone-04-capability-experiments-overview.md) records the acceptance checklist and inference budget.

## Codex recognition and retention

Codex App Server `0.172.0` used `gpt-5.6-luna` with the restricted model catalog. Recognition used low effort and the launch disabled tools, hooks, remote control and filesystem MCP. The runs used the configured Codex login and disposable workspaces with synthetic content. Provider storage for retained threads follows Codex's retention policy. The Rust build was based on `b53d30c` with the experiment changes in the working tree.

| Check | Result |
|---|---|
| `cargo test --lib codex_image_with_schema` | The scripted peer verified one `turn/start`, decoded PNG bytes in the expected order, schema, effort and pre-dispatch policy. Wrong order, extra image, high effort, wrong MIME, truncation and encoded overflow sent no turn. Rerouting, mismatched terminal, invalid final content and provisional-only JSON could not produce a successful structured result. |
| `cargo test --lib codex_image_schema_live -- --ignored --nocapture` | Ran four turns with candidate evidence, then four again after promotion without the flag. Each run covered streamed and final-only reads of both `shape-a.png` (one red circle) and `shape-b.png` (two blue squares). All eight matched the expected object, reported `gpt-5.6-luna`, had a matching completed terminal and passed local schema validation. |
| `cargo test --lib codex_images_live -- --ignored` and `cargo test --lib codex_schema_live -- --ignored` | The three PNG control turns and two schema-only control turns passed. |
| `cargo test --lib codex_retained_live -- --ignored` | Existing retained mode passed marker recall through a client clone and fresh worker, recall after compaction, isolation after clear and cancellation with provider reconciliation and cleanup. |

### Paired worker experiment

`cargo test --lib codex_retained_worker_paired_live -- --ignored --nocapture` ran ten pairs in two batches of five on the same App Server and model. Both arms seeded independent threads with randomized `AZURE-` markers and used the same exact recall question. The test-only arm reserved its worker between turns and rechecked the thread and policy before dispatch. The first run found that the one-shot duplicate-thread guard also rejected exact retained resumes. After allowing the exact, revalidated ID in the retained test path, the corrected run reached all 42 planned turns, including two reload checks after eviction.

| Measure | Fresh-process control | Reserved-worker candidate |
|---|---:|---:|
| First new text, median | 4,643 ms | 3,135 ms |
| Final answer, median | 4,819 ms | 3,267 ms |
| Reported startup, median | 144 ms | 22 ms |
| Setup launches per arm | 3 | 3 |
| Launches per measured follow-up | 2 | 1 |
| Idle processes per arm | 0 | 1 |
| Idle RSS, median | 0 KiB | 127,752 KiB |
| Sampled follow-up peak RSS, median | 128,648 KiB | 202,952 KiB |
| Exact recall | 10/10 | 10/10 |
| Remaining descendant processes after client drop | 0 | 0 |

Setup includes the session check, the seed check and the seed worker. Follow-up launch counts include the per-turn readiness probe. Both explicit eviction checks started a fresh worker and recalled the exact marker. The scripted two-thread test also verified isolation, cancellation, eviction and client-drop cleanup. Model-side prompt and generation timing and per-turn token counts are unavailable for retained Codex turns.

Ten of ten pairs were comparable. Median paired gain to first text was 31.26%, with batch medians of 27.51% and 32.25% and a range of −91.54% to +40.55%. Final-answer gain was 30.99%. The last candidate turn took 8.0 seconds to first text. Reuse saved one launch per follow-up and kept an additional idle process resident. The reserved worker remains a test prototype under the [opt-in constraint](milestone-04-capability-experiments-architecture.md#3-measure-and-reduce-waiting).

| Pair | First arm | Control first / final ms | Candidate first / final ms |
|---|---|---:|---:|
| 1 | Candidate | 4,033 / 4,194 | 3,084 / 3,236 |
| 2 | Control | 4,343 / 4,523 | 3,527 / 3,698 |
| 3 | Candidate | 4,780 / 4,902 | 3,309 / 3,490 |
| 4 | Control | 4,720 / 4,875 | 2,934 / 3,083 |
| 5 | Candidate | 3,937 / 4,113 | 2,854 / 3,011 |
| 6 | Control | 5,119 / 5,286 | 3,043 / 3,206 |
| 7 | Candidate | 4,591 / 4,763 | 3,134 / 3,180 |
| 8 | Control | 4,772 / 4,943 | 3,135 / 3,298 |
| 9 | Candidate | 4,695 / 4,966 | 3,181 / 3,319 |
| 10 | Control | 4,197 / 4,374 | 8,039 / 8,184 |

## Qwen ACP fresh-process reload

Stock Qwen Code `0.29.4` used `qwen3.6:35b-a3b` through a disposable Ollama `0.40.3` server on `127.0.0.1:18186`. The profile selected `openai-responses` with a local fixture key. It launched ACP with safe mode, default approvals, empty client MCP configuration and both persistence opt-ins for retained work. The provider reported `qwen3.6:35b-a3b(openai-responses)`. Before a follow-up the connector checks advertised `session/resume`, exact version and route, a correlated response, and effective approval mode. It supplies the exact session and workspace to the provider's resume call.

```sh
ALT_AI_QWEN_OLLAMA_ADDRESS=127.0.0.1:18186 \
ALT_AI_LIVE_QWEN="$(command -v qwen)" \
  cargo test --lib qwen_retained_live -- --ignored --nocapture
```

The candidate and both promoted public-client runs passed after the connector and supervisor agreed on the routed model ID. The final run also verified that `Client::capabilities` reports the retained text shape as `Verified` and that each retained reply reports the selected route. A one-shot control with persistence permission created no recording. Two random `COPPER-` and `AZURE-` markers survived fresh-process reload by cloned-client handles. Concurrent aliases returned the same exact marker without cross-conversation text. Clear produced `NONE`, cancellation was provider-confirmed, the conversation remained usable, and a changed policy and stale recording were rejected. The test confirmed all spawned process groups exited, removed its recordings and temporary configuration, and the disposable server stopped. Each successful run sent 11 prompts, all local.

In the earlier direct ACP probes, `session/load` replayed history and `session/resume` sent no history replay. Each separately recalled two markers after process exit. The resume reply carried no session ID, so alt-ai correlates it to the exact request and rejects a conflicting ID if returned. The probe rejected unknown IDs, damaged recordings and another workspace. Alt-ai qualifies the no-replay resume path. [Direct probes](milestone-04-capability-experiments-overview.md#direct-probes).

## Claude pre-input policy

Claude Code `2.1.346` seeded session `22222222-2222-4222-8222-222222222222` with `SEED_ONLY` and `claude-sonnet-4-6` using a dummy key and a loopback endpoint. The seed launch used `--bare --print --verbose --input-format stream-json --output-format stream-json --tools '' --model claude-sonnet-4-6 --session-id <id>`. It reported `tools: []`. The endpoint saw the synthetic seed on two requests.

With the same disposable home and `CLAUDE_CONFIG_DIR`, the pinned `2.1.334` binary used `--print --verbose --input-format stream-json --output-format stream-json --tools '' --model claude-sonnet-4-5 --resume <id>`. The only input was a `control_request` with `request.subtype` set to `initialize`. The control reply lacked the actual resumed session ID and its effective policy. The guard sent zero follow-up messages and the endpoint received zero requests from that launch. The temporary homes and endpoint were removed. No hosted model was contacted.

In a separate synthetic control on `2.1.346`, supplying input despite the mismatch sent the earlier seed and the new marker `MISMATCH_FOLLOWUP` to the loopback endpoint. The CLI permits the mismatch unless its caller withholds input. Earlier probes also found that `get_context_usage` can send stored conversation text to the token-count endpoint, so it cannot establish policy before disclosure. Retention remains withheld. [Prior Claude scope](../../../phase-1/evidence/optional-capabilities.md#disabled-combinations-and-candidates).

## Ollama paired measurements

Both tests passed on 2026-12-12 from a working tree based on `b53d30c`. A disposable Ollama `0.40.3` server at `127.0.0.1:18186` served the locally installed `qwen3.6:35b-a3b`. The local-only profile used no credential and reported that model. The server used the existing model store. After the tests, `/api/ps` showed an empty inventory and the disposable server exited.

```sh
export ALT_AI_MEASURE_OLLAMA=http://127.0.0.1:18186
export ALT_AI_MEASURE_OLLAMA_PID="$server_pid"
cargo test --lib ollama_preload_paired_live -- --ignored --nocapture
cargo test --lib ollama_thinking_paired_live -- --ignored --nocapture
```

Both comparisons used ten pairs in two batches of five. Each arm used context 8,192, a 120-second residency bound, temperature zero, and three synthetic tasks (invoice total, arrival date and youngest person). Unique prompt prefixes separated the two arms' caches. Times start before each public call. Peak memory is the maximum sampled RSS of server descendants at roughly 100 ms intervals. Residency is the size reported by `/api/ps`. [Harness](../../../../src/runtime/tests/measure_live.rs) and [sampler](../../../../src/testing.rs).

### Preload versus cold start

Both arms started with an empty inventory and used thinking off with a 64-token limit. The candidate verified residency after a preload. All 60 chat turns completed. One control answer gave the wrong invoice total. The candidate made ten additional load-only calls.

| Measure | Cold control | Preload candidate |
|---|---:|---:|
| First answer, median | 1,416 ms | 113 ms |
| Provider load, first answer median | 1,309 ms | 5 ms |
| Explicit preload, median | — | 1,312 ms |
| Full three-answer arm, median | 1,643 ms | 1,650 ms |
| Prompt evaluation, per-answer median | 68.1 ms | 68.3 ms |
| Generation, per-answer median | 30.9 ms | 31.5 ms |
| Generation throughput, per-answer median | 85.0 tokens/s | 84.7 tokens/s |
| Correct answers | 29/30 | 30/30 |
| Correct answers per measured arm minute | 103.8 | 105.6 |
| Peak sampled descendant RSS | 22,315,776 KiB | 22,315,776 KiB |

Ten of ten pairs completed. Full-arm median paired latency gain was −0.54%, with batch medians of −0.46% and −0.67% and a range of −15.34% to +5.47%. Both arms reported about 23.61 GB resident after the third answer. Preload moved the load before the first question and did not improve the full batch duration. The existing default stays in use.

### Thinking on versus off

One warm-up turn established residency before the comparison. Every measured arm started resident and used the same 2,048-token limit. Only the thinking setting changed. All 60 measured turns completed and answered correctly. The measured arm rates below exclude the shared warm-up and include every measured attempt.

| Measure | Thinking on | Thinking off |
|---|---:|---:|
| Full three-answer arm, median | 4,839 ms | 337 ms |
| Provider load, per-answer median | 4.5 ms | 4.4 ms |
| Prompt evaluation, per-answer median | 66.0 ms | 69.3 ms |
| Generation, per-answer median | 1,377 ms | 39.1 ms |
| Reported output tokens, per-answer median | 256.5 | 2 |
| Generation throughput, per-answer median | 199.8 tokens/s | 101.4 tokens/s |
| Correct answers | 30/30 | 30/30 |
| Correct answers per measured arm minute | 32.9 | 535.7 |
| Peak sampled descendant RSS | 22,314,416 KiB | 22,315,152 KiB |

Ten of ten pairs completed. The median paired gain in valid answers per minute was 1,290%, with batch medians of 1,270% and 1,311% and a range of 1,236% to 2,792%. Residency peaked at 37.69 GB in both arms. For these three tasks, disabling thinking reduced the generation work and preserved exact answers. Callers can opt in through the existing local options.

| Pair | First arm | Cold ms / correct | Preload ms / correct | Thinking on ms / correct | Thinking off ms / correct |
|---|---|---:|---:|---:|---:|
| 1 | Candidate | 1,738 / 3 | 2,005 / 3 | 9,025 / 3 | 312 / 3 |
| 2 | Control | 1,640 / 3 | 1,648 / 3 | 4,513 / 3 | 330 / 3 |
| 3 | Candidate | 1,641 / 3 | 1,650 / 3 | 5,165 / 3 | 317 / 3 |
| 4 | Control | 1,650 / 3 | 1,649 / 3 | 4,495 / 3 | 331 / 3 |
| 5 | Candidate | 1,775 / 3 | 1,722 / 3 | 4,475 / 3 | 335 / 3 |
| 6 | Control | 1,757 / 3 | 1,661 / 3 | 6,167 / 3 | 357 / 3 |
| 7 | Candidate | 1,642 / 3 | 1,761 / 3 | 4,839 / 3 | 358 / 3 |
| 8 | Control | 1,640 / 3 | 1,649 / 3 | 4,632 / 3 | 338 / 3 |
| 9 | Candidate | 1,640 / 2 | 1,651 / 3 | 4,839 / 3 | 343 / 3 |
| 10 | Control | 1,641 / 3 | 1,652 / 3 | 6,550 / 3 | 339 / 3 |
