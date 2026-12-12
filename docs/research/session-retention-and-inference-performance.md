# Session retention and inference performance

Status: Archived

This follow-up to the [backend comparison](backend-capabilities.md) proposes ways for applications to continue conversations and reduce waiting. The [completed experiments](../archive/phases/phase-2/milestone-04-capability-experiments-findings.md) record the later live tests and dispositions.

## What to try first

| Priority | Experiment | Why start here |
|---|---|---|
| 1 | Restore a Qwen ACP conversation in a new process. | The strongest candidate for adding native retention to a second provider has an earlier successful probe. The current launch disables recording. |
| 2 | Keep a Codex worker available for the next turn of one retained session. | This can remove repeated process startup. The existing reload path gives us a baseline and a recovery test. |
| 3 | Compare Ollama cold starts, explicit warm-up and bounded residency. | Model loading accounted for 1,608 ms of a 1,689 ms [cold request](../phase-1/milestone-08-release-qualification-overview.md#timing-samples). A warm request took 35 ms. These were individual observations. |
| 4 | Measure generation work on every profile. | Faster startup helps short conversations. Longer answers may benefit more from less prompt processing, fewer generated tokens or better throughput. |

## What should survive?

| Caller need | State that must survive | How to demonstrate it |
|---|---|---|
| Ask a follow-up while the process is alive | One active provider conversation | Send only new input and recover a fact from the previous turn. Lose the worker and report that the conversation is unavailable if no reload is possible. |
| Return after the provider process exits | Provider-retained history plus a client-bound handle | Terminate the child, start a different process and recover the fact by the exact session ID. This is the [current Codex contract](../phase-1/evidence/optional-capabilities.md#qualified-scope). |
| Reopen after the application restarts | A durable reference held by the application and a provider that can reload the conversation | In a separate application process, restore the intended conversation and reject a different account, workspace or model. This would change [handle ownership](../phase-1/milestone-07-native-sessions-architecture.md#decisions-before-session-implementation). |
| Continue a stateless chat | An ordered transcript held by the application | Start a new client and resend the exact selected history. A request without that history should have no access to the earlier fact. |

Report these separately from model residency, worker reuse and prompt caching. A loaded model can start an unrelated conversation quickly. A saved conversation can still require a cold start and substantial prompt processing.

## Retention opportunities by profile

### Qwen Code ACP

The [0.26.4 probe](../phase-1/evidence/qwen-code.md) recovered a marker after `session/load` and observed completion of `/compress`. The [current launch](../../src/connector/qwen/mod.rs) uses `--chat-recording=false` and the later text qualification covered fresh sessions. Test a separate retained launch with [recording explicitly enabled](https://github.com/QwenLM/qwen-code/blob/v0.28.4/packages/cli/src/config/config.ts) only when the profile and session both permit persistence.

1. Capture `loadSession` and `sessionCapabilities.resume` on initialization. Try [ACP load and resume](https://agentclientprotocol.com/protocol/v1/session-setup) independently when advertised. Load replays history. Resume can skip that transfer. Measure both with a long conversation.
2. Keep the workspace, empty client MCP list, safe mode and default approvals. Require the expected session, model and mode before sending a follow-up. Bound and discard replayed events separately so earlier text, tools and usage never appear as new output.
3. Start with retained text. Then test connector-initiated compression with the matching completion update, successful prompt response and post-compression recall. Keep user slash input restricted. If recording is forbidden, explore same-process continuation with recording off as its own capability.

### Codex App Server

The [one-shot pool](../../src/connector/codex/pool.rs) already reuses processes. [Retained turns](../../src/connector/codex/mod.rs) bypass it, and an explicit resume can open and close a worker before the next turn reloads the thread again. [Resume already excludes past turns](../../src/connector/codex/policy.rs). The next opportunity is avoiding repeated launches and setup.

Compare the existing path with a short-lived worker reserved for just that conversation. Revalidate the thread identity and effective policy before each turn. Keep the one-shot pool's [duplicate thread check](../../src/connector/codex/worker.rs) intact. Evict on idle timeout, cancellation, unexpected activity, configuration drift or capacity pressure. After clean eviction use [`thread/resume`](https://developers.openai.com/codex/app-server/) in a fresh process. Never resubmit an uncertain turn.

In five earlier [one-shot comparisons](../phase-1/milestone-06-codex-app-server-findings.md#real-turns) with MCP off and cached search, warm workers cut the median paired wait to first text by 1,433 ms on `gpt-6.2-sol`. The retained-session experiment needs its own measurement on the qualified model. Count any startup requests to the model service.

### Claude Code

Try an explicit [`--session-id` and `--resume`](https://code.claude.com/docs/en/cli-reference) on an isolated, tools-off print launch. Keep `--no-session-persistence` on one-shot calls. Avoid implicit “latest conversation” selection. [An earlier direct resume worked](../phase-1/evidence/claude-code.md), but [the isolated launch lacked pre-input proof](../phase-1/evidence/optional-capabilities.md#disabled-combinations-and-candidates) of the model, tools and MCP configuration.

Test that blocker first with a synthetic endpoint. With a wrong model, stale session, altered tools or unexpected MCP server, the endpoint must receive zero new user content. If the CLI cannot establish policy in time, leave resume disabled. Separately test two serialized messages over [streaming input](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode) with persistence off. Check whether per-turn results can be reconciled while the process remains open.

### Qwen Code headless

Test explicit [headless resume by ID](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/) on a disposable, recording-enabled candidate only. Preserve the [literal build and ordinary tool cap](../phase-1/evidence/qwen-code.md#literal-input-build). Verify restored history cannot trigger file expansion or a tool call and test the wall and turn budgets on the second invocation. Keep GU's current one-shot configuration unchanged. Reject a missing session instead of starting a new conversation silently.

### Ollama chat and local-only

Offer an optional helper that builds the next [chat message list](https://docs.ollama.com/api/chat) from caller-selected turns. Keep storage with the caller. Preserve system instructions, role order and complete exchanges. Show the byte cost and any excluded turns before submission. Append only confirmed results unless the caller explicitly chooses partial content. Preserve each profile's existing image layout restrictions.

For long chats, compare full history with an explicitly chosen window of recent turns plus pinned facts. Return a budget error if required facts no longer fit. A later opt-in summary could include source turn ranges and cost. Keep this separate from native compaction and from local model warm-up.

## Inference experiments

| Profile | Change one variable at a time | What to measure |
|---|---|---|
| Codex | Compare cold reload with the reserved worker. Separately test supported effort levels and manual compaction at a fixed turn. | Launch count, time to first visible text, total time, turn usage where attributable, compaction cost and recall over subsequent turns. |
| Claude Code | Compare one process per turn with serialized stream input. Hold the instruction and schema prefix stable, then vary it as a cache control. Test lower effort separately. | Launch time, exact answers, first text, final validation and [per-turn cache reads and writes](https://code.claude.com/docs/en/agent-sdk/cost-tracking). Verify CLI field scope before using SDK accounting rules. |
| Qwen ACP | Compare fresh process load, advertised resume without replay and same-process continuation. Compare full history with confirmed compression. | Replayed bytes, time to the first **new** text, model input, compression overhead and recall. |
| Qwen headless | Compare prompt and schema sizes with the same output contract. Inspect tool schema overhead even with [zero tool calls](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/). | Input tokens where reported, number of model calls, invalid schema retries, completion time and unchanged tool isolation. |
| Ollama chat | Compare default thinking with explicit off on short extraction, and vary prediction limits. Test one versus two independent requests at a time. | Prompt evaluation time, generated tokens per second, valid answers per minute, truncation, queue delay and memory pressure. |
| Ollama local-only | Compare cold, explicit warm-up and bounded `keep_alive` with the same `num_ctx`. Then compare context lengths that fit the task and caller-prepared image resolutions. | Model load time, warm-up plus full batch time, peak memory, final reply time, caption accuracy and recall. |

Keep [server parallelism and memory settings](https://docs.ollama.com/faq) under the operator's control. A smaller context or lower reasoning effort changes the work requested. Offer measured trade-offs to the caller and preserve existing defaults. Never cut history, resize images, switch models or lower effort automatically to hit a latency target.

## How to decide

### Run a paired comparison

1. Choose the [experiment and primary metric](../archive/phases/phase-2/milestone-04-capability-experiments-architecture.md#3-measure-and-reduce-waiting), expected answers, limits and sample count before running. Each pair uses the same host, build, provider version, model, policy and synthetic task. Change only the setting under test. Alternate which arm runs first.
2. Start each arm from its specified state. Recreate equivalent histories in separate sessions so the second arm cannot benefit from the first answer. Verify process replacement or model residency independently of latency. Keep cold and warm samples separate.
3. Start a clock before the public call. Record the first new visible text and final validated result. [Current first-text timing](../../src/runtime/supervisor.rs) starts at dispatch and can miss preparation, queueing and startup. For final-only profiles record only the final wait. Separately time the full batch including setup, warm-up, retries and cleanup.
4. Measure peak memory over the same process set and interval in both arms. Record the measurement method. Separate loading, prompt evaluation and generation. When [Ollama counters](https://docs.ollama.com/api/chat) exist and duration is positive, divide `eval_count` by `eval_duration` in seconds for tokens per second. Leave model-only speed unknown for CLI profiles without equivalent counters. Keep cumulative usage separate from per-turn measurements.
5. Score exact recall after reload and qualified compaction, isolation after clear and concurrent cancellation. Score extraction fields and visual facts independently of schema validity. Count incomplete, incorrect and timed-out answers as failures. For throughput, divide valid answers by **all** elapsed batch minutes, including failed attempts.

### Proposed decision rule

For a promising candidate, run at least ten pairs per condition, split evenly across two batches. Record each pair's order, measurements and outcome. For a positive baseline, calculate percentage gain as `100 × (baseline − candidate) / baseline` for latency and `100 × (candidate − baseline) / baseline` for throughput. Do not substitute zero for missing measurements or discard failed trials. Report attempted and comparable pair counts, median paired gain and range, failures by reason, quality and memory costs.

Recommend a change only with at least ten comparable pairs, a positive median gain in each batch, a pooled median paired gain of at least 10% and no regression in correctness, failure rate, isolation or cleanup. A smaller pilot can guide further study. Publish negative findings and preserve existing defaults.
