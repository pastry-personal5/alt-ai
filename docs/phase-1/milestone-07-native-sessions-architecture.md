# P1-M7 — Native sessions and optional capability architecture

Status: Draft

Extend the existing request and session APIs with scoped provider evidence. The earlier live probes identify candidate wire paths. Qualification must exercise the final launch, tool policy, and public API used by the connector.

## Route candidates

| Route | Native session | Confirmed compaction | Structured output | Image input |
|---|---|---|---|---|
| [Codex App Server](evidence/codex.md) | Probe `thread/start` and `thread/resume` across processes under P1-M6 policy. Verify retention for each supported session mode. | Probe `thread/compact/start` and correlate the compaction item and completed turn. | Probe `turn/start.outputSchema` and validate final assistant output locally. | Probe a data URL built from caller-supplied image bytes. |
| [Claude Code print mode](evidence/claude-code.md) | Probe an explicit session ID and `--resume` with persistence enabled. | Disabled pending a confirmed print-mode completion trace. | Probe `--json-schema` and the terminal structured value. | Disabled pending a direct image-input probe on the selected route. |
| [Qwen Code ACP](evidence/qwen-code.md) | Probe `session/load` under the qualified [P1-M11 policy](milestone-11-qwen-acp-text-overview.md), including policy checks on the loaded session. | Probe `/compress` through the explicit compact operation. Require a scoped compression completion marker and matching successful prompt terminal. | Disabled pending ACP evidence. | Disabled pending ACP evidence. |
| [Ollama native chat](evidence/ollama.md) | Unsupported. Callers supply history in each chat request. | Unsupported. | Disabled for the tested endpoint and model after HTTP `501`. | Disabled for the tested endpoint and model after chat rejected the image. |

Record fresh results under the final adapter launch, including the tool and retention policy. The early Codex probe did not establish that MCP was disabled. Claude's earlier success used a different launch and CLI version. Qwen's ACP probe predates the final session policy. Any Ollama recheck must use the reference model and an authorized endpoint. A metadata capability flag alone cannot qualify a request.

## Shared runtime and evidence

| Area | Work |
|---|---|
| [Public types](../../src/api.rs) and [profile identity](../../src/profile.rs) | Reuse `Request`, `Part::Image`, `OutputMode::JsonSchema`, `SessionOptions`, and the opaque `SessionHandle`. Bind the handle to the provider, transport, resolved profile scope, and model. Document the provider's retention behavior for each supported session mode. |
| [Runtime](../../src/runtime.rs) | Extend the existing evidence gate used by `check` and submission. Qualify by observed version, route, effective model, resolved profile, workspace class, relevant policy settings, and freshness. Define how evidence is provisioned and expires before enabling it. A readiness check can identify the applicable evidence without running inference. Check the effective configuration again on the execution path before sending input. |
| [Adapter boundary](../../src/runtime.rs) | Extend `SessionWork`, `Work`, or `RecordKind` only as needed to carry session state, a final structured value, or correlated compaction evidence. Keep native IDs and wire formats inside the adapter/runtime boundary. |
| [Transport](../../src/transport.rs) and provider adapters | Reuse bounded I/O, deadlines, cancellation, and cleanup. Validate the encoded request before dispatch and apply record, wire, and result limits to provider payloads. |

Evaluate optional capabilities for the requested mode. Evidence for an image in a one-shot request does not establish image support on a resumed session. Schema and image support verified separately do not establish that the combined request works. Use `Unsupported` for an established lack of support in scope and `Unknown` when evidence is absent, stale, or outside scope. Both reject requests that require the capability. Preserve the existing version policy for tool approvals.

## Session lifecycle

