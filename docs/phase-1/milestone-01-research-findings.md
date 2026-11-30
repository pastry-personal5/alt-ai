# P1-M1 — CLI AI connector findings

Status: Archived

Compares local CLI integration surfaces for Qwen Code, Claude Code, and Codex. The interface below is a candidate for P1-M2, with evidence and remaining validation recorded at the end.

## Prior art

The Apache-2.0 Rust crate at `~/work/gu/src-tauri/crates/agent-connectors/` was reviewed at GU revision `02d5a9f`. Its public `Connector::check` probes the executable, version, and applicable login status. `Connector::run` takes a profile, model and effort, prompt, and text or JSON Schema output mode. It emits synchronous lifecycle events and provisional text deltas, then returns a final result or typed failure with a process report. See `README.md`, `src/lib.rs`, and `src/protocol.rs` in that crate.

Its useful patterns include explicit executable overrides and captured PATH, allowlisted child environments and provider homes, stdin prompt delivery, private scratch directories, bounded records and total output, deadlines, and cancellation with process-group cleanup. Provider adapters own argument construction and decode their own event formats. A fake CLI tests failure, cleanup, and cancellation independently of credentials, alongside versioned NDJSON fixtures. See `src/{launch,process,runtime,output}.rs` and `tests/{consumer.rs,process.rs,fixtures/agent/}`.

Each run uses a disposable working directory. Qwen disables chat recording, Claude sets `--no-session-persistence` and `--disable-slash-commands`, and Codex sets `--ephemeral`. The public result carries no resumable handle. A session connector needs an explicit, stable workspace and profile, with scratch files kept separately. A bidirectional transport also needs supervision that keeps stdin open, correlates requests with events, and distinguishes a finished turn from a finished process. See `src/{qwen,claude,codex}.rs`.

## Basic functionality

