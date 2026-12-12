# P2-M2 architecture — Model selection and request rules

Status: Active

Select a model once and apply one set of qualification rules from preparation through dispatch. The [overview](milestone-02-model-selection-overview.md) gives the sequence and completion criteria. The [owner decisions](milestone-02-model-selection-overview.md#owner-decisions) are settled. The public settings names below match the implementation.

## 1. Select a model once

Keep [`Client::list_models`](milestone-01-model-discovery-architecture.md#public-contract) for discovery and [`Client::check`](../../../../src/client.rs) for default-model readiness. [P2-M3](milestone-03-backend-capabilities-architecture.md) adds an inspection query for a selected model.

Before this milestone, [request preparation](../../../../src/runtime/request.rs) resolved a model override, but [connector checks](../../../../src/connector.rs) received only the profile and [evidence](../../../../src/runtime/capability.rs) recorded its default. An unqualified default therefore blocked a qualified override for Codex, Claude schema, Qwen headless schema and Ollama chat PNG, although each connector's `open` already uses the resolved model.

**Fix this in shared code.** Connector checks and `CapabilityEvidence::verified` already read `ResolvedProfile::profile.model`. After validating the request, have [`submit`](../../../../src/runtime/mod.rs) set that field on its own resolved copy to the selected model. The check, evidence, matcher and turn then agree without changing the `Connector` trait or the connectors. The [scope](../../../../src/profile.rs) excludes the model, so the override keeps the same admission budget. Two limits apply:

- Compare a session request with the pinned model before replacing the field. Sessions also need the original default stored separately, as described in [section 3](#3-keep-session-identity).
- `keeps_readiness_and_capability_evidence_scoped` in the [runtime tests](../../../../src/runtime/tests.rs) relies on the old behavior. Its scripted peer qualifies any model it receives. Make the peer qualify one named model, then keep the rejection assertion.

| Caller choice | Migration and invariant |
|---|---|
| Model | Move the optional override from `ProviderOptions::{Codex, Claude, Qwen, Ollama}` to `Request::model`. Omission uses `Profile::model` for one-shot calls. Pass `ModelInfo::model` back unchanged. Reject a blank ID, a conflicting session choice or any local-only override before provider I/O. `ProviderOptions::Qwen` loses its only field, so remove it. A bare model ID no longer names its provider, so an ID from another provider's list fails at the provider instead of returning `InvalidRequest`. Document that change. |
| Generation | Give each remaining `ProviderOptions` variant a settings struct, as shown [below](#settings-structs). Reject wrong-provider settings. Keep Codex and Claude effort types distinct and preserve omitted effort. |
| Ollama | Preserve chat `think` omission, explicit off and explicit on, plus the prediction limit. Preserve local-only context, signed residency, thinking, prediction limit and temperature. Keep warm-up as an option on `Client::run` with an empty message list. |
| Input and output | Derive features from ordered `Part` values and `OutputMode`. Checked PNG and JPEG constructors can check containers, but a valid container grants no profile permission. Keep `Request::text` simple. |
| Policy | Keep tool grants, permission to persist and routing on the profile. Keep CLI flags, protocol framing and provider-specific launch limits inside the connector. Keep `ClaudeConfig::managed_tools` and `prompt_commands` as they are. Record a disposition for each remaining [switch proposal](../../../research/backend-capabilities.md#switches-and-arguments-worth-revisiting). |

Update [request types](../../../../src/api/request.rs), [profile types](../../../../src/api/profile.rs), public re-exports and rustdoc together. `ModelInfo::model` and `ModelReasoning` rustdoc must point to `Request::model` and the remaining effort fields. `Request` literals that list every field stop compiling. Adding `SessionOptions::model` removes its `Copy` implementation. Show old and new model selection, struct literals, enum matches and session creation in the [migration guide](../../../user-guide.md#api-migration). Document how to stay on `1.3.0` until migration.

### Settings structs

Each provider options variant carries its own settings struct.

| Variant | Fields | Construction |
|---|---|---|
| `Codex(CodexOptions)` | `reasoning_effort: Option<ReasoningEffort>` | `Default` omits the effort. |
| `Claude(ClaudeOptions)` | `reasoning_effort: Option<ClaudeReasoningEffort>` | `Default` omits the effort. |
| `Ollama(OllamaOptions)` | `think: Option<bool>`, `prediction_limit: Option<u32>` | `Default` omits both. |
| `OllamaLocal(OllamaLocalOptions)` | `num_ctx`, `keep_alive`, `think`, `prediction_limit`, `temperature` | A constructor takes every value. None has a default today. |
| `OllamaWarmup(OllamaWarmupOptions)` | `num_ctx`, `keep_alive` | A constructor takes both. |

Keep the fields public and mark the structs `#[non_exhaustive]`, so a later field does not break callers. Callers outside the crate then cannot use struct literals, so they start from `Default` or the constructor and assign fields. Constructors do not validate. Submission keeps the existing range checks.

Mark `ReasoningEffort` `#[non_exhaustive]` and keep its four levels. Report levels it cannot express, such as `max` and `ultra`, as display-only names next to the supported levels in `ModelReasoning::Codex`. They cannot be selected until a live test qualifies them.

## 2. Match the whole request

Derive one internal request shape from the real request: operation, session mode, ordered messages with roles and part kinds including MIME type, and output kind. Use it at preparation, admission and dispatch. P2-M3 exposes the same shape for inspection.

1. **Prepare.** Use connector rules for roles, part order, media and options. Validate the real [image containers](../../../../src/media.rs) and compile schemas with remote retrieval disabled. Check raw bytes, then bound the serialized request including escaping, base64, schema and framing before sending it. Keep prompts and images off command lines and out of paths and logs. The CLI routes cap the serialized schema argument below 128 KiB to leave room for the rest of the launch arguments and environment. Diagnostics omit argument content.
2. **Reserve and observe.** Preserve [reservation before optional checks](../../../../src/runtime/mod.rs). Obtain an observation for the selected model. Reuse it at startup only for immediately admitted work while it remains valid. Recheck queued work under the [supervisor's startup and wall deadlines](../../../../src/runtime/supervisor.rs) after admission. Cancelled queued work sends no turn. Plain text requires no added discovery.
3. **Match.** Key evidence by resolved scope and revision, selected model, observed provider version, applicable endpoint or digest, effective policy, session mode, operation, feature set and qualifying shape constraints. Compare features as a set and message parts in order. [Preparation](../../../../src/runtime/request.rs) collects image before schema, while [Codex](../../../../src/connector/codex/readiness.rs) collects schema before image and compares slices in order. Use one matcher in both paths. Codex currently accepts any number and order of PNGs, while its [evidence](../../../phase-1/evidence/optional-capabilities.md#qualified-scope) covers text followed by one or two. Keep accepting the other layouts and leave shape constraints off that row. Document the tested layouts. No existing row constrains effort, thinking or prediction limit, so do not match on them. Otherwise requests that work today would be withheld. Reject duplicate or overlapping applicable rows as ambiguous. Never union separate rows. Keep the [observation lifetime and tool proof rules](../../../phase-1/milestone-07-native-sessions-architecture.md#shared-runtime-and-evidence) distinct. For local JPEG, share the same checks but perform the operation's probes at connector startup to preserve typed endpoint diagnostics.
4. **Dispatch.** Revalidate the effective constraints on the actual worker or endpoint before releasing content. Before an operation exists, return a typed request or capability error. [`Error::CapabilityUnavailable`](../../../../src/api/error.rs) carries one `Capability`, so today a rejected PNG-with-schema request names `ImageInput` even when PNG alone is verified. Add an `Error` variant for an unverified combination. `Error` is non-exhaustive, so this is additive. After the handle is returned, report pre-dispatch rejection with the specific diagnostic. Keep the first poll of the exchange as the earliest turn dispatch.
5. **Reconcile.** If a provider reports a different model only after dispatch, retain requested and observed identities separately. A mismatched qualified turn cannot complete successfully. Preserve terminal evidence and report unresolved execution as `Uncertain`. Never strip an image, reorder parts, switch providers or replay uncertain input.

## 3. Keep session identity

Add `model: Option<String>` to [`SessionOptions`](../../../../src/session.rs) and keep `persistent`. Omission pins the profile default. [P2-M3](milestone-03-backend-capabilities-architecture.md#describe-history) reports who stores history.

- Keep [profile and session opt-in](../../../architecture.md#session-identity-and-history) for provider retention. Keep `persistent: false` unavailable where nonpersistent continuation lacks proof. One-shot `Client::run` stays fresh.
- Resolve the model ID once at session creation and carry it through [open and resume](../../../../src/client.rs), `SessionSetup`, `Session`, `SessionHandle`, turns, compaction and clear. Omitted turn choices inherit that pin. The [scope](../../../../src/profile.rs) excludes the profile default. Bind the original default and the selected ID separately so an override can resume under the original profile. Reject a different client, scope, changed default or conflicting model before provider I/O.
- Share [one admission gate](../../../../src/runtime/admission.rs) across aliases, including cloned-client resume, send and compaction. Preserve Codex's deferred first-send identity, including handles taken before binding. A replacement from `clear` has a fresh identity and the same options. Existing history remains subject to provider retention. Confirm compaction only with a matching completion marker and successful terminal.
- Reconcile cancellation before reuse. A missing or mismatched native ID must never create a silent replacement. Keep handles opaque and client-bound. [Durable recovery](../../../research/session-retention-and-inference-performance.md#what-should-survive) would require a separate ownership decision.

## Acceptance cases

Submit each case through the public client against scripted observations. Capture whether any user content reached the peer. Then change one observation between admission and dispatch to test revalidation.

| Case | Expected result |
|---|---|
| Unqualified default, qualified Codex override, PNG to text | Match and send only under the override. Reverse the selections and expect a capability error with no turn. |
| Qualified PNG or schema request with an explicit effort, thinking or prediction setting | Same result as `1.3.0`. |
| The same pair of selections for Claude schema, Qwen headless schema and Ollama chat PNG | Same result under each connector's qualified version and policy. |
| PNG-only Codex layouts accepted in `1.3.0` | Same result as before. |
| Text then PNG to schema with today's rows, which have no combined entry | Rejected. The error names the combination, not PNG or schema alone. [P2-M4](milestone-04-capability-experiments-overview.md) decides whether to qualify it. With test-only evidence for that shape, extra images or reversed parts cannot borrow the row. |
| Duplicate matching rows, expiry, incomplete probe or version drift after queueing | No usable evidence for the affected optional request. Withhold content and report the reason. |
| Provider reroutes a qualified turn after accepting input | Keep the actual effective model and terminal evidence. No successful qualified result or automatic replay. |
| Claude schema under managed tools, or headless Qwen evidence applied to ACP | Block the combination. Do not change launch policy or connector. |
| Ollama chat versus local-only | Chat allows one user message with text parts then one PNG in its reference scope. Local-only requires one user message with exactly one text part then one JPEG and the qualified digest. Reject swapped formats, extra messages and interleaving. |
| Override on Qwen headless or local-only Ollama | Allow eligible headless overrides. Reject any local-only override before contacting the endpoint. |
| Omitted effort, explicit thinking off, wrong provider or dash-prefixed ID | Preserve omitted fields and explicit false. Reject wrong-provider settings. Keep accepted CLI IDs in one option value. |
| Qualified session with a model different from its profile default | Resume through a clone, send without an override, compact where qualified and clear. Each operation retains the selected ID. |
| Missing retention permission, wrong client, changed workspace or conflicting session model | Reject before creating or loading provider history. |
