# P2-M2 architecture — Backend capabilities and request options

Status: Proposal

Use one model selection and one set of qualification rules for inspection and submission. The [overview](milestone-02-backend-capabilities-overview.md) gives the sequence and completion criteria. [P2-M3](milestone-03-capability-experiments-architecture.md) covers the live experiments. The [decided points](milestone-02-backend-capabilities-overview.md#prerequisites-and-decisions) are settled. Other public names and breaking changes below are proposals.

## 1. Select a model once

Keep [`Client::list_models`](milestone-01-model-discovery-architecture.md#public-contract) for discovery and [`Client::check`](../../src/client.rs) for default-model readiness. Propose `Client::capabilities(&Profile, Option<&str>) -> Result<CapabilityReport, Error>` as an async query. A caller can inspect a configured ID even when listing is unavailable. Listing a model says nothing about its eligibility for a specific optional request.

The current [request preparation](../../src/runtime/request.rs) resolves a model override, but [connector checks](../../src/connector.rs) receive only the profile and [evidence](../../src/runtime/capability.rs) records its default. An unqualified default therefore blocks a qualified override for Codex, Claude schema, Qwen headless schema and Ollama chat PNG, although each connector's `open` already uses the resolved model. Pass the resolved model explicitly through checks, evidence construction, matching and the actual turn. Keep the [profile scope](../../src/profile.rs) immutable so changing a selection cannot create a second admission budget.

| Caller choice | Proposed migration and invariant |
|---|---|
| Model | Move the optional override from `ProviderOptions::{Codex, Claude, Qwen, Ollama}` to `Request::model`. Omission uses `Profile::model` for inspection and one-shot calls. Pass `ModelInfo::model` back unchanged. Reject a blank ID, a conflicting session choice or any local-only override before provider I/O. |
| Generation | Give typed provider settings constructors and defaults. A model-only Qwen request can use default options. Reject wrong-provider settings. Keep Codex and Claude effort types distinct, preserve omitted effort and allow future Codex variants without inventing mappings. |
| Ollama | Preserve chat `think` omission, explicit off and explicit on, plus the prediction limit. Preserve local-only context, signed residency, thinking, prediction limit and temperature. Keep explicit warm-up separate from generation. |
| Input and output | Derive features from ordered `Part` values and `OutputMode`. Checked PNG and JPEG constructors can check containers, but a valid container grants no profile permission. Keep `Request::text` simple. |
| Policy | Keep tool grants, permission to persist and routing on the profile. Keep CLI flags, protocol framing and provider-specific launch limits inside the connector. Review the [switch proposals](../research/backend-capabilities.md#switches-and-arguments-worth-revisiting) individually. |

Update [request types](../../src/api/request.rs), [profile types](../../src/api/profile.rs), public re-exports and rustdoc together. Show old and new model selection, struct literals, enum matches and session creation in a consumer example. Document how to stay on `1.3.0` until migration.

## 2. Describe what the selected profile can do

Define the report in the [check API](../../src/api/check.rs). Return the selected ID, observed version and readiness stages, provider declarations with their source, selectable options, history requirements and qualification rules. Distinguish a declaration about a model from one about an agent. Keep unknown effort names display-only. Exclude secrets, private paths, session IDs and raw provider replies.

Propose a local `report.support(&RequestShape)` lookup. The shape carries the operation (one-shot, session turn or compaction), session lifetime where relevant, ordered messages with roles and part kinds including MIME type, output kind and typed generation choices. Derive image count from parts and take policy and model from the report. The lookup takes no text, bytes or schema value and performs no I/O. Submission derives the same shape from the real request.

Check representability and policy first. For valid shapes, distinguish baseline text from requests that require [`CapabilityStatus`](../../src/api/check.rs). An absent effort list leaves provider support unreported. Preserve typed options that work without discovery. Validate content, schema, byte limits and admission separately at submission.

| Decision | Meaning for the caller |
|---|---|
| Representable plain text | No optional qualification is required. Keep readiness and generation restrictions visible. A successful handshake cannot predict inference success. |
| `Verified` | Exactly one applicable, unexpired qualification covers the whole optional request. |
| `Unsupported` | A connector restriction, profile policy or demonstrated incompatibility rules out this use. Identify the restriction. |
| `Unknown` | Evidence is missing, stale, ambiguous or outside scope. Distinguish a failed observation from an untested combination. |

Return a typed, sanitized reason with the decision. Reevaluate observation expiry on every lookup. Both `Unknown` and `Unsupported` withhold optional requests. Keep the per-feature summary in `Client::check` for compatibility. That summary returns `Unknown` when rows containing a feature disagree, so an `Unsupported` PNG-with-schema row would downgrade both verified single features. Derive the summary from single-feature rows, or store combined restrictions separately, and test it. For example, two verified summary entries for PNG and schema can coexist with `Unknown` for PNG **with** schema. Leave cancellation evidence independent of request eligibility.

### Application policy

Let the [consuming application](../research/application-permission-controls.md#how-the-app-controls-a-run) choose among trusted profiles. Separate the task it asks the model to perform from the limits that actually constrain each process. A request to plan grants no permissions and establishes no sandbox.

1. **Before launch**, describe the configured workspace, file and command authority, hosted search, hooks, approval handling and retention without contacting the provider. Identify which choices are fixed, app-selectable, delegated to a provider or inapplicable. Leave private paths in the trusted app's own settings.
2. **During inspection**, distinguish configured settings from provider observations. For each limit, identify the component enforcing it, the evidence available and any checks that must wait for dispatch. Keep tool eligibility separate from actual execution.
3. **When selecting a profile**, block a hard requirement that cannot be established. An app that requires tools off must exclude stock Qwen ACP and managed Claude. A Codex folder grant includes the workspace and possible MCP resource reads. A local Ollama address alone cannot establish that data stays local.
4. **On change**, discard stale inspection results and require a compatible profile and fresh consent. Test that a queued or resumed operation cannot inherit broader grants from another profile. An already submitted operation retains its snapshot until it ends or cancellation takes effect.

#### Private draft and public lookup

Use the [prompt injection workflow](../research/prompt-injection-defenses.md#recommended-workflow) as a consumer example. The app fixes the public topic, private destination and edit target outside the model. Public findings may enter a tools-off private comparison. The app never forwards the comparison to search automatically. Exercise this boundary with a scripted model that proposes a different target even in a schema-valid reply. Keep content classification, rendering and edit approval in the app. The connector must expose enough evidence for the app to reject an unsuitable profile.

### Bounded inspection

Resolve the profile and selection locally. Return `InvalidProfile`, `InvalidRequest` or `ConnectorUnavailable` for local errors. Like listing, skip turn admission and share one startup budget across observations and cleanup. Bound records, total bytes and pagination. Preserve completed stages on provider failure and leave dependent claims unknown. Test timeout and dropped futures for resource cleanup. No prompt, schema, attachment, warm-up, tool invocation or retained state is needed.

| Profile | Inspect the selected model | Guardrail |
|---|---|---|
| [Codex](../../src/connector/codex/readiness.rs) | Retain explicit `inputModalities` and mapped efforts. Check readiness with the selected model's [restricted catalog](../../src/connector/codex/catalog.rs). | Unrestricted listing is discovery only. Never start a thread to inspect a model or infer a modality from an absent field. A model missing from the catalog currently fails the launch, so readiness reports a transport failure. Report it as an unavailable model. |
| [Claude Code](../../src/connector/claude/mod.rs) | Use a stream-JSON initialization control request for metadata where safe. Scope schema to the authenticated isolated launch. | Choose input framing in the argument builder. Withhold observations requiring unsafe startup. Never grant isolated schema evidence to managed tools or prompt commands. |
| [Qwen ACP](../../src/connector/qwen/mod.rs) | Retain `promptCapabilities.image` as an agent declaration. If model selection needs `session/new`, use a disposable session with recording off. Check current model and mode. | Keep safe mode, default approvals, empty client MCP list and declined client permissions. Apply the [P2-M1 ID mapping](milestone-01-model-discovery-architecture.md#connectors) and withhold optional evidence if distinct providers collapse to an ambiguous bare ID. |
| [Qwen headless](../../src/connector/qwen/headless.rs) | Match the exact literal build and configured selection without a listing. Leave unobserved model availability unknown. | Keep zero ordinary tool calls, bounded turns, literal stdin, recording off and correlated schema submission. Never switch to ACP on failure. |
| [Ollama chat](../../src/connector/ollama/mod.rs) | Inspect the selected model with `/api/show`. Keep `/api/tags` listing free of per-entry probes. | Preserve the [HTTP destination rules](../architecture.md#execution-and-data-boundaries). Resolve credentials once per credentialed inspection and never reuse the secret for a later operation. A vision declaration alone cannot qualify a layout. |
| [Ollama local-only](../../src/connector/ollama/local.rs) | Use version, `:local` model, vision and digest checks. | Fixed model, approved loopback only, no credentials, remote execution fields or implicit warm-up. Keep final-only delivery. |

## 3. Share the decision with submission

1. **Prepare.** Use connector rules for roles, part order, media and options. Validate the real [image containers](../../src/media.rs) and compile schemas with remote retrieval disabled. Check raw bytes, then bound the serialized request including escaping, base64, schema and framing before sending it. Keep prompts and images off command lines and out of paths and logs. Bound existing CLI schema arguments and redact them in diagnostics.
2. **Reserve and observe.** Preserve [reservation before optional checks](../../src/runtime/mod.rs). A public report is advisory. Obtain an internal observation for the selected model. Reuse it at startup only for immediately admitted work while it remains valid. Recheck queued work under the [supervisor's startup and wall deadlines](../../src/runtime/supervisor.rs) after admission. Cancelled queued work sends no turn. Plain text requires no added discovery.
3. **Match.** Key evidence by resolved scope and revision, selected model, observed provider version, applicable endpoint or digest, effective policy, session mode, operation, feature set and qualifying shape constraints. Compare features as a set and message parts in order. [Preparation](../../src/runtime/request.rs) collects image before schema, while [Codex](../../src/connector/codex/readiness.rs) collects schema before image and compares slices in order. Use one matcher in both paths. Codex currently accepts any number and order of PNGs, while its [evidence](../phase-1/evidence/optional-capabilities.md#qualified-scope) covers text followed by one or two. Keep accepting the other layouts and leave shape constraints off that row. Document the tested layouts. Reject duplicate or overlapping applicable rows as ambiguous. Never union separate rows. Keep the [observation lifetime and tool proof rules](../phase-1/milestone-07-native-sessions-architecture.md#shared-runtime-and-evidence) distinct. For local JPEG, share the same checks but perform the operation's probes at connector startup to preserve typed endpoint diagnostics.
4. **Dispatch.** Revalidate the effective constraints on the actual worker or endpoint before releasing content. Before an operation exists, return a typed request or capability error. Identify missing combined evidence without blaming either verified feature. After the handle is returned, report pre-dispatch rejection with the specific diagnostic. Keep the first poll of the exchange as the earliest turn dispatch.
5. **Reconcile.** If a provider reports a different model only after dispatch, retain requested and observed identities separately. A mismatched qualified turn cannot complete successfully. Preserve terminal evidence and report unresolved execution as `Uncertain`. Never strip an image, reorder parts, switch providers or replay uncertain input.

## 4. Keep session identity

Report caller-supplied history, continuity on a live worker, reload in a new provider process, recovery after application restart and confirmed compaction independently. Identify who stores the history and which roles a caller can resend. A warm worker or resident model alone establishes none of these properties.

- Keep [profile and session opt-in](../architecture.md#session-identity-and-history) for provider retention. If replacing [`SessionOptions::persistent`](../../src/session.rs) with a lifetime choice, map `true` to provider-retained. Keep `false` unavailable where nonpersistent continuation lacks proof. One-shot `Client::run` stays fresh.
- Resolve the model ID once at session creation and carry it through [open and resume](../../src/client.rs), `SessionSetup`, `Session`, `SessionHandle`, turns, compaction and clear. Omitted turn choices inherit that pin. The [scope](../../src/profile.rs) excludes the profile default. Bind the original default and the selected ID separately so an override can resume under the original profile. Reject a different client, scope, changed default or conflicting model before provider I/O.
- Share [one admission gate](../../src/runtime/admission.rs) across aliases, including cloned-client resume, send and compaction. Preserve Codex's deferred first-send identity, including handles taken before binding. A replacement from `clear` has a fresh identity and the same options. Existing history remains subject to provider retention. Confirm compaction only with a matching completion marker and successful terminal.
- Reconcile cancellation before reuse. A missing or mismatched native ID must never create a silent replacement. Keep handles opaque and client-bound. [Durable recovery](../research/session-retention-and-inference-performance.md#what-should-survive) would require a separate ownership decision.

## Acceptance cases

For each shape, compare local lookup with a public-client submission against the same scripted observations. Capture whether any user content reached the peer. Then change one observation between inspection and dispatch to test revalidation. Test session lifecycle and post-dispatch cases through the operation and its final outcome.

| Case | Expected result |
|---|---|
| Unqualified default, qualified Codex override, PNG to text | Match and send only under the override. Reverse the selections and expect `Unknown` with no turn. |
| The same pair of selections for Claude schema, Qwen headless schema and Ollama chat PNG | Same result under each connector's qualified version and policy. |
| PNG-only Codex layouts accepted in `1.3.0` | Same result as before. |
| PNG with schema recorded as `Unsupported` | Withhold the combination. `Client::check` still reports PNG and schema as `Verified`. |
| Same model, text then PNG to schema | `Unknown`. [P2-M3](milestone-03-capability-experiments-overview.md) decides whether to qualify it. With test-only evidence for that shape, extra images or reversed parts cannot borrow the row. |
| Duplicate matching rows, expiry, incomplete probe or version drift after queueing | No usable evidence for the affected optional request. Withhold content and report the reason. An expired public report cannot override a fresh decision. |
| Provider reroutes a qualified turn after accepting input | Keep the actual effective model and terminal evidence. No successful qualified result or automatic replay. |
| Claude schema under managed tools, or headless Qwen evidence applied to ACP | Block the combination. Do not change launch policy or connector. |
| Qwen agent declares images but the destination is unresolved | Show the declaration and `Unknown` qualification. Send no image. |
| Ollama chat versus local-only | Chat allows one user message with text parts then one PNG in its reference scope. Local-only requires one user message with exactly one text part then one JPEG and the qualified digest. Reject swapped formats, extra messages and interleaving. |
| Qwen headless and local-only Ollama cannot list | Inspect a configured ID without discovery. Allow eligible headless overrides. Reject any local-only override before contacting the endpoint. |
| Omitted effort, explicit thinking off, wrong provider or dash-prefixed ID | Preserve omitted fields and explicit false. Reject wrong-provider settings. Keep accepted CLI IDs in one option value. |
| Qualified session with a model different from its profile default | Resume through a clone, send without an override, compact where qualified and clear. Each operation retains the selected ID. |
| Missing retention permission, wrong client, changed workspace or conflicting session model | Reject before creating or loading provider history. |
| Resident Ollama model with prior messages omitted | Report caller-owned history. Do not claim native recall. |
