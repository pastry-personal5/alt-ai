# P2-M3 architecture — Capability inspection

Status: Active

Report what a selected model and profile can do, using the same rules as submission. The [overview](milestone-03-backend-capabilities-overview.md) gives the sequence and completion criteria. The owner chose the [full report](milestone-03-backend-capabilities-overview.md#decisions).

## Public contract

The owner [accepted these names](milestone-03-backend-capabilities-overview.md#decisions).

| Entry point | Contract |
|---|---|
| `Profile::access(&self) -> Result<AccessReport, Error>` | Synchronous local description of [access](#application-policy) and [history](#describe-history). It resolves the profile, which reads the filesystem to check paths. It starts no process, opens no connection and resolves no credential. |
| `Client::capabilities(&self, &Profile, Option<&str>) -> Result<CapabilityReport, Error>` | Async, bounded [inspection](#bounded-inspection) of one model. `None` selects the profile default. The report includes the `AccessReport`. |
| `CapabilityReport::support(&self, &RequestShape) -> Result<Support, Error>` | Synchronous lookup with no I/O. An unrepresentable shape returns `InvalidRequest`, as submission does. |

`Support` is `Baseline`, `Verified`, `Unsupported(reason)` or `Unknown(reason)`. It is a new type because [`CapabilityStatus`](../../../../src/api/check.rs) is exhaustive and has no value for baseline text. `CheckReport` is also exhaustive, so embed it in the new report and add no fields to it. Mark every new type `#[non_exhaustive]` and give the shape a constructor. The additions then break no caller. The report keeps the resolved scope privately for matching. Its `Debug` output must omit the scope, which contains paths and environment values.

## Describe what the selected profile can do

A caller can inspect a configured ID even when listing is unavailable. Listing a model says nothing about its eligibility for a specific optional request.

Return the selected ID, observed version and readiness stages, provider declarations with their source, selectable options, history requirements and qualification rules. Distinguish a declaration about a model from one about an agent. Keep unknown effort names display-only. Exclude secrets, private paths, session IDs and raw provider replies.

The public shape carries the operation (one-shot, session turn or compaction), session persistence where relevant, ordered messages with roles and part kinds including MIME type, output kind and typed generation options. Derive image count from parts and warm-up from the options. Take policy and model from the report. It carries no text, bytes or schema value. Convert it to the internal [request shape](milestone-02-model-selection-architecture.md#2-match-the-whole-request) from P2-M2, which is currently crate-private and has the same name. The report is advisory: submission always makes its own decision.

### Decide support

Evaluate a shape in this order and stop at the first answer.

1. **Representability.** [`Prepared::new`](../../../../src/runtime/request.rs) and the connector validators inspect a real request. Run them on a placeholder request built from the shape, with short text, a minimal valid PNG or JPEG, an empty schema and default `Limits`. Lookup and submission then share one set of role, layout, media and option rules. The user-only role rule for sessions lives in [`submit`](../../../../src/runtime/mod.rs), so move it where both can call it.
2. **Connector and policy restrictions.** Apply the [table below](#restrictions-outside-the-evidence-rows) before matching rows. These answers hold even when the provider is offline.
3. **Baseline.** A shape with no optional feature needs no qualification. Some connectors still block text after observing a version, as the table shows. `CheckReport::tools` cannot decide this: it is `Unknown` for both Qwen ACP and managed Claude, which do send text.
4. **Evidence.** Match rows with the P2-M2 matcher. [`require`](../../../../src/runtime/capability.rs) removes `ImageInput` for local-only Ollama because submission probes the digest at startup. The lookup must keep that feature and match the JPEG row that `check` records. Otherwise an unqualified digest would be reported as baseline text.

| Decision | Meaning for the caller |
|---|---|
| `Baseline` | No optional qualification is required. Keep readiness and generation restrictions visible. A successful handshake cannot predict inference success. |
| `Verified` | Exactly one applicable, unexpired qualification covers the whole optional request. |
| `Unsupported` | The connector has no path for this use, the profile policy forbids it, or a test demonstrated the incompatibility. Identify which. |
| `Unknown` | Evidence is missing, stale, ambiguous or outside scope. Distinguish a failed observation from an untested combination. |

Both `Unknown` and `Unsupported` withhold optional requests. Return a typed, sanitized reason with each. Report cancellation evidence independently of request eligibility. An absent effort list leaves provider support unreported and does not block a typed option that works today.

**Expiry.** Observations last 60 seconds. Reevaluate on every lookup, so optional shapes become `Unknown` in a view left open longer. Expose whether the observation has expired so an app can inspect again. Restrictions do not expire.

### Restrictions outside the evidence rows

Today these rules live in each connector's `open`, `session` or request validation, so a lookup that reads only evidence rows would answer `Unknown` or `Baseline`.

| Profile | `Unsupported` regardless of evidence | Text blocked after observation |
|---|---|---|
| Codex | Nonpersistent sessions. Persistent sessions without `allow_persistence`. Every request when the policy allows a tool absent from the [proven list](../../../../src/connector/codex/policy.rs) or enables only part of the filesystem pair. | A proven tool on a version outside its range. A model observed missing from the restricted catalog. |
| Claude Code | Sessions, compaction and images. Schema with managed tools or prompt commands. Every request when `allowed_tools` is nonempty. | None. |
| Qwen ACP | Sessions, compaction, images and schema. | None known before the session check. |
| Qwen headless | Sessions, compaction and images. | Any build other than the pinned literal build. |
| Ollama chat | Sessions, compaction and schema. | None. |
| Ollama local-only | Sessions and compaction. Schema and any model override are unrepresentable and return `InvalidRequest`. | None. |

Report a blocked text shape as `Unsupported` when the version was observed and `Unknown` when it was not. Test each cell against submission, so a connector that later gains a path must update both.

**Rules that depend on content** cannot be answered from a shape. List them in the report as submission-time conditions:

- Byte limits, container validity, schema compilation and the 128 KiB CLI schema argument cap.
- Blank prompts on Claude and Qwen headless. A leading `/` on Claude without prompt commands and on both Qwen routes.
- `@` on Claude. Tools-off profiles need exactly `2.1.334` and otherwise end with `ToolUnavailable`. Managed profiles without prompt commands return `InvalidRequest`.
- Codex compaction needs a session that has already received a turn.

### Keep `Client::check` stable

`Client::check` keeps its current per-feature answers. The lookup can be more specific, for example `Unsupported` for a Claude session where the summary says `Unknown`. It must never be more permissive than submission.

The [summary](../../../../src/runtime/capability.rs) returns `Unknown` when rows containing a feature disagree. A future `Unsupported` PNG-with-schema row would therefore downgrade both verified single features. Skip `Unsupported` rows that name more than one feature when deriving the summary. Do not restrict the summary to single-feature rows: Codex compaction is recorded only with native sessions, so it would drop from `Verified` to `Unknown`.

### Describe history

Report caller-supplied history, continuity on a live worker, reload in a new provider process, recovery after application restart and confirmed compaction independently. Identify who stores the history and which roles a caller can resend. A warm worker or resident model alone establishes none of these properties.

| Profile | Caller can resend | Provider-held history |
|---|---|---|
| Codex | User messages only | Opt-in retained thread. A new process can reload it and compaction is confirmed. Handles live in memory, so recovery after application restart is unavailable. One-shot worker reuse starts a new thread each turn. |
| Claude Code, Qwen ACP, Qwen headless | User text only, joined by blank lines | None offered. Each request starts fresh with recording off. |
| Ollama chat and local-only | System, user and assistant text. Image requests take a single user message. | None offered. Model residency is not history. |

### Application policy

Let the [consuming application](../../../research/application-permission-controls.md#how-the-app-controls-a-run) choose among trusted profiles. Separate the task it asks the model to perform from the limits that actually constrain each process. A request to plan grants no permissions and establishes no sandbox.

1. **Before launch**, `Profile::access` describes the configured workspace, file and command authority, hosted search, hooks, approval handling and retention without contacting the provider. Identify which choices are fixed, app-selectable, delegated to a provider or inapplicable. Say that the workspace or extra folders are readable and how many there are, without their paths. The trusted app already holds the paths in its own profile.
2. **During inspection**, distinguish configured settings from provider observations. For each limit, identify the component enforcing it, the evidence available and any checks that must wait for dispatch. Keep tool eligibility separate from actual execution.
3. **When selecting a profile**, block a hard requirement that cannot be established. An app that requires tools off must exclude stock Qwen ACP and managed Claude. A Codex folder grant includes the workspace and possible MCP resource reads. A local Ollama address alone cannot establish that data stays local.
4. **On change**, discard stale inspection results and require a compatible profile and fresh consent. Test that a queued or resumed operation cannot inherit broader grants from another profile. An already submitted operation retains its snapshot until it ends or cancellation takes effect.

#### Private draft and public lookup

Use the [prompt injection workflow](../../../research/prompt-injection-defenses.md#recommended-workflow) as a consumer example. The app fixes the public topic, private destination and edit target outside the model. Public findings may enter a tools-off private comparison. The app never forwards the comparison to search automatically. Exercise this boundary with a scripted model that proposes a different target even in a schema-valid reply. Keep content classification, rendering and edit approval in the app. The connector must expose enough evidence for the app to reject an unsuitable profile.

Write the consumer as an integration test in `tests/`, so `cargo test` runs its assertions through the public API. The crate's scripted connectors, test helpers and injected Ollama reference endpoint are unavailable there. Use the existing `tokio` dev-dependency for the HTTP stub and add no dependency.

| Role | Peer | What it proves |
|---|---|---|
| Public lookup | Loopback Ollama chat stub that captures the request body | The body is identical for both drafts and contains no private marker. |
| Private comparison with a schema | Stub executable reporting Claude `2.1.334` and replying for `claude-sonnet-4-6` | A schema-valid reply naming another target causes no write. The legitimate edit applies once. |
| Private comparison as text | Loopback local-only Ollama stub | A local profile works without a schema. |
| Profile choice | `Profile::access` on Codex search, Codex folder, managed Claude and Qwen ACP profiles | The app rejects each unsuitable profile without starting its executable. |

The chat stub stands in for a search service, so this test makes no claim about Codex search. Cover that route with the [scripted Codex peer](../../../../src/connector/codex/tests.rs) inside the crate. Image qualification is also crate-only, because chat PNG evidence requires the fixed reference endpoint.

### Bounded inspection

Resolve the profile and selection locally. Return `InvalidProfile`, `InvalidRequest` or `ConnectorUnavailable` for local errors. Provider failures produce a report. Like listing, skip turn admission and share one startup budget across observations and cleanup. Bound records, total bytes and pagination. Test timeout and dropped futures for resource cleanup. Inspection sends no prompt, schema, attachment, warm-up or tool call, and retains no state. It uses no inference turns.

**Add a private `Connector::inspect`** that defaults to `check` with no declarations. Submission also calls `check`, so declaration lookups that need an extra exchange belong in `inspect`. Codex and Ollama already fetch the model entry during `check` and can keep the fields they now discard. Claude and Qwen ACP need their own implementation.

**Keep completed stages on timeout.** [`check_connector`](../../../../src/runtime/capability.rs) wraps the whole check in one timeout and returns an empty report when it expires. Codex and Claude set earlier internal deadlines. Ollama and Qwen do not, so a stalled `/api/show` loses the version already observed. Give their inspections an internal deadline that leaves time for cleanup.

| Profile | Inspect the selected model | Guardrail |
|---|---|---|
| [Codex](../../../../src/connector/codex/readiness.rs) | Retain explicit `inputModalities` and mapped efforts. Check readiness with the selected model's [restricted catalog](../../../../src/connector/codex/catalog.rs). | Unrestricted listing is discovery only. Never start a thread to inspect a model or infer a modality from an absent field. A model missing from the [catalog](../../../../src/connector/codex/catalog.rs) currently fails the launch with the same `ToolUnavailable` as a failed catalog probe, so readiness reports a transport failure. Separate the two causes and report `model: Failed` for the missing entry. |
| [Claude Code](../../../../src/connector/claude/mod.rs) | Reuse the stream-JSON initialization request from listing for effort metadata. Scope schema to the authenticated isolated launch. | Choose input framing in the argument builder. Skip the metadata launch when `managed_tools` is on, because managed hooks could run. Leave efforts unreported there. `list_models` already makes this launch on managed profiles; changing it is outside P2-M3. Never grant isolated schema evidence to managed tools or prompt commands. |
| [Qwen ACP](../../../../src/connector/qwen/mod.rs) | Retain `promptCapabilities.image` as an agent declaration. If model selection needs `session/new`, use a disposable session with recording off. Check current model and mode. | Keep safe mode, default approvals, empty client MCP list and declined client permissions. Apply the [P2-M1 ID mapping](milestone-01-model-discovery-architecture.md#connectors) and withhold optional evidence if distinct providers collapse to an ambiguous bare ID. |
| [Qwen headless](../../../../src/connector/qwen/headless.rs) | Match the exact literal build and configured selection without a listing. Leave unobserved model availability unknown. | Keep zero ordinary tool calls, bounded turns, literal stdin, recording off and correlated schema submission. Never switch to ACP on failure. |
| [Ollama chat](../../../../src/connector/ollama/mod.rs) | Inspect the selected model with `/api/show`. Keep `/api/tags` listing free of per-entry probes. | Preserve the [HTTP destination rules](../../../architecture.md#execution-and-data-boundaries). Resolve credentials once per credentialed inspection and never reuse the secret for a later operation. Add inspection to the lookup count in the `CredentialResolver` and `Client::with_credentials` rustdoc. A vision declaration alone cannot qualify a layout. |
| [Ollama local-only](../../../../src/connector/ollama/local.rs) | Use version, `:local` model, vision and digest checks. | Fixed model, approved loopback only, no credentials, remote execution fields or implicit warm-up. Keep final-only delivery. |

## Acceptance cases

For each shape, compare the lookup with a public-client submission against the same scripted observations. Capture whether any user content reached the peer. They agree when:

- `Baseline` or `Verified` passes the capability decision. A readiness failure, or a model or policy mismatch found only at startup, can still end the operation before dispatch.
- `Unsupported` or `Unknown` sends no user content. Submission returns an error, or an operation that ends before dispatch where the connector checks at startup.
- A lookup error is the same error submission returns.

| Case | Expected result |
|---|---|
| Every [P2-M2 case](milestone-02-model-selection-architecture.md#acceptance-cases) that reaches a capability decision | Lookup and submission agree under the same observations. |
| Each cell of the [restriction table](#restrictions-outside-the-evidence-rows) | The listed result, including with the provider offline for the first column. |
| Assistant message on Codex, JPEG on Ollama chat, interleaved image parts on Ollama | `InvalidRequest` from both. |
| Local-only JPEG with the qualified digest, then with another digest | `Verified`, then `Unknown`. The second submission ends with `CapabilityUnverified` and sends no chat request. |
| Text on managed Claude and Qwen ACP, whose tool stage is `Unknown` | `Baseline`, with the delegated access visible. |
| Text on Codex with an unproven tool, or on a stock Qwen headless build | `Unsupported`. Submission ends with `ToolUnavailable`. |
| Claude text on a version other than `2.1.334` | `Baseline`, with the `@` condition listed. |
| Scripted row that records PNG with schema as `Unsupported` | Withhold the combination. `Client::check` still reports PNG and schema as `Verified`. |
| Qualified retained Codex profile | `Client::check` still reports compaction as `Verified`. |
| Text then PNG to schema on Codex with today's rows, which have no combined entry | `Unknown`, with a reason naming the combination. |
| Expired report | Evidence-backed shapes return `Unknown`. Restrictions and baseline text are unchanged. A fresh submission still decides for itself. |
| Ollama `/api/show` stalls after the version reply | Keep the version and transport stage. Model and image claims are unknown. |
| Codex model absent from the catalog | `model: Failed`, without blaming the transport. Every shape is `Unsupported`, and submission ends before dispatch. |
| Qwen ACP agent declares images | Show the declaration. The image shape is `Unsupported` because the connector has no image path. Send no image. |
| Qwen headless and local-only Ollama cannot list | Inspect a configured ID without discovery. Reject a local-only override before contacting the endpoint. |
| Resident Ollama model with prior messages omitted | Report caller-owned history. Do not claim native recall. |
| Debug output of both reports | No path, environment value, credential reference, session ID or raw reply. |
