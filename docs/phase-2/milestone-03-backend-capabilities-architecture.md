# P2-M3 architecture — Capability inspection

Status: Proposal

Report what a selected model and profile can do, using the same rules as submission. The [overview](milestone-03-backend-capabilities-overview.md) gives the sequence and completion criteria. The owner chose the [full report](milestone-03-backend-capabilities-overview.md#decisions). Public names below are proposals.

## Describe what the selected profile can do

Propose `Client::capabilities(&Profile, Option<&str>) -> Result<CapabilityReport, Error>` as an async query. A caller can inspect a configured ID even when listing is unavailable. Listing a model says nothing about its eligibility for a specific optional request.

Define the report in the [check API](../../src/api/check.rs). Return the selected ID, observed version and readiness stages, provider declarations with their source, selectable options, history requirements and qualification rules. Distinguish a declaration about a model from one about an agent. Keep unknown effort names display-only. Exclude secrets, private paths, session IDs and raw provider replies.

Propose a local `report.support(&RequestShape)` lookup. The shape carries the operation (one-shot, session turn or compaction), session lifetime where relevant, ordered messages with roles and part kinds including MIME type, output kind and typed generation choices. Derive image count from parts and take policy and model from the report. The lookup takes no text, bytes or schema value and performs no I/O. Reuse the [request shape](milestone-02-model-selection-architecture.md#2-match-the-whole-request) and matcher from P2-M2. The report is advisory: submission always makes its own decision.

Check representability and policy first. For valid shapes, distinguish baseline text from requests that require [`CapabilityStatus`](../../src/api/check.rs). An absent effort list leaves provider support unreported. Preserve typed options that work without discovery. Validate content, schema, byte limits and admission separately at submission.

| Decision | Meaning for the caller |
|---|---|
| Representable plain text | No optional qualification is required. Keep readiness and generation restrictions visible. A successful handshake cannot predict inference success. |
| `Verified` | Exactly one applicable, unexpired qualification covers the whole optional request. |
| `Unsupported` | A connector restriction, profile policy or demonstrated incompatibility rules out this use. Identify the restriction. |
| `Unknown` | Evidence is missing, stale, ambiguous or outside scope. Distinguish a failed observation from an untested combination. |

Return a typed, sanitized reason with the decision. Propose a new non-exhaustive result type for the lookup, because `CapabilityStatus` is exhaustive and has no value for baseline text. Reevaluate observation expiry on every lookup. Both `Unknown` and `Unsupported` withhold optional requests. Keep the per-feature summary in `Client::check` for compatibility. That summary returns `Unknown` when rows containing a feature disagree, so an `Unsupported` PNG-with-schema row would downgrade both verified single features. Derive the summary from single-feature rows, or store combined restrictions separately, and test it. For example, two verified summary entries for PNG and schema can coexist with `Unknown` for PNG **with** schema. Leave cancellation evidence independent of request eligibility. Ollama chat records sessions and compaction as `Unsupported` under the one-shot mode, so a session shape finds no row and would report `Unknown`. Apply connector restrictions before matching rows by mode.

### Describe history

Report caller-supplied history, continuity on a live worker, reload in a new provider process, recovery after application restart and confirmed compaction independently. Identify who stores the history and which roles a caller can resend. A warm worker or resident model alone establishes none of these properties.

### Application policy

Let the [consuming application](../research/application-permission-controls.md#how-the-app-controls-a-run) choose among trusted profiles. Separate the task it asks the model to perform from the limits that actually constrain each process. A request to plan grants no permissions and establishes no sandbox.

1. **Before launch**, describe the configured workspace, file and command authority, hosted search, hooks, approval handling and retention without contacting the provider. Identify which choices are fixed, app-selectable, delegated to a provider or inapplicable. Leave private paths in the trusted app's own settings.
2. **During inspection**, distinguish configured settings from provider observations. For each limit, identify the component enforcing it, the evidence available and any checks that must wait for dispatch. Keep tool eligibility separate from actual execution.
3. **When selecting a profile**, block a hard requirement that cannot be established. An app that requires tools off must exclude stock Qwen ACP and managed Claude. A Codex folder grant includes the workspace and possible MCP resource reads. A local Ollama address alone cannot establish that data stays local.
4. **On change**, discard stale inspection results and require a compatible profile and fresh consent. Test that a queued or resumed operation cannot inherit broader grants from another profile. An already submitted operation retains its snapshot until it ends or cancellation takes effect.

#### Private draft and public lookup

Use the [prompt injection workflow](../research/prompt-injection-defenses.md#recommended-workflow) as a consumer example. The app fixes the public topic, private destination and edit target outside the model. Public findings may enter a tools-off private comparison. The app never forwards the comparison to search automatically. Exercise this boundary with a scripted model that proposes a different target even in a schema-valid reply. Keep content classification, rendering and edit approval in the app. The connector must expose enough evidence for the app to reject an unsuitable profile.

Write the consumer as an integration test in `tests/`, so `cargo test` runs its assertions through the public API. The crate's scripted connectors and test helpers are unavailable there. Use a loopback Ollama stub and a stub CLI executable.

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

## Acceptance cases

For each shape, compare the local lookup with a public-client submission against the same scripted observations. Capture whether any user content reached the peer.

| Case | Expected result |
|---|---|
| Every [P2-M2 case](milestone-02-model-selection-architecture.md#acceptance-cases) that reaches a capability decision | Lookup and submission agree under the same observations. |
| Scripted row that records PNG with schema as `Unsupported` | Withhold the combination. `Client::check` still reports PNG and schema as `Verified`. |
| Text then PNG to schema with today's rows, which have no combined entry | `Unknown`, with a reason naming the combination. |
| Expired report | Optional shapes return `Unknown`. A fresh submission still decides for itself. |
| Qwen agent declares images but the destination is unresolved | Show the declaration and `Unknown` qualification. Send no image. |
| Qwen headless and local-only Ollama cannot list | Inspect a configured ID without discovery. Reject a local-only override before contacting the endpoint. |
| Session shape on Ollama chat | `Unsupported`, matching the `Client::check` summary. |
| Resident Ollama model with prior messages omitted | Report caller-owned history. Do not claim native recall. |
