# P1-M7 — Native sessions and optional capability architecture

Status: Active

The request and session APIs use evidence for the exact execution mode. The [qualification record](evidence/optional-capabilities.md) lists final dispositions and the tested connector scopes.

Implementation steps record the source layout and API at the time of this milestone. For the current modules and public contract, see [Software architecture](../architecture.md). For renamed APIs and selector changes, see [P1-M13](milestone-13-refactoring-architecture.md).

## Route candidates

| Route and baseline | Native session | Confirmed compaction | Structured output | Image input |
|---|---|---|---|---|
| [Codex App Server](evidence/codex.md), P1-M6 done | Candidate for retained `thread/start` and `thread/resume` across processes. Nonpersistent continuation needs its own proof. | Candidate via `thread/compact/start`, a `contextCompaction` item, and a matching completed turn. | Candidate via `turn/start.outputSchema` and the final assistant value. | Candidate via an inline data URL from caller bytes. Start with PNG. |
| [Claude Code print mode](evidence/claude-code.md), P1-M5 done | Candidate via explicit session ID and `--resume` with persistence enabled. Prove the open, first-send, and resume semantics under the qualified launch. | Keep disabled pending a correlated print-mode completion trace. | Candidate via `--json-schema` and the terminal structured value. | Keep disabled pending a direct byte-input probe on the selected route. |
| [Qwen Code ACP](evidence/qwen-code.md), stock ACP text qualified | For capability qualification, probe `session/load` under the stock ACP launch policy. | After ACP text qualification, probe `/compress` with a scoped `contextCompression` completion marker and matching successful prompt response. | Keep disabled pending ACP evidence. | Keep disabled pending ACP evidence. |
| [Ollama native chat](evidence/ollama.md), P1-M4 done | Unsupported. Callers supply history in each request. | Unsupported. | Direct probe returned HTTP `501` for the reference configuration. | The reference configuration rejected the PNG despite advertised vision. |

