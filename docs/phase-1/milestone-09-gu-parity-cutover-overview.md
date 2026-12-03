# P1-M9 — GU parity and cutover

Status: Active

Replace GU's in-tree Qwen Code, Claude Code, and Codex adapters with the qualified `alt-ai` package in one cutover. First, each existing GU connector workflow must reach parity or get a disposition the owner accepts. See the [architecture plan](milestone-09-gu-parity-cutover-architecture.md) for the gap analysis, bridge design, and verification.

## Prerequisites

- P1-M8 is done. Start from the revision and archive digest in its [candidate record](milestone-08-release-qualification-overview.md#candidate-record) and from its [P1-M9 handoff](milestone-08-release-qualification-overview.md#p1-m9-handoff).
- The prior GU baseline was `02d5a9f`. The checkout is now clean at `dba0038`, which adds P1-M48 editor documentation. Use a separate GU branch for the cutover and recheck the baseline at its parent.
- GU's contributor rules require work inside an active GU milestone and approval before dependency changes. Create a GU milestone for the cutover that links to this plan, before any GU edit. The owner approved the dependency change (D5).
- D1–D6 authorize Claude implementation, Qwen probes, and the downstream work subject to the Qwen decisions. Resolve any Qwen fallback with the owner before building on it.
- Live parity runs have no request ceiling (D6). They use synthetic diary inputs, disposable workspaces, and the reference logins. Use the [live-test models](../contribution-guide.md#live-tests).

## Scope

- In: GU's three agent actions on its three CLI providers. *Chat* streams text, and paragraph review uses the chat path. *Generate candidate* and *Illustrated* request JSON Schema output. Also in scope: profile checks, cancellation, host shutdown, and GU's run diagnostics.
- In: a GU adapter that implements GU's existing `AgentRunner` port on `alt_ai::Client`. Prompt assets, domain validators, the job layer, and the UI stay unchanged.
- In: `alt-ai` changes that close an approved gap. These need a new artifact that passes the P1-M8 package and live gates.
- In: one GU cutover change. Roll back by reverting it.
- Out: Apple Foundation Models and the shared process supervisor that its adapter and GU's image commands use. These stay in GU.
- Out: Ollama, which GU doesn't use; BU, which is [P1-M10](phase-1.md#milestones); and registry publication.

## Decisions before implementation

The [parity matrix](milestone-09-gu-parity-cutover-architecture.md#parity-matrix) has the evidence behind each item.

The owner decided D1 through D6 on 2026-12-03. Each outcome is in the last column. The Qwen parts of D1 and D3 depend on probes.

| ID | Gap | Options | Owner decision |
|---|---|---|---|
| D1 | Structured output. GU sends a JSON Schema to all three CLIs for Generate candidate and Illustrated. `alt-ai` qualifies schema only on Codex, for one-shot turns with tools off. Claude schema is disabled because the CLI's built-in `StructuredOutput` tool trips the tools-off policy. Qwen ACP schema is unqualified. | (a) Qualify Claude schema with only `StructuredOutput` admitted, and Qwen ACP schema, in `alt-ai`. (b) Claude and Qwen send text, and GU relies on its domain validators alone. (c) Offer these actions on Codex only. | (a). Probe Qwen ACP first. If it can't carry a schema, the owner chooses again for Qwen. |
| D2 | Claude effort. GU's Claude assets pin `reasoning_effort: low`. `alt-ai` sends no effort to Claude, and `ProviderOptions::Claude` carries only `model`. | (a) Add a Claude effort option. Adding a field is source-breaking, so it needs a version decision. (b) Accept Claude's default effort in GU. | (a), shipped in the same new artifact as D1 under version `1.1.0`. The owner accepts the small source break because no project uses the private 1.0.0 yet. |
| D3 | Qwen tool posture. GU runs headless Qwen with `--safe-mode` and `--max-tool-calls 0`, so no tool sees diary content. `alt-ai` uses stock ACP with Qwen's default approvals and built-in tools, as decided in [product scope](../product-scope.md#decided--ask-before-changing). | (a) Accept the stock posture for GU, with an empty private workspace. (b) Add a tools-off Qwen launch to `alt-ai`. This changes a decided item and needs proof that ACP honors the cap. (c) Remove Qwen profiles from GU. | Probe (b). If ACP ignores the cap, stop and bring the evidence to the owner. |
| D4 | Shared supervisor. GU's Apple adapter and `image.rs` use `agent_connectors::process` and `runtime`. GU's configuration uses `select_executable`. | (a) Keep the `agent-connectors` crate and delete only its Qwen, Claude, Codex, protocol, and output modules. (b) Move the shared modules into `diary-infrastructure` and delete the crate. | (a) |
| D5 | GU dependencies. `diary-infrastructure` gains `alt-ai` and Tokio with `rt`. `alt-ai` adds `jsonschema`, `tracing`, and their dependencies to GU's exact-pinned workspace. | Source: (a) vendor the digest-verified archive in GU, or (b) use a path outside the GU repository. | (a). Add the vendored path to `workspace.exclude`, because Cargo otherwise makes path dependencies inside the workspace members, and update GU's third-party notices. |
| D6 | Live budget. GU's Qwen live tests have been exempt for GPU throttling since 2026-11-06. P1-M8 ran Qwen live on 2026-12-03. | Set request ceilings per provider, and state whether the Qwen exemption still applies. | No request ceiling. Count requests anyway. The Qwen exemption stays, so Qwen cells are reported as "exempt: GPU throttling", not as passed. |

Record each decision in the [Phase 1 changelog](changelog.md). If D3 changes the Qwen policy, also update [product scope](../product-scope.md).

The [Qwen probe record](evidence/qwen-code.md#p1-m9-gu-parity-probes) shows that ACP rejects the headless schema flag and uses a separate tool limit. Following the owner's instruction to fix the blockers, qualify a separate Qwen headless route for GU that preserves schema and the tools-off posture. Existing ACP profiles keep their current policy.

After headless Qwen expanded file references in both input formats, the owner chose to qualify a Qwen build with literal input. GU's Qwen profile will select the verified build explicitly.

The [Claude qualification](evidence/claude-code.md#p1-m9-schema-and-effort-preflight) passed after the reference login was restored.

## Completion checklist

- [x] D1 through D5 are recorded in the [changelog](changelog.md).
- [x] D6 and the GU process decision are recorded in the [changelog](changelog.md).
- [x] Record the Qwen D1 and D3 probe outcomes. [Installed CLI and ACP findings](evidence/qwen-code.md#p1-m9-gu-parity-probes).
- [x] Qualify the Qwen headless fallback with the separately built literal-input executable. Verified exact prompt transfer, text and stream reconciliation, both GU schemas, the ordinary-tool cap, cancellation cleanup, and the GU GPU exemption. [Literal build evidence](evidence/qwen-code.md#literal-input-build).
- [ ] GU has an active cutover milestone with a link to this plan and its own acceptance checklist before GU source or manifest edits.
- [ ] At the cutover base revision, GU's [baseline](milestone-09-gu-parity-cutover-architecture.md#gu-baseline) is confirmed: one user prompt on stdin, no system messages, and the asset model and effort pins. Any `model: default` asset that is dispatched has a mapping.
- [x] Claude schema has offline and live evidence for the isolated structured-output route. Two authenticated Sonnet 4.6 turns used the explicit low effort pin on Claude Code 2.1.334. [Evidence](evidence/claude-code.md#p1-m9-schema-and-effort-preflight).
- [x] The isolated Claude profile preserves literal file references on CLI 2.1.334. The loopback test preserved the complete synthetic prompt without attaching the referenced file and the Cargo regression passed. [Literal-input probe](evidence/claude-code.md#p1-m9-schema-and-effort-preflight).
- [x] The 1.1.0 candidate passed the [P1-M8 package and consumer checks](milestone-08-release-qualification-architecture.md#package-verification-and-gu-handoff). [Candidate record](#110-candidate-record).
- [ ] GU's bridge runs on one long-lived runtime owned by the host. Tests call it from a plain thread and from inside `spawn_blocking`. A cancel token that becomes set reaches `Operation::cancel`.
- [ ] Each GU profile has a stable private workspace outside the paths `sweep_stale_runs` deletes. Tests cover worker reuse across consecutive Codex runs and workspace selection after a profile reload.
- [ ] Offline GU tests cover the mappings for profile checks, events, outputs, errors, and diagnostics. Fields with no `alt-ai` source are recorded as absent.
- [ ] Host shutdown drops the client. A test shows that no Codex worker or other connector process outlives it.
- [ ] GU's provider wire tests and their fixtures are removed or replaced, and references in `scripts/check-versions.mjs`, `tests/architecture.test.js`, and `.prettierignore` are updated.
- [ ] Every cell of the [parity matrix](milestone-09-gu-parity-cutover-architecture.md#parity-matrix) is a pass with live evidence, a disposition the owner accepted, or, for Qwen, "exempt: GPU throttling" with offline coverage.
- [ ] GU's full gate passes on the cutover revision. In an isolated checkout, revert the cutover, verify that the tracked tree matches its parent, and build that tree.
- [x] The [standard Cargo gate](../contribution-guide.md#required-validation) passed on the clean alt-ai candidate.
- [ ] Docs are updated: GU docs under GU's rules, the `alt-ai` [support matrix](evidence/README.md) and user guide for any API or scope change, the P1-M9 status in [Phase 1](phase-1.md), and a handoff to P1-M10.

## Interim verification

The draft Claude and Qwen work passed formatting, Clippy with warnings denied, and the full offline Cargo suite on 2026-12-03. The suite needed local loopback for Ollama fixtures. The standard gate remains a requirement on the final candidate.

## 1.1.0 candidate record

| Item | Identifier |
|---|---|
| Clean source revision | `c09b956bccfa1e0897d4aa685cc447f13c1449f7` |
| Private archive | [alt-ai-1.1.0.crate](../../target/release-qualification/c09b956bccfa1e0897d4aa685cc447f13c1449f7/alt-ai-1.1.0.crate) |
| SHA-256 | `287afbe1182658a64c02c6a9a2ed54f15cfc5806db19226496d7519dd67a4553` |
| Source snapshot | [Git bundle](../../target/release-qualification/c09b956bccfa1e0897d4aa685cc447f13c1449f7/source.bundle) |

Formatting, offline Clippy, offline tests, rustdoc with warnings denied, and Cargo package verification passed from the clean candidate. The archive contains 121 files and the extracted archive passed the same offline suite with 199 tests and 15 ignored. An independent consumer compiled all four documented profile constructors and passed synthetic loopback readiness, ordered streaming, one-shot completion, and repeated outcome retrieval against the extracted archive. The isolated GU cutover branch uses the digest-checked archive.

| Candidate live scope | Result |
|---|---|
| Claude tools-off text | The default launcher had updated to 2.1.335. Text, streaming, cancellation, and tools-off checks passed in four inference requests. |
| Claude schema and low effort | The exact schema selector rejected the newer launcher before inference. The explicit 2.1.334 binary passed with one Sonnet 4.6 request, schema validation, and process cleanup. Pin the tested binary for GU schema and literal-input runs. |
| Codex text | The selected 0.172.0 reference profile passed the baseline with GPT-5.6-Luna after correcting the selected Codex home. Five turns covered text, streaming, effort, cancellation, and independent completion. The failed readiness attempt sent no prompt. |
| Stock Qwen ACP text | Text and streaming passed on 0.28.4. Cancellation won on the exact retry after the first turn completed too soon. Four requests ran across the test and retry. Stock ACP is a separate profile from the [GU literal-input build](evidence/qwen-code.md#literal-input-build). |
| Ollama text | The 0.40.3 loopback reference endpoint passed one-shot text, streaming, concurrent cancellation, and independent completion. |
