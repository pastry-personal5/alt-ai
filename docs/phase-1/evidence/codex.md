# Codex App Server verification

Status: Active

Initial direct App Server probes used Codex CLI `0.172.0` and model `gpt-5.6-luna`. The [P1-M6 qualification](#p1-m6-connector-qualification) records public connector checks under the implemented tool policy. The [P1-M7 matrix](optional-capabilities.md#qualified-scope) records public schema, PNG, retained session, and compaction qualification on GPT-5.6-Luna.

- Profile `codex-app-server-r1`: authenticated CLI configuration. The server reported `readOnly` and approval policy `never` when creating and resuming the test thread.
- Command shape: `codex app-server --listen stdio:// --disable shell_tool --disable unified_exec -c 'mcp_servers={}'`. The client exchanged newline-delimited RPC records. Later [startup tests](#startup-and-mcp) found that `mcp_servers={}` doesn't turn off configured servers, so these probes don't show that MCP was off.
- Workspace: reference Mac, disposable working directory. The thread persisted to support the restart test. Prompts and the generated image were synthetic.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | In a fresh thread, the assistant text matched the expected marker and a correlated `turn/completed` reported status `completed`. | Verified |
| Streaming | `item/agentMessage/delta` carried provisional text on the matching thread and turn before final completion. The schema probe emitted five deltas and the resumed turn emitted six. | Verified |
| Cancellation | After a text delta, the client sent `turn/interrupt` with both IDs. The server acknowledged it and emitted a correlated `turn/completed` with status `interrupted`. | Provider-confirmed |
| Structured output | `turn/start.outputSchema` requested a required string property with a fixed allowed value. The terminal result was `completed` and the object matched the schema. | Verified |
| Image input | An image data URL carried a generated 32×32 PNG. The assistant matched the visible color and the turn completed. | Verified |
| Native resume | After shutdown, a new App Server process called `thread/resume` with the same thread ID and working directory. The next completed turn recovered the seeded marker. | Verified |
| Compaction | On the resumed thread, `thread/compact/start` emitted `item/completed` with `contextCompaction` and the matching terminal turn with status `completed`. | Verified |

## Startup and MCP

These checks ran on Codex CLI `0.172.0` on 2026-12-01. They didn't send any turns to a real model. However, a later trace found that Codex sends a warm-up request to the model service after `thread/start`, so the real-home checks probably did too. The [P1-M6 findings](../milestone-06-codex-app-server-findings.md) add real turns, startup traces, and filesystem MCP results. These checks support the [process and MCP policy](../../architecture.md#execution-and-data-boundaries).

### Real Codex home

Profile `codex-local-r1` was authenticated and started four MCP servers: one stdio and one HTTP server from user configuration, one from apps, and one from a plugin. These runs sent no turns. The process timings are medians of 10 runs and the readiness timings are medians of 5, each after one warm-up.

| Check | Observation |
|---|---|
| Process start through `initialize` | 41 ms |
| `thread/start` response | 40 ms for the first thread, 30 ms for the second thread in the same process |
| All MCP servers ready after `thread/start` | 1,216 ms for the first thread. On the second, two servers restarted and the last was ready after 1,231 ms. |
| `-c mcp_servers={}` | All four servers still started (one run). |
| `-c mcp_servers.<name>.enabled=false` for both user-configured servers | Both stayed off (one run). |
| `--disable apps` and `--disable plugins`, tested separately | Each turned off its own server (one run each). |
| All four overrides together, without `mcp_servers={}` | No MCP server reported starting during the 4-second check (one run). |

### Offline turn timing

These runs used temporary homes, no login, a local fake model, and a fake MCP server that took 3 seconds to start. Apps and plugins were off. Each time runs from sending `thread/start` to the model request and excludes process startup. The new-process rows are medians of 3 runs.

| Case | Time | MCP tool in the request |
|---|---|---|
| No MCP server, or `enabled=false` through `-c` or the `thread/start` config | 11–12 ms | No |
| Optional server with default settings, with or without `-c mcp_servers={}` | about 1,020 ms | No |
| `mcp_optional_startup_grace_ms=100` | 116 ms | No |
| `mcp_optional_startup_grace_ms=0` or `required=true` | about 3,100 ms | Yes |
| New thread in a warm process that had already listed the tools | 8–16 ms | Yes |

The warm-process range comes from one sequence each for stdio with lazy startup on, stdio with it off, and HTTP. A new process using the same home didn't reuse the tool list. These tests didn't cover MCP tool calls, state isolation between threads, how long tool lists stay cached, or MCP waits during real turns. The [P1-M6 findings](../milestone-06-codex-app-server-findings.md#real-turns) now cover MCP waits during real turns.

### Web search

These runs used the same fake-model setup with no MCP servers. Results are medians of 5 runs per mode after one warm-up.

| `web_search` mode | Process start through `initialize` | `thread/start` to model request | `external_web_access` in the request |
|---|---|---|---|
| Not set (read-only sandbox) | 43 ms | 12 ms | `false` |
| `disabled` | 43 ms | 12 ms | Search tool not sent |
| `cached` | 43 ms | 12 ms | `false` |
| `indexed` | 43 ms | 12 ms | `true` |
| `live` | 43 ms | 12 ms | `true` |

Web search added no measurable startup delay and worked independently of apps and plugins. In a separate check, the only child process seen was a short-lived `zsh`, which appeared in every explicitly set mode, including `disabled`. These runs didn't perform searches or measure their effect on response time, token use, or cost. Later [real turns](../milestone-06-codex-app-server-findings.md#web-search) measured the added input tokens, but didn't perform searches.

OpenAI says cached search is the default, but full-access sandbox settings default to live search. Search doesn't use the command network proxy or its domain allowlist. Treat all results as untrusted, including cached ones. See the [web search guide](https://learn.chatgpt.com/docs/web-search) and [configuration basics](https://learn.chatgpt.com/docs/config-file/config-basic).

## P1-M6 connector qualification

The reference was Codex App Server `0.172.0` on macOS 27.2.1 arm64, using the owner-selected Codex home, `gpt-6.2-sol`, and low effort except for the explicit `xhigh` turn. The owner requested `gpt-5.6-luna` as a second model for tool-policy comparisons. All prompts and filesystem data were synthetic. The campaign retained one external ledger, raised from 120 to 190 reservations with owner approval. Standalone probes and priming turns used the same ledger. No model-connection warm-up was charged as a `turn/start`.

### Tool catalog and root cause

With the original launch, the selected home returned zero tools and resources on its disabled MCP inventory entries. Despite that, both models completed at least one `codex.list_mcp_resources` call in tools-off mode. The reference model also reported `codex.list_mcp_resource_templates`. The connector observed `ToolViolation` and requested interruption. Both model catalog entries set `tool_mode` to `code_mode_only`. The reference implementation prefers the model's declared mode and registers resource handlers in that mode even when there are no enabled servers. [Model mode selection](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/src/tools/mod.rs#L63-L83), [resource handler registration](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/src/tools/spec_plan.rs#L1260-L1280).

A disposable direct-mode catalog removed the reported resource calls. Inspecting Codex's request metadata then identified goal tools, deferred agent tools, and deferred tool discovery. The final override disables those capabilities, the model's patch capability, and other built-in tool flags. The resulting loopback captures used the real App Server and the selected models' exact catalog entries, with a dummy credential in a temporary home. We enabled `features.tool_registry.turn_metadata_includes_tool_info` for inspection. Each capture inspected both hosted tool fields and the Responses Lite `tool_namespaces_info`, which records directly exposed and deferred tools. These control probes used the same launch policy with a loopback endpoint. Live connector runs used the owner-selected home.

| Model | Tools-off request | Cached search request |
|---|---|---|
| `gpt-6.2-sol` | No hosted specs or tool namespaces | Only `web.run` |
| `gpt-5.6-luna` | No hosted specs or tool namespaces | Only `web.run` |

Remote control reported `disabled` during policy probes. The trusted hook positive and disabled controls are recorded in the [planning findings](../milestone-06-codex-app-server-findings.md#owner-requested-checks). The final public policy test passed on both models. `gpt-6.2-sol` reported 27,644 input and 73 output tokens for cached search and 13,787 input and 6 output tokens with tools off. `gpt-5.6-luna` reported 21,650 input and 76 output tokens for cached search and 9,872 input and 71 output tokens with tools off.

### Filesystem server

Installed `@modelcontextprotocol/server-filesystem` `2.4.1` with `npm ci --ignore-scripts --no-audit --no-fund` in a separate test directory. npm recorded the package integrity from the [pinned package check](../milestone-06-codex-app-server-findings.md#filesystem-server-241). The test lockfile SHA-256 was `b0d562042c5d414392a124c9ac6308bdc4a2a57608e588f39c39c9ccf5ef3b49`. Node was `26.8.1`.

The direct server test offered an outside directory through MCP Roots, confirmed all ten read-only tools and no write tools in the inventory, checked text and binary file reads through tools and resources in both allowed directories, and observed failures for outside absolute, traversal, encoded resource traversal, and symlink paths. Write and edit calls returned errors and the file state stayed intact. The connector uses the narrower `read_text_file` and `read_media_file` pair. It also accepts scoped resource reads, which do not emit tool events.

### Campaign commands

Set `ALT_AI_CODEX_BIN`, `ALT_AI_CODEX_HOME`, `ALT_AI_CODEX_MODEL`, `ALT_AI_CODEX_TURN_LIMIT=190`, and `ALT_AI_CODEX_TURN_LEDGER`. For the filesystem cases, set `ALT_AI_CODEX_FILESYSTEM` to the installed executable. Initialize the external shared ledger with the exact line `alt-ai P1-M6 turn ledger v1` followed by a newline. Keep that file for every invocation in the campaign.

Run `cargo test --test codex_live <name> -- --ignored --nocapture --test-threads=1` with a named test from the [live plan](../milestone-06-codex-app-server-architecture.md#task-8-live-checks-and-documentation). The timing test checks there are at least 60 slots remaining. Retain the ledger even after failed attempts. The budget covers reservations, including failures before provider inference.

### Live reruns

The final text and cancellation test passed including readiness, streaming, and `xhigh`. The three single turns each reported 13,767 input and 12 output tokens. The parallel turn that completed reported 13,768 input and 13 output tokens. The cancelled peer reported no token counts.

An earlier attempt immediately after the final catalog change hit the provider rate limit during the last filesystem resource turn and during the following text attempt. A later filesystem attempt ended at the no-progress deadline before receiving any text. The tests retain those reservations. The account readiness endpoint reported ordinary usage available before the final rerun. The campaign closed with 190 reservations and zero rejected reservations. The total includes 22 standalone probes, 120 timing and priming attempts across both configurations, and 48 other qualification attempts.


The final reference run passed all six named live tests. The cached-search tests observed `web_search` finish through the connector. Both allowed file-read tools finished successfully in the workspace and an extra directory. In a single resource turn the reference model returned both independently generated text markers with no file-tool event or approval request. Isolation verified a fresh conversation on a reused process, and independent PID checks confirmed that the Codex process and its MCP helper stopped after cancellation and after connector drop.

| Final scenario | Observed input tokens | Observed output tokens |
|---|---|---|
| Two text-file tool turns | 18,296 and 18,291 | 108 and 103 |
| Two media-file tool turns | 18,333 and 18,334 | 90 and 91 |
| Two text resources in one turn | 37,409 | 220 |
| Reuse isolation prime and follow-up | 13,782 and 13,784 | 18 and 7 |
| Cleanup after cancellation, then clean turn and connector drop | Unreported and 9,023 | Unreported and 9 |

### Time to first text

Each pair used a fresh connector for the new-process turn and a priming turn on a separate connector for the reused-process turn. The test alternated which measured case ran first and asserted the worker reuse log. The clock started just before `run_once`. Both model and effort stayed fixed at `gpt-6.2-sol` and low.

| Pair | Filesystem off, new / reused / saving (ms) | Filesystem on, new / reused / saving (ms) |
|---|---|---|
| 1 | 3403 / 2903 / 500 | 3106 / 2403 / 703 |
| 2 | 2895 / 1945 / 950 | 3257 / 2638 / 619 |
| 3 | 3224 / 2209 / 1015 | 3065 / 2203 / 862 |
| 4 | 3003 / 2010 / 993 | 2941 / 2104 / 837 |
| 5 | 3693 / 4390 / -697 | 3088 / 2084 / 1004 |
| 6 | 3035 / 2156 / 879 | 3398 / 2817 / 581 |
| 7 | 3234 / 2157 / 1077 | 3320 / 1896 / 1424 |
| 8 | 3992 / 2146 / 1846 | 3071 / 2403 / 668 |
| 9 | 3519 / 2268 / 1251 | 3160 / 2368 / 792 |
| 10 | 5016 / 2741 / 2275 | 3123 / 2979 / 144 |


The median saving was **1,004 ms** with filesystem access off, with a range of −697 to 2,275 ms. It was **747.5 ms** with filesystem access on, with a range of 144 to 1,424 ms. The off condition passed the 250 ms gate. The earlier catalog's medians were 1,015 ms off and 722 ms on. That campaign used 60 reservations and is retained for comparison.

The revised timing run used 40 measured turns and 20 priming turns. The 30 turns with filesystem access off reported 413,010 input and 360 output tokens. The 30 turns with filesystem access on reported 270,780 input and 360 output tokens. Provider usage for automatic connection warm-ups was unavailable separately.

## P5-M7 requalification

On 2026-12-17, Codex App Server `0.178.0` passed `codex_retained_live` with `gpt-5.6-luna`. The run covered marker recall across processes, recall after compaction, isolation after clear, and cancellation with cleanup. Retention and compaction now apply from `0.172.0` through later `0.x` versions, like one-shot schema and image input. [P5-M7](../../archive/phases/phase-5/milestone-07-connector-requalification-overview.md)

## Image size limits

Recorded on 2026-12-17 from the Codex `rust-v0.178.0` source and the OpenAI vision guide. No oversized image was sent through Codex to observe the resize.

| Layer | Bytes | Dimensions | Over the limit |
|---|---|---|---|
| alt-ai | `Limits::request_bytes` bounds the `turn/start` frame. The 4 MiB default leaves just under 3 MiB per image after base64. | None | Rejected before dispatch |
| Codex `0.178.0` | 1 GiB decoded, described in the source as a sanity guard | Longest side 6000 px and 10,000 patches of 32×32 px | Resized, keeping the aspect ratio |
| OpenAI API, `gpt-5.6-luna` | 512 MB per request and up to 1,500 images. No per-image limit is stated. | Original dimensions up to 65,535 px per side, and at most 30,000 patches | Rejected over 30,000 patches |

alt-ai sends the image as a data URL with no `detail` value. Without a detail value Codex would use high detail, which allows 2048 px and 2,500 patches. In `0.178.0` the stable `unified_image_budget` feature is on by default. It switches to original detail for models that report `supports_image_detail_original`, and the Codex model cache reports this for `gpt-5.6-luna`. The Codex limit therefore keeps the API's 30,000-patch rejection out of reach on this route. For example, a 5712×3213 photo has about 18,000 patches, so Codex resizes it to roughly 4250×2390 before upload. Turning off `unified_image_budget`, or using a model without original detail, restores the 2048 px high-detail limits. [Codex image limits](https://github.com/openai/codex/blob/rust-v0.178.0/codex-rs/utils/image/src/lib.rs) · [Detail selection](https://github.com/openai/codex/blob/rust-v0.178.0/codex-rs/core/src/image_preparation.rs) · [OpenAI image input requirements](https://developers.openai.com/api/docs/guides/images-vision)