Repeat candidate probes under the final launch and policy. The initial Codex probe left configured MCP unresolved. Claude's early schema and resume probes used a different version and launch. Qwen's early ACP traces predate its final policy. Use the [reference model](../product-scope.md#decided--ask-before-changing) and an authorized endpoint for any Ollama recheck. Treat rejected Ollama requests as evidence for the recorded configuration.

## Decisions before session implementation

The owner approved the following session contract for 1.0.0. See the [Phase 1 changelog](changelog.md).

| Decision | Proposal and alternatives | What the choice determines |
|---|---|---|
| Handle lifetime and ownership | The owner chose opaque in-memory handles bound to the originating connector runtime and its clones for 1.0.0. A retained session can survive provider-process replacement where verified. | Verify clone resume and reject an independent connector before contacting the adapter. |
| Process lifetime | Qualify retained sessions with one CLI process per operation where reload is proven. Defer dedicated processes and nonpersistent continuation. | Verify provider-process replacement, resume, clear, timeout, and cleanup. |

`SessionOptions::persistent` authorizes provider retention and exposes a handle in memory. Codex saves history in its configured state directory. The adapter confirms that the thread is non-ephemeral on creation and resume. Require profile opt-in for a mode that retains history. Provider-process restart and application restart are separate acceptance cases.

## Shared runtime and evidence

| Area | Existing behavior and planned change |
|---|---|
| [Public API](../../src/api) and [profile identity](../../src/profile.rs) | Reuse `Request`, `Part::Image`, `OutputMode::JsonSchema`, `SessionOptions`, and the opaque `SessionHandle`. Preserve binding to provider route, resolved profile, and model. Keep native references private. |
| [Capability matching](../../src/runtime/capability.rs) | The current matcher selects a capability by scope, model, observed version, and expiry. Extend it to match operation mode, effective policy and the full requested feature combination. Resolve ambiguous evidence to `Unknown`. |
| [Admission](../../src/runtime/admission.rs) | Share the matcher between readiness and submission. Revalidate on the actual execution path after queuing, before the route can deliver user input. Bound state-changing session opens with startup and admission limits, and own their cleanup on cancellation or drop. |
| [Connector events](../../src/connector.rs) and [transport](../../src/transport) | Extend `SessionSetup`, `Turn`, and `ConnectorEventKind` as needed for session ownership, authoritative structured values, and compaction evidence. Keep protocol correlation in connectors and reuse bounded I/O, stop, and cleanup. |

The built-in entries qualify the exact observed release, model and policy listed in the live matrix. Each readiness check binds matching entries to the resolved profile scope and expires that observation after 60 seconds. The qualified release rows remain applicable while their version, model, transport, and policy checks still match. Recheck after admission and validate the actual provider process or endpoint before dispatch. Bump the profile revision when its executable or configuration changes at the same path. Keep the existing same-major rule for tool proofs.

Reserve admission capacity before checking optional requests. An immediately admitted request can reuse its unexpired observation for startup. A queued request checks again when it acquires active capacity. Session opens check evidence under their active startup budget.

Bootstrap qualification with an opt-in, test-only candidate evidence entry. Exercise `Connector::new()` and the same matcher, admission, policy, and adapter paths used by callers. Promote the entry to the built-in table after the live checks pass. Keep any test-only evidence out of normal builds.

Use `check` as a per-capability summary for the default model, with documentation pointing to qualified modes. Checking readiness sends no inference input. A verified summary means there is an applicable qualified mode for that capability, subject to that mode's documented prerequisites. Submission requires a matching row for the specific operation and combination. Test image with schema, each with a session, retained versus nonpersistent, and an explicit model override. `Unsupported` describes an established limitation in scope. `Unknown` includes absent, expired, ambiguous, or out-of-scope evidence. Both reject requests that require the capability.

## Session lifecycle

1. **Start and resume.** Validate scope, model, and retention permissions before creating or loading provider state. Recheck the effective workspace, model, retention, tools, approval policy, and native identity before sending a turn. Prove what each route can establish before input. If a print-mode check depends on stdin, demonstrate with a loopback fixture that a mismatch cannot reach inference, or keep that session mode disabled. A start that reserves an ID locally must have documented first-send behavior and must prove that clear creates a separate conversation.
2. **Send and compact.** Accept new user input bound to the session's model. Serialize resume, send, and compact for every supported alias. Hold the reservation through reconciliation and cleanup. Dispatch turn input only on first poll of the exchange. Test that cancelling queued work prevents dispatch.
3. **Reconcile.** Treat an acknowledgement as acceptance. Compaction succeeds only with the route's correlated completion marker and successful terminal. A known provider failure is reported as such. An unresolved send or compact after possible dispatch returns the existing uncertain outcome without automatic replay. An unresolved open returns an error, exposes no handle, and records any known cleanup result. Preserve completion that wins a cancellation race and release capacity after bounded cleanup.
4. **Clear.** Return a replacement with a distinct native ID using the same resolved profile and session options. A failed clear leaves the existing handle usable subject to provider state. The previous history remains under provider retention.

### Provider paths

- **Codex.** Keep the P1-M6 worker pool on fresh ephemeral one-shot threads. Retained sessions reserve a local identity until the first send. That send creates the native thread on the same process that dispatches the user turn. Keep the native ID if the turn completed or may have changed provider history. An explicit rejection with no turn activity leaves the handle unbound. Later operations use separate processes and recheck the effective policy on resume. Compaction requires a completed item with an ID and a successful terminal on the same identified turn. Retained turns omit usage because the observed totals can include earlier turns.
- **Claude.** Keep caller text on stdin and only pass the bound, validated session ID through CLI arguments. Verify the qualified launch when persistence is enabled. Match init and terminal identities and reuse the exit and completion rules. Use the terminal structured value for schema output and keep the literal-input protections.
- **Qwen.** Run load and prompt under the P1-M11 stock ACP launch policy and verify the loaded session’s approval mode before input. Route compaction through an adapter-owned operation and require both the scoped `done` update and the response to that prompt request. User-supplied slash commands remain subject to the literal-input policy. Label any provider compression estimate as an estimate.

## Output and attachments

- Compile the schema before submission using the existing validator with retrieval disabled. Reject schemas requiring external retrieval. Preserve provisional streaming and validate the authoritative final value independently of accumulated text. Populate `Outcome::structured` only after validation. If the provider reports success and the value is missing, malformed, oversized, or invalid, keep the provider terminal visible and fail the local output contract.
- For an enabled image route, validate supported media and preserve the order of text and image parts. Apply decoded input and encoded wire limits before dispatch, including data URL and JSON overhead. Use caller bytes and the qualified inline representation. Keep bytes, URLs, and raw provider payloads out of diagnostics.

## Verification and release handoff

| Case | Acceptance evidence |
|---|---|
| Contract and negative cases | Use [runtime fixtures](../../src/runtime/tests.rs), scripted peers, and the [offline fixture inventory](evidence/offline-fixtures.md). Cover evidence mismatch before dispatch, concurrent aliases and independent sessions, stale evidence after queueing, wrong IDs, missing or conflicting policy, no compaction marker, late events, dropped operations, and cleanup. Verify the existing text paths still use fresh conversations. |
| Native lifecycle | Through `Connector::new()`, seed a synthetic marker, send new input, exercise resume across provider-process restart for the retained mode, and verify clear creates an isolated conversation. For a qualified nonpersistent mode, verify multiple turns, no handle exposure, no retained history under the recorded policy, and child cleanup. Check policy on resume and after process replacement. |
| Compaction | Through `Session::compact`, require the recorded marker and terminal, then send a follow-up in the same conversation. Record usage only where observed. |
| Structured output | Submit a schema with a decisive acceptance condition. Assert the provider's successful terminal and locally validated value. For a streaming row, consume provisional events and compare the final outcome with the authoritative value. |
| Image input | Send generated images with differing known visual content under the same text prompt. Require the answer to track the pixels and the route to complete successfully. Qualify each published combination separately. |

Use authorized disposable workspaces, synthetic inputs, and bounded live runs. Count provider attempts including retries and any observed startup inference against the agreed budget. Record sanitized version and protocol, model, profile/workspace class, tool and retention policy, request mode and feature combination, evidence date and validity rule, terminal and cleanup observations, and disposition in the [evidence index](evidence/README.md). Keep native IDs, paths, prompts, output, and credentials out of published traces. Pass this matrix and the rerun criteria to [P1-M8](milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix).
