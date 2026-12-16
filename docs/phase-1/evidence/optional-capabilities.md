# P1-M7 optional capability evidence

Status: Active

Records the Phase 1 native-session and optional capability checks on the reference host. See the [support matrix](README.md#optional-capability-evidence) for later qualifications. The [live tests](../../../src/runtime/tests/optional_live.rs) use synthetic content and disposable workspaces. The owner authorized up to 90 inference attempts per remote provider, using GPT-5.6-Luna and Sonnet 4.6, plus local Ollama.

## Qualified scope

| Route and scope | Mode | Public API results on 2026-12-02 |
|---|---|---|
| Codex App Server `0.172.0`, `gpt-5.6-luna`, restricted catalog, tools and filesystem MCP off | One-shot schema | Completed with a correlated terminal and a locally validated object. Checked both provisional event consumption and final-only consumption. |
| Same Codex scope | One-shot PNG | The same prompt identified red and blue synthetic PNG inputs. A two-image request returned the colors in input order. |
| Same Codex scope with provider retention explicitly allowed | Retained text and compaction | A fresh thread remembered a synthetic marker after a new-process resume and after confirmed compaction. Clear created an isolated conversation. A separate retained turn reconciled a cancellation request after a streamed delta and completed cleanup. |
| Ollama `0.40.3` at `http://127.0.0.1:8186`, `qwen3.6:35b-a3b`, no credential | One user message with text followed by one PNG | Both synthetic colors tracked the corresponding pixels through the connector, with successful terminals. This supersedes the earlier PNG rejection for the reference scope. |

Codex starts a retained thread on first send because a zero-turn thread ID could not be resumed in a new process. The connector applies the same effective model, workspace, approval, sandbox, hooks, remote control, and MCP checks to retained start and resume. Compaction requires the matching turn to complete and a completed `contextCompaction` item on that turn. Provider-reported cumulative usage is omitted on retained turns.

Ollama image encoding uses the native per-message image array and restricts layout to the qualified text-then-PNG shape. Codex sends ordered inline image parts. Each route bounds the encoded request before dispatch. The Codex structured value comes from the completed final assistant item and is validated locally without external schema retrieval.

## Disabled combinations and candidates

| Candidate | Disposition and reason |
|---|---|
| All nonpersistent sessions and app-restart recovery | Deferred under the [approved session contract](../milestone-07-native-sessions-architecture.md#decisions-before-session-implementation). |
| Codex schema with image layouts outside the one-message text-then-PNG scope, schema or images in retained sessions, and tools-enabled combinations | Unqualified. The low-effort text-then-PNG exception is recorded in the [support matrix](README.md#optional-capability-evidence). |
| Claude Code retained sessions | Disabled. In the tested `2.1.334` print launch, stream control initialization acknowledged the permission mode before user input but lacked effective session model, tools, and MCP proof. No pre-input session policy check passed. |
| Claude Code schema | Disabled in 1.0.0. The P1-M9 implementation qualifies one-shot `StructuredOutput` on `2.1.334` and `claude-sonnet-4-6` with the isolated profile. The connector verifies the correlated tool result and validates the final value locally. [Authenticated evidence](claude-code.md#p1-m9-schema-and-effort-preflight). |
| Claude Code images and compaction | Deferred pending qualifying print-mode evidence. |
| Qwen Code ACP nonpersistent sessions, non-text modes and compaction | Unqualified. Retained text reload qualifies only under the [stock ACP scope in the support matrix](README.md#optional-capability-evidence). |
| Ollama schema | Unsupported on the reference endpoint and model. A direct rerun returned HTTP 501. |
| Ollama native sessions and compaction | Unsupported by the native chat route, which takes caller-managed history. |

## Release handoff

The standard Cargo gate passed with 156 offline tests. The opt-in checks above run separately.

Rerun affected rows when the observed provider version, effective model, transport, policy, or feature combination changes. Use the standard text and policy regression suites as well. Optional modes require a fresh version and model observation and a matching effective policy before sending input. Reference-only Ollama evidence applies to the configured loopback endpoint and model in the matrix.

```sh
ALT_AI_CODEX_BIN="$(command -v codex)" ALT_AI_CODEX_HOME="$CODEX_HOME" \
  cargo test --lib optional_live::codex_ -- --ignored --test-threads=1
cargo test --lib optional_live::ollama_images_live -- --ignored
```
