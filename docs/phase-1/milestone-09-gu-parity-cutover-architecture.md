# P1-M9 — GU parity and cutover architecture plan

Status: Done

Map GU's CLI agent workflows to the `alt-ai` public API, close or dispose of each gap, and switch GU in one change. GU's `AgentRunner` port, prompt assets, validators, and job layer stay as they are. Only the CLI backend underneath changes.

## GU baseline

These findings come from a read-only check of GU at revision `02d5a9f` on 2026-12-03. Confirm them again at the cutover base.

A second read-only check at `dba0038fdf84d122528a6d3efc06ebc986a38c8f` found only P1-M48 documentation changes since that baseline. `engine.rs` sends the rendered task and the selected output contract to `agent-connectors`, whose `run` writes the task bytes to stdin. `PromptAction::of` has three branches and maps paragraph review through `Mode::Chat`, so the review assets with `model: default` are outside dispatch at this revision.

| Action | GU mode | Output | Streaming | Validation in GU |
|---|---|---|---|---|
| Chat, also used by paragraph review | `Mode::Chat` | Text | Provisional deltas | Non-empty UTF-8, `validate_reply` |
| Generate candidate | `Mode::Candidate` | `GENERATION_SCHEMA` | None | `structured != Some(false)`, `validate_generation` |
| Illustrated | `Mode::Illustrated` | `ILLUSTRATED_SCHEMA` | None | `validate_illustrated_detailed` |

- Each run sends one rendered prompt on stdin. GU sends no system messages, so the P1-M6 finding still holds.
- The asset pins are: Codex `gpt-5.6-luna` with effort `medium`, Claude `claude-sonnet-4-6` with effort `low`, and Qwen `qwen3.6:35b-a3b` with effort `not-applicable`. All three actions use the same pin for each provider.
- The `review-paragraph` assets use `model: default`, but `PromptAction` has no review action. `alt-ai` requires a non-empty `Profile::model`. If one of these assets is dispatched at the cutover base, map it to an explicit model.
- `engine.rs` calls `agent_connectors::Connector::{check, run}` synchronously. It passes a polled `&dyn Fn() -> bool` for cancellation and a borrowed `EventSink`. GU's API runs agent work on Tokio `spawn_blocking` threads.
- `agent_connectors::{process, runtime, select_executable}` also serve the Apple adapter, `image.rs`, and `config.rs` (D4).

| Provider | GU launch today | `alt-ai` 1.0.0 |
|---|---|---|
| Codex | `codex exec --json --ephemeral --ignore-user-config --ignore-rules --sandbox read-only`. Schema goes through `--output-schema`, effort through `-c`. Requires `>= 0.167.0`. | App Server over stdio with ephemeral threads, a warm pool, and tools off. One-shot schema and the effort enum are qualified. |
| Claude Code | Print mode with `--tools ""`, `--setting-sources ""`, `--strict-mcp-config`, `--disable-slash-commands`, and `--no-session-persistence`. Adds `--json-schema` and `--effort`. Requires `2.1.x`. | The same print mode and tools-off isolation. No effort is sent, and schema is disabled. |
| Qwen Code | Headless stream JSON with `--safe-mode`, `--max-tool-calls 0`, and `--chat-recording=false`. Adds `--json-schema`. Requires `0.26.x`, so the installed 0.28.4 fails GU's version gate. | Stock ACP with `--safe-mode`, `--approval-mode default`, and `--chat-recording=false`. Qwen's default tools apply, and schema is unqualified. |

## Parity matrix