1. **Start and resume.** Prepare and check the resolved profile and persistence permission before creating or loading provider state. Resume by explicit native ID. Verify the returned ID and effective model, workspace, retention mode, tools, and approval policy before any user input. Keep new-input-only semantics and the model bound to the session.
2. **Send and compact.** Reuse runtime admission and serialize mutations by resolved scope and native ID across handles. Verify whether the existing connector-local gate covers every supported way of aliasing a session. Hold the session reservation through reconciliation and cleanup. Give state-changing start and resume operations bounded admission and cleanup as well. Keep user input behind first-poll dispatch and preserve queue cancellation.
3. **Reconcile.** Treat an acknowledgement as acceptance evidence. Compaction succeeds only after the route's correlated terminal and completion marker are established. Report provider token or context measurements only when observed. Preserve confirmed cancellation and completion that wins the race. If the provider state remains unresolved, return the existing uncertain outcome and require the caller to decide what to do next.
4. **Clear.** Return a fresh session with a distinct native ID using the same profile and options. A failed clear leaves the old handle usable subject to its provider state. The old conversation remains subject to provider retention.

Use a separate Codex session path for the first implementation, subject to the process-lifetime decision below. Leave the P1-M6 pool dedicated to ephemeral one-shot threads. Repeat its policy checks for a started or resumed thread, including the effective persistence flag. Codex's cumulative thread usage needs a per-turn accounting decision supported by resumed-thread traces. Use a verified baseline and delta where possible and leave per-turn counts unavailable when the provider evidence cannot establish them.

On Claude, pass only a bound, validated session ID to print mode and keep caller input on stdin. Match init and terminal IDs and require the existing completion and exit checks. On Qwen, qualify ACP load and prompt under the same session policy, and keep the adapter-generated compaction input separate from ordinary literal prompts.

## Output and attachments

- Compile and validate schemas before submission using the existing validator. Keep schema processing local and reject schemas that require external retrieval. Send the schema via the verified provider mechanism. Accept the provider's final value from the authoritative result field or final assistant output for that route. Preserve text and existing streaming semantics. Report provider enforcement and local schema validation separately. A successful provider terminal with a missing, malformed, or schema-invalid result fails the output contract.
- For a verified image route, preserve text and image part order and encode supported media from caller-owned bytes. Bound both decoded input and the encoded request, including data URL and JSON overhead. Reject unsupported media and oversized payloads before dispatch. Use generated images with known content for qualification and keep image bytes and URLs out of diagnostics.

## Decisions before session implementation

- **Handle lifetime.** Confirm whether 1.0.0 requires continuation across application restarts. The existing opaque type can identify state after a provider process restarts. It can also be passed to another connector in the same application, so define how simultaneous mutations through independent connectors are serialized. A stable storage format and import/export API would need an explicit scope and security decision.
- **Process lifetime.** Confirm the proposed approach of using short-lived processes for retained sessions where resume is proven. Verify whether any route can carry a nonpersistent session across turns while keeping provider retention disabled. If that requires a dedicated live process, agree on its ownership, capacity, idle lifetime, failure behavior, and cleanup before enabling the mode.

## Implementation and verification

1. Record the owner decisions and add sanitized traces for the candidate routes. Verify the exact native start, resume, output, and compaction contracts against the reference configuration. Record which combinations are eligible for live qualification.
2. Add runtime contract coverage for scope and freshness, mismatch before dispatch, concurrent aliases, distinct sessions, cancellation, and ambiguous provider state. Test that one-shot behavior still uses fresh conversations and that logs omit native IDs, content, credentials, and private paths.
3. Add route-specific fixture coverage for wrong IDs, missing policy evidence, retention mismatches, late events, schema failures, oversized images, compaction acknowledgement without completion, and process cleanup. Keep public capability reporting disabled until live qualification passes.
4. Run opt-in live tests through `Connector::new()` in authorized disposable workspaces. Demonstrate a synthetic marker across a provider process restart, a fresh session after clear, correlated compaction where supported, a locally validated structured response, and recognition of a synthetic image. Record the CLI or server version, model, profile and workspace class, enabled combinations, terminal evidence, retention, usage where observed, and failures in the [evidence index](evidence/README.md).
5. Run the [completion checklist](milestone-07-native-sessions-overview.md#completion-checklist) and pass the qualified matrix to P1-M8 for release qualification.