| Connector | One-shot transport and result | Session transport and cancellation |
|-----------|------------------------------|------------------------------------|
| Qwen Code | Stdin text with `--output-format stream-json`. Capture `session_id`, partial events when requested, and the terminal `result` and process status. `--json-schema` uses a synthetic structured-output tool. | Resume a recorded session by explicit `--resume <id>` in the same project. For persistent communication, compare `qwen --acp` with bidirectional stream JSON, which Qwen documents as an SDK integration surface under construction. ACP provides `session/new`, capability-gated `session/load`, `session/prompt`, `session/update`, and `session/cancel`. [Qwen headless mode](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/) · [ACP session setup](https://agentclientprotocol.com/protocol/v1/session-setup) · [ACP prompt turn](https://agentclientprotocol.com/protocol/v1/prompt-turn) |
| Claude Code | `claude -p` with `--output-format stream-json` and `--verbose`. Capture the init `session_id`, optional partial events, and a terminal `result`. The CLI accepts `--json-schema` and reports structured output in the result. | Resume a persisted session by explicit `--resume <id>`. Stream JSON input and output are available for a reusable process. Anthropic documents interruption for its streaming Agent SDK client. Verify raw CLI interruption and use supervised process cancellation for a subprocess-per-turn adapter. [Claude CLI reference](https://code.claude.com/docs/en/cli-reference) · [Programmatic Claude Code](https://code.claude.com/docs/en/headless) · [Agent SDK streaming input](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode) |
| Codex | `codex exec --json -` reads stdin and emits JSONL. Capture `thread.started.thread_id`, completed agent message items, and the terminal turn event. `--output-schema` takes a schema file, and `--output-last-message` can capture the final text. Exec message items provide coarser progress than app-server text deltas. | Resume a saved thread by `codex exec resume <id>`. For typed session control, use `codex app-server` over stdio with `initialize` / `initialized`, `thread/start` / `thread/resume`, `turn/start`, message deltas, `turn/completed`, and `turn/interrupt`. Correlate events by thread and turn IDs. App-server accepts an output schema on a text turn. [Codex CLI reference](https://learn.chatgpt.com/docs/cli/reference) · [Codex App Server](https://learn.chatgpt.com/docs/app-server) |

Local preflight can resolve the binary and probe its version under the selected profile. The prior crate uses `claude auth status` and `codex login status`. Qwen preflight in that crate attests only to local readiness. Expose unknown auth status where the transport cannot establish it. Carry the selected model through the adapter, and validate reasoning effort and schema support per transport. For every transport, keep provisional output separate from final output and surface terminal protocol failure, process exit, timeout, and cancellation explicitly.

## Context management

**Compact** asks the provider to summarize or otherwise compress the model-visible conversation in the current session. It can lose details and can use a model call. Automatic compaction remains provider-managed. A client can expose a typed automatic event where the transport identifies it. Token counts belong to the provider and can be partial or estimated.

**Clear** starts a fresh model conversation and returns a replacement handle. The proposed operation keeps the previous session and files intact. The caller can keep displaying the old transcript and switch the active handle after fresh session creation succeeds. Project instructions, workspace files, and provider memory may still contribute context under the selected profile. Clearing the terminal and deleting persisted history are separate operations.

| Connector | Manual compact and completion evidence |
|-----------|---------------------------------------|
| Qwen Code | `/compress` is the native command. Installed 0.26.4 code declares interactive, headless, and ACP handlers. Its ACP path emits `session/update` with `update._meta.contextCompression` progress and a `phase: "done"` marker with token counts on success. Use an ACP prompt and require the structured completion signal plus the prompt terminal response. Headless command output needs its own verification. [Qwen commands](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/commands.md) · [ACP slash commands](https://agentclientprotocol.com/protocol/v1/slash-commands) · [Qwen maintainer's ACP compaction notes](https://github.com/QwenLM/qwen-code/issues/4514) |
| Claude Code | Anthropic documents sending `/compact [focus]` through the Agent SDK with prior history. A `system` message with subtype `compact_boundary` confirms compaction. The documented successful no-op may have no boundary. Verify this behavior for direct `claude -p --resume <id>` streaming on the supported CLI versions before advertising it. The prior crate's slash-command suppression must be accounted for. [Claude Agent SDK skills](https://code.claude.com/docs/en/agent-sdk/skills) |
| Codex | App-server has `thread/compact/start`. The immediate `{}` acknowledges the request. Wait for the correlated `contextCompaction` item lifecycle and successful `turn/completed`; surface the final error or interrupted state if it fails. The TUI has `/compact`. Manual compaction through `codex exec` lacks a verified control path. [Codex App Server](https://learn.chatgpt.com/docs/app-server#trigger-thread-compaction) · [Codex developer commands](https://learn.chatgpt.com/docs/developer-commands?surface=cli) |

The same clear contract has a direct mapping for each connector:

- **Qwen Code** has native `/clear` with `/reset` and `/new` aliases. For the proposed interface, call ACP `session/new` or start a new headless invocation without resume. The CLI has automatic compression, but its trigger and event coverage need testing in the selected transport. [Qwen commands](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/commands.md) · [Qwen headless mode](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/)
- **Claude Code** has `/clear` and automatically summarizes near the context limit. Start an independent `claude -p` session without `--continue` or `--resume` and capture its new ID. [Claude Code troubleshooting](https://code.claude.com/docs/en/troubleshooting) · [How Claude Code works](https://code.claude.com/docs/en/how-claude-code-works) · [Agent SDK sessions](https://code.claude.com/docs/en/agent-sdk/sessions)
- **Codex** exposes fresh chat in the TUI via `/new` or `/clear`. Use `thread/start` for the new app-server handle, or a fresh `exec` invocation. The `model_auto_compact_token_limit` setting controls the input token threshold for automatic compaction. Verify how the selected transport reports its occurrence and trigger. [Codex developer commands](https://learn.chatgpt.com/docs/developer-commands?surface=cli) · [Codex App Server](https://learn.chatgpt.com/docs/app-server) · [Codex configuration reference](https://learn.chatgpt.com/docs/config-file/config-reference)

## Candidate Rust interface

| Operation | Proposed contract |
|-----------|-------------------|
| `check(profile)` | Report executable and version, auth readiness where observable, and supported capabilities for this CLI version and transport. |
| `run_once(profile, request)` | Run an isolated request with text or JSON Schema output, provisional events, cancellation, and a final result. |
| `start_session(profile, workspace, options)` / `resume_session(handle)` | Create or explicitly reopen a conversation. Bind the opaque handle to provider, transport, profile, workspace, and persistence policy. Some CLIs allocate a native ID on the first turn, so the public handle can precede native allocation. |
| `send_turn(session, request)` | Stream ordered lifecycle events and provisional text. Return final output, optional usage, and a typed terminal status. Serialize mutations within a session. |
| `cancel_turn(session, turn_id)` | Request cancellation through the transport when available, then wait for a terminal state. A one-shot adapter can stop its supervised process. |
| `compact(session, options)` | Run while idle. Return `Compacted`, `NoChange` where the provider identifies a no-op, or a typed error. Make support for manual compact, focus instructions, and observable automatic events explicit. |
| `clear(session)` | Create a fresh conversation with the same settings and return a replacement handle. Leave the old handle usable where its persistence policy permits. |
| `close_session(session)` | Release connector resources. Closing a session retains any provider-managed transcript it saved. |

Keep one-shot and session use cases available at the same API level. Use Qwen ACP, Claude headless streaming with explicit resume, and Codex app-server as the first session candidates to validate. Keep slash command dispatch inside adapters that use it for context control. Test how ordinary prompts beginning with `/` pass through each transport. After a timeout or disconnect on a state-changing request, classify the outcome as uncertain where completion cannot be established. Reconcile the previous request before retrying it. Capability checks should account for provider, version, transport, and profile policy.

## Evidence and P1-M2 verification

Local `--version` and `--help` checks covered Qwen Code **0.26.4**, Claude Code **2.1.332**, and Codex **0.172.0**. The prior crate's fixtures cover Qwen **0.26.4**, Claude **2.1.319**, and Codex **0.167.0** for one-shot success and failure. With isolated temporary provider homes, Qwen ACP initialized and advertised `loadSession`, then rejected `session/new` with code `-32000` in the unconfigured profile. Inspection of the installed Qwen bundle established the compression marker shape. Codex app-server initialized and created an ephemeral thread without a model request. Its locally generated protocol schema includes the compact and interrupt methods and `contextCompaction` item type. The Codex exec flag `--ignore-user-config` was rejected by the installed app-server, so transport-specific configuration matters. No authenticated model requests were made.

Before selecting the transports and promising capabilities in P1-M2:

1. Use an isolated workspace and profile per provider. Send a synthetic marker in one turn, then check second-turn recall in the same session and after explicit ID resume across process restart. Include wrong-workspace and wrong-profile cases.
2. Compact an idle session with enough prior turns. Capture a sanitized trace with the provider's structured completion marker and terminal status, then check continuation and resume. Also test insufficient history, an active turn, timeout after acceptance, and automatic compaction observability.
3. Clear the active conversation, verify the new handle and fresh conversation, then reopen the previous saved handle. Inspect native IDs and protocol state alongside the synthetic marker check.
4. Run offline fixtures for split records, unknown events, missing terminals, cancellation, and cleanup. Confirm text versus JSON Schema results, tool and permission policy on each session transport, and separation of scratch paths from the stable workspace.

P1-M2 carried these findings into the [public contract](../architecture.md#public-contract) and [versioned live evidence](evidence/README.md), which records qualifying Qwen ACP completion and resume, Codex App Server compaction, and the scope of Claude print-mode capabilities.