Close Codex and Claude cells with GU live evidence or a recorded owner disposition. Close Qwen cells with offline coverage under the GPU exemption or a recorded owner disposition. Keep the initial gaps here and link the eventual acceptance evidence by workflow. The [parity results](milestone-09-gu-parity-cutover-overview.md#parity-results) record how each cell closed.

| Workflow | Codex | Claude Code | Qwen Code |
|---|---|---|---|
| Chat text and deltas | Qualified | Qualified. Effort is lost (D2). | Qualified. Tool posture changes (D3). |
| Generate candidate (schema) | Qualified one-shot schema. Confirm that `alt-ai` validates locally against `GENERATION_SCHEMA`. | Disabled (D1, D2) | Unqualified (D1, D3) |
| Illustrated (schema) | Same as Generate candidate, with `ILLUSTRATED_SCHEMA` | Disabled (D1, D2) | Unqualified (D1, D3) |
| Profile check | Version and login | Version and auth status | Initialization only. Auth stays unknown, as in GU today. |
| Cancellation | Provider-confirmed | Provider-confirmed | Headless SIGINT exits locally. GU must preserve its cancellation behavior while recording an uncertain provider outcome when the CLI sends no terminal. |
| Version policy | GU requires at least 0.167.0. The tools-off client uses App Server readiness. Optional modes have their own scoped version. | GU requires `2.1.x`. The client checks version format and auth for ordinary text. Schema has a scoped version. | GU requires `0.26.x`. Stock ACP readiness accepts the tested `0.28.4` protocol and CLI. The cutover route's policy depends on D3. |

## Adapter design

Replace the `Backend::Cli` path in GU's `diary-infrastructure/src/agent/engine.rs` and the `connector` field of `Host`. Keep `Adapter`, `run_logged`, `Diag`, the prompt catalog, the validators, and the Apple backend.

### Runtime and calls

- `Host` owns one `alt_ai::Client` and one dedicated Tokio runtime with I/O and time enabled. Start the runtime on a dedicated thread with a drive loop so a single-thread runtime also polls idle workers between calls. Avoid dropping or blocking on the runtime directly from a GU Tokio thread.
- A sync call submits `client.run(profile, request)` to the runtime. Use a bounded bridge for provisional events and a separate terminal result path. Keep cancellation independent of event delivery and maintain phase and delta ordering when draining before validation. The caller thread loops on `recv_timeout`, delivers events to its borrowed `EventSink`, and polls `cancelled()`. When `cancelled()` first returns true, it signals the task. Retain the signal during admission and call `Operation::cancel` as soon as a handle exists. Poll even while events are flowing. The caller never blocks on the runtime itself, so the same code works on a plain thread and on a `spawn_blocking` thread.
- Use the poll interval of GU's current supervisor. At shutdown stop admitting work, signal and reconcile in-flight operations, then drop the client while the runtime can still clean up idle workers. Verify that runtime termination and workspace cleanup follow worker exit under the bridge's real shutdown path. If client drop supplies insufficient completion evidence, close the lifecycle gap before cutover.

### Profiles and requests

- Build an `alt_ai::Profile` for each run. Set `id` to the GU alias, `revision` to `ProfileTable`'s generation, and `model` to the asset pin. Read the entry and generation from the same table snapshot so a concurrent configuration reload cannot pair an old login or executable with a new revision.
- Build `CliConfig` with these fields:
  - `executable`: resolve the GU override or provider name with GU's existing `select_executable`, preserving overrides relative to the captured launch directory. Pass the resolved absolute path.
  - `search_path`: reuse the absolute entries GU passes to CLI children, with the selected executable's directory first and GU's system directories last. `CliConfig` requires absolute search entries.
  - `workspace`: a stable private directory for each GU profile. Prepare the initial entries at host start and provision newly added or changed entries on first use after configuration reload. Allocate a fresh directory when an alias is reused for a different entry. Keep it outside the paths `sweep_stale_runs` deletes and outside every login path. `alt-ai` keys Codex worker reuse on the whole connector configuration, so a per-run directory would prevent reuse. Keep retired directories until their workers have exited.
  - `login_home`: the host `HOME`.
  - `environment`: `USER` for Claude, `CLAUDE_CONFIG_DIR` set from `profile_home` (`alt-ai` drops the default), and `QWEN_HOME` set from `profile_home`.
  For Codex, set `CodexConfig::home` from `profile_home`.
- Map GU's inactivity to `no_progress`, wall to `wall_time`, record size to `record_bytes`, and the result bound to `result_bytes`. Apply the total output bound through `wire_bytes` and test it with the new protocol framing. Check the end-to-end stop and cleanup deadlines separately, since the old grace and drain timers measure different intervals.
- Send one `Role::User` message with the rendered prompt. Use `OutputMode::Text` for chat. For the other two actions, use `OutputMode::JsonSchema` with the parsed schema constant. Codex gets its effort from the asset. Claude effort depends on D2.
- Include a synthetic diary prompt with an email address and a reference to an existing fixture in the parity checks. Use Claude's verified literal-input route on CLI 2.1.334 and the separately built Qwen literal-input executable. Verify that the model receives the original text without the fixture contents. [Claude probes](evidence/claude-code.md#p1-m9-schema-and-effort-preflight) · [Qwen probes](evidence/qwen-code.md#headless-fallback-evaluation).

### Events, outputs, and errors

- Emit `StartingAgent` before `client.run`, `WaitingForOutput` once it returns an `Operation`, and `ReceivingOutput` on the first `Text` or `Progress`. Emit `Delta` for `Text` in chat only, then `ValidatingOutput` once the outcome arrives. Count `Tool` events in diagnostics and don't forward them.
- For a `Completed` outcome, pass the serialized `structured` value for schema actions, or `text` for chat, to GU's unchanged validators. Treat a present `structured` value as `structured: Some(true)`.
- Map `alt_ai::Error`, `FinalStatus`, and `Diagnostic` to `AgentErrorCode` and `Reason` in one table, with a test for each row. Keep GU's own cancellation reasons: lease end, shutdown, and cancelled before start. Some `AgentDetail` fields have no `alt-ai` source: exit number, escaped descendants, and init mismatch. Leave those absent rather than inventing values, and update `agent_diagnostics.rs`.
- Use GU's existing executable selection to distinguish missing binaries from other local configuration failures. `CheckReport` collapses resolution errors into `configuration: Failed` and has no dedicated unsupported-version reason. Map version failures only from observable evidence and record a disposition for any lost distinction. Keep auth unknown compatible with Qwen's initialization-only readiness. Preserve GU's `HostBusy` classification.

## `alt-ai` changes

The owner approved the Claude schema and Claude effort work, and probes for Qwen schema and tools-off. The owner then reviewed the probe results and chose the separate literal-input headless route. See the [overview](milestone-09-gu-parity-cutover-overview.md#decisions-before-implementation).

- **Claude schema (D1a):** when a tools-off profile requests `JsonSchema`, admit only the built-in `StructuredOutput` tool, and validate locally as Codex does. Add an offline fixture from a sanitized probe and live evidence on Claude Code 2.1.334 with `claude-sonnet-4-6`. Update the [optional capability evidence](evidence/optional-capabilities.md).
- **Qwen schema (D1 fallback):** select a separate headless profile for GU. Qualify the CLI's native schema launch with both GU schemas. Require a complete headless terminal, a successful process exit, and local validation through the shared runtime.
- **Claude effort (D2a):** add the option and the `--effort` argument. Document the source break in the user guide's [API migration](../user-guide.md#api-migration) section.
- **Qwen tools-off (D3 fallback):** start from GU's `--safe-mode`, `--max-tool-calls 0`, and no recording. Prove the installed headless CLI blocks ordinary tool execution and still allows its schema output mechanism. Keep policy and capability evidence separate from ACP. Use a synthetic loopback tool call with a positive control to distinguish an unavailable tool from an unexercised tool.
- **Qwen literal input:** build the separately versioned executable using the pinned official 0.28.4 portable distribution and [build script](../../scripts/build-qwen-literal.py). Install it separately and select its launcher through GU's executable override. The headless connector verifies the build before dispatch. Qualify this build with the GU schemas, literal-input cases, zero-tool controls, streaming, and cancellation.
- Set the manifest and lockfile version to `1.1.0` and keep the package private. Adapt the [P1-M8 package steps](milestone-08-release-qualification-architecture.md#package-verification-and-gu-handoff) to the new version, rerun the connector baselines and affected live rows, and record the new candidate. Record carried-forward optional evidence only where the tested version, model, policy and behavior still apply. The GU Qwen live exemption applies to downstream parity. Run the package Qwen baseline under the existing release policy and record any requested exemption separately.

## Verification

- **GU offline:** drive the real client with fake executables that replay sanitized records. Cover GU's mappings, the thread bridge, cancellation, and shutdown cleanup. Exercise a profile reload that adds or changes an alias, and verify the new snapshot gets the matching login, executable and workspace. Remove `agent_{claude,codex,qwen}.rs`, the exec and headless fixtures, and `fake_cli` uses that only those tests need.
- **GU live:** rerun GU's env-gated live tests (`DIARY_{CODEX,CLAUDE}_LIVE` and `DIARY_CHAT_LIVE`) through the new adapter. Add a candidate case and an Illustrated case for each provider that has schema in scope. There is no ceiling, but record the request count. Qwen live tests stay exempt because of GPU throttling.
- **Gates:** run GU's full gate on the cutover revision. If `alt-ai` changed, run its [standard Cargo gate](../contribution-guide.md#required-validation).

## Sequence

1. Record D1 through D6 and the GU milestone or approval. Confirm the [baseline](#gu-baseline) at the cutover base.
2. Make the approved `alt-ai` changes and run the Qwen probes, then produce and qualify the `1.1.0` artifact.
3. On a GU branch, vendor the archive per D5, exclude it from the GU workspace, and check that GU's gate doesn't build `alt-ai` as a member. Then add the bridge, mappings, and offline tests.
4. In the same branch, delete the replaced provider modules and their tests and fixtures per D4. Update the version script, architecture test, prettier ignore list, and third-party notices.
5. Run GU's gate and the live parity run, and fill in the [parity matrix](#parity-matrix).
6. Land the branch as one cutover change. Confirm that reverting it restores a building parent. Update docs and hand off to P1-M10.
