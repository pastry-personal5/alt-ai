# P1-M13 — Refactoring architecture

Status: Done

Move provider rules into crate-private connectors, separate the API, runtime, and I/O modules, and give each shared concept a consistent name. Preserve the qualified behavior while updating public identifiers and the documentation that teaches them.

## Design

The [completion evidence](milestone-13-refactoring-overview.md#completion-evidence) records verification. The [phase changelog](changelog.md) records the owner's approval for public renames and a code and documentation review. Use the existing crate-private interface for built-in connectors. This keeps registration, tool policy, and qualification under the existing runtime contract. Keep configuration and connector selection keyed by connector and keep request options keyed by provider, so two connectors for the same provider can use the same option type.

### Module ownership

| Module | Owns |
|---|---|
| `src/lib.rs`, `src/api/` | Crate-root exports and public request, outcome, readiness, error, profile, and session types. Provider, connector, and option enums may contain provider-specific variants and simple identity projections. Keep implementation policy outside the API types. |
| `src/client.rs`, `src/session.rs`, `src/operation.rs` | Public entry points and handles. Keep session identity and handle construction together with session code. |
| `src/profile.rs` | Shared profile validation, resolved profile and scope identity, and shared path utilities used by connector validation. |
| `src/runtime/` | Request preparation, admission and gates, capability evidence, supervision and final publication. Keep event delivery with the operation. |
| `src/connector.rs`, `src/connector/{claude,qwen,codex,ollama}/` | Built-in registration, exhaustive configuration dispatch, crate-private connector and exchange contracts, and each connector's profile, request, launch and protocol rules. |
| `src/connector/cli.rs` | Shared CLI prompt assembly, executable resolution, common environment restrictions, login-path handling, and tool proof checks, parameterized where the connectors differ. |
| `src/transport/` | Process supervision, pipes, wire record decoding, and bounded HTTP reads. Accept resolved launch inputs and limits. |
| `src/testing.rs` | Shared fixture builders and isolated test helpers behind `#[cfg(test)]`. |

Split files by responsibility. Keep test modules next to the code they exercise and place shared PNG validation where both Codex and Ollama can use it.

### Connector rules

Keep the existing behavior of `check`, `open`, session setup and `Exchange`, including cancellation-safe startup and first-poll dispatch. Use exhaustive matches in the connector dispatch and API identity projections. Dispatch profile and request rules by configuration so existing scripted connectors registered under built-in IDs still exercise the correct policy.

| Existing rule | Target and invariants |
|---|---|
| `ResolvedProfile::resolve` and the profile accessors | Shared validation runs before per-connector resolution and registry lookup. Dispatch executable and path checks, credentials, protected paths, policy access, and endpoint handling to the connector or a shared CLI helper. Keep Codex filesystem and home checks in Codex. Keep URL normalization, credential-host checks, and endpoint-origin derivation in Ollama. |
| `Scope::default_codex_home` | Store the same optional path in a neutral `default_home` field. Keep the normalized configuration and existing distinctions intact. Codex implicit and explicit homes yield distinct scopes even when both refer to the same directory. Use equality and map lookup to test identity. Hash values for distinct scopes need not differ. |
| `ChildPeer::spawn`, `CliPipe::spawn`, and `probe` | Connector code provides executable, working directory, resolved environment inputs, and limits to the I/O layer. Preserve the cleared environment and the existing order of caller variables, `PATH` and `HOME`, connector overlays, and final removals or overrides. Codex owns the final `CODEX_HOME` removal and optional explicit value for both worker startup and probes. Preserve args, stdio, process groups, cleanup, and error mapping. |
| `Prepared::new` and CLI prompt assembly | Shared preparation validates common content, selects the model, and accounts for schema and timing budgets. Check connector-specific message roles during content validation. Dispatch prompt checks and return the adjusted request size before accounting for a schema. Use the same prompt helpers for validation and launch. Preserve Codex user-only requests, shared CLI user-only messages and leading-slash rejection, CLI separator bytes, and Claude's 10 MiB cap and empty and `@` checks. Preserve Qwen's existing empty-text and `@` handling. |
| Claude's special reconciliation timeout | Derive the policy from the selected connector configuration and pass it into supervision. Keep the check at the existing stop-reconciliation timeout, for dispatched operations without a terminal. A fake registered under the Claude ID and using Claude configuration must retain the same diagnostics. |

Keep readiness prompt-free, preserve the evidence keys and exact qualification scope, and retain current ownership of tool decisions. In particular, keep the P1-M12 Claude launch and its pre-dispatch tool rejection, Qwen's stock ACP policy and client-side permission decisions, Codex's configured tool and process restrictions, and Ollama's credential boundary. If a behavior change is needed, record it for separate review.

## Terminology

Apply the [project glossary](../glossary.md) by meaning.

### API migration

Keep crate-root exports, signatures, and semantics except for the changes listed here. Review public rustdoc, derived and custom `Debug` labels, and tracing alongside the renames. Provenance uses `connector` in place of `transport` where it identifies the integration. Preserve existing redaction and wire strings.

| Before | After |
|---|---|
| `Connector` (public struct), `Connector::run_once` | `Client`, `Client::run` |
| `Session::send` | `Session::run` |
| `Transport` | `ConnectorId` with the same four values |
| `Outcome::transport` | `Outcome::connector` |
| `ProfileConfig`, `ProfileConfig::transport()` | `ConnectorConfig`, `ConnectorConfig::connector()` |
| `CodexProfileConfig`, `OllamaProfileConfig`, `TurnLimits` | `CodexConfig`, `OllamaConfig`, `RequestLimits` |
| `Error::AdapterUnavailable` | `Error::ConnectorUnavailable` |

Keep `CheckReport::transport`, which reflects the connector's transport probe or initialization, and `Diagnostic::TransportFailed`, which describes I/O failure. Keep `ProviderOptions` and the public wire-record limit names `Limits::record_bytes` and `Diagnostic::RecordLimit` and clarify their rustdoc.

Mark `Provider`, `ConnectorId`, `ConnectorConfig`, `ProviderOptions`, `Capability`, `Diagnostic`, `Error`, `Event`, `ToolStatus`, and `FinalStatus` as `#[non_exhaustive]`. Document external matching with wildcard arms. Keep the remaining enum shapes unchanged in this milestone. Treat the renames and enum changes as source-breaking even though the crate is currently unpublished and the GU and BU cutovers are later in Phase 1.

For internal names, use `Connector` and `ConnectorCheck` for `Adapter` and `AdapterCheck`, `id()` for the connector trait's `transport()`, `Turn` and `SessionSetup` for `Work` and `SessionWork`, `ConnectorEvent` and `ConnectorEventKind` for runtime `Record` and `RecordKind`, and `WireRecords` and `WireRecordDecoder` for transport `Records` and `RecordDecoder`. Use `CapabilityEvidence` for runtime `Evidence` and describe `ProviderOptions::route()` as a provider and model lookup. Keep protocol-defined names intact.

## Implementation tasks

Run affected offline tests while iterating and the full Cargo gate once at the end. Keep mechanical moves separate from policy extraction so reviewers can compare executable behavior. Keep affected current documentation with each code change and finish the cross-repository review in Task 9.

### Task 1 — Record the baseline and define the glossary

- [x] Confirm P1-M12's completed disposition and use the established [milestone order](phase-1.md#milestones). Inspect the working tree and preserve unrelated edits. Record the baseline revision and any in-scope changes included in the baseline.
- [x] Record the offline test counts, ignored test inventory, and current provider-specific branches in shared modules in the [overview](milestone-13-refactoring-overview.md#baseline). Include `transport.rs` and inline production/test modules in the review.
- [x] Publish the indexed glossary and link it from `AGENTS.md` for future code, rustdoc, and documentation.

### Task 2 — Pin behavior and share test support

- [x] Reuse coverage for normalized Ollama scope and origin, Codex worker scope, Claude stop reconciliation, and Qwen and Claude prompt and policy checks. Add targeted cases for missing coverage before moving rules.
- [x] Cover Codex implicit versus explicit home identity, and keep revision and workspace separation covered. Check Ollama equivalent URL spellings and distinct endpoint paths, including separate scope versus shared origin behavior.
- [x] Use a valid-profile control with a missing registered connector, then a malformed profile to pin configuration failure before lookup. Preserve the failed-configuration readiness report and the current order of request validation before lookup.
- [x] Test exact and one-byte-over request budgets for all four connector configurations. Count the two CLI separator bytes only for Claude and Qwen. Keep coverage for Codex role rejection, Claude's stricter rules, and schema size accounting against the remaining budget.
- [x] Cover effective child environment ordering, including default and explicit `CODEX_HOME`, using existing scripted process tests where possible. Record before-and-after coverage for startup and probes.
- [x] Move shared fixture directories, CLI profile builders, executable writers, and isolated log helpers into `src/testing.rs`. Preserve distinct coverage, exact subprocess test selectors, and opt-in live behavior.

### Task 3 — Move modules and registration

- [x] Move each connector and its submodules into the connector directory. Move the shared CLI helper and separate transport and API modules. Keep crate-root public paths valid during moves.
- [x] Move connector and exchange interfaces and built-in construction out of `runtime.rs`. Keep admission and evidence policy in the runtime. Preserve registry contents and existing fake-connector injection.
- [x] Update relative fixture includes, exact subprocess test names, and current documentation paths in the moves. Run affected fixtures and subprocess tests.

### Task 4 — Move profile and launch policy to connectors

- [x] Extract profile resolution per connector. Keep shared configuration validation before connector dispatch and preserve errors, normalization, scope identity, and protected-path semantics. Keep shared credential-related environment restrictions even where a prefix names another provider.
- [x] Move Codex launch environment handling out of the process layer. Use provider-neutral launch inputs for transport functions and update readiness probes and workers as well as operation startup. Run profile, process, readiness, and scope regressions.

### Task 5 — Move request and stop policy to connectors

- [x] Extract connector-specific request checks and use the same prompt construction in preparation and dispatch for each CLI connector. Preserve size accounting, compact and session behavior, and rejection before admission.
- [x] Move the Claude reconciliation rule behind the configuration dispatch. Preserve its timeout condition and the diagnostics when the exchange ends or fails. Run the targeted tests before and after the move.

### Task 6 — Split runtime and transport responsibilities

- [x] Separate admission, request preparation, capability matching, supervision, and final publication from the public client and session entry points. Split transport by process, pipes, wire records, and HTTP. Keep deadline starts, `select!` ordering, cancellation, and cleanup order intact.
- [x] Split remaining production files over 800 lines by responsibility. Run affected tests, review the ownership boundary, and check file sizes.

### Task 7 — Apply names and evolve the public API

- [x] Apply the internal and [public rename map](#api-migration). Coordinate the private trait rename with the public struct rename so the crate still compiles. Update Rust callers, live harnesses, rustdoc, documented API examples, and renamed tracing or diagnostic assertions together.
- [x] Apply the listed `#[non_exhaustive]` annotations. Check external integration tests, which compile as downstream crates. Record the source-breaking changes for consumers and preserve operational assertions.

### Task 8 — Prove the built-in extension path

- [x] Add a test-only Echo connector under `src/connector/`, with test-only identity and configuration variants and exhaustive dispatch. Register it in the built-in registry under `#[cfg(test)]` and use `Client::new()`. Existing test injection does not count as this proof.
- [x] Submit one request through `Client::run` and await the outcome without taking the stream. Submit another and consume events to closure before comparing streamed text with the final outcome. Assert the completed status, connector and provider provenance, and echoed text. Keep the Echo variant out of production builds and public rustdoc.
- [x] Record the actual registration and configuration touchpoints for the contributor guide. Explain where provider options change when a connector introduces a new provider or needs new options.

### Task 9 — Update documentation and handoffs

- [x] Review all maintained Markdown and public rustdoc. Update the README, user and troubleshooting guides, architecture diagrams and lifecycle, product-scope terminology, examples, and glossary. Include an old-to-new API table, the public enum matching change, and the intended provenance label change.
- [x] Add “Adding a connector” to the contribution guide using the proven touchpoints from Task 8. Cover local tests, connector policies, and the existing evidence and qualification process.
- [x] Update the documentation index, fixture inventory and support matrix, and current cross-references in milestone plans and evidence. Fix source links, renamed heading fragments, and runnable Cargo selectors. Keep historical results, versions, dates, executed commands, and provider excerpts exact. When an old command is still needed for reproduction, label it historical and give its current equivalent separately. Leave archived material as a historical record.
- [x] Update the P1-M12 Claude regression handoff, the P1-M14 opt-in plan's references to the current Claude configuration and launch boundaries, and the P1-M8 release plan's API and live-suite commands. Keep the current qualification assertions and release requirements.
- [x] Compile maintained Rust examples in an external consumer against the crate. Check every added or changed relative link and heading fragment, plus inbound links to moved files and renamed anchors. Compare current selectors with the compiled test inventory and review changed code spans for wire fields, CLI flags, provider literals, and historical commands.

### Task 10 — Verify and record completion

- [x] Run [Verification](#verification) and attach results to the [overview checklist](milestone-13-refactoring-overview.md#completion-checklist). Leave any blocked item unchecked and record the command and blocker.
- [x] When all criteria hold, mark P1-M13 Done in its plans and the phase plan, and record the architecture and API handoff in the changelog.

## Verification

- Run the [standard Cargo gate](../contribution-guide.md#required-validation) and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`. Run `cargo test -- --ignored --list` to compile test targets and list ignored tests without dispatching live prompts. Compare offline passes and test inventory with the baseline and account for renamed or relocated tests.
- Search the working tree, including new source files, for built-in identity references and policy literals in shared production modules. For example, use `rg -n '(Provider|ConnectorId|ConnectorConfig)::|CODEX_HOME|CLAUDE_CONFIG_DIR|QWEN_HOME|10 \* 1024 \* 1024' src`. Review aliases, `Self` matches, and inline test modules manually. The only production identity references outside connector modules should be public type definitions, data projections, and public examples. Platform and cross-provider security rules may remain shared when they apply uniformly.
- Search old API identifiers, including compound names such as `CodexProfileConfig`, and review ambiguous terms in context. The migration table, explicitly historical references, protocol identifiers, and terms used with their glossary meaning are expected. Review files outside `docs/archive/` for documents marked Archived before changing them.
- Check line counts with `rg --files src -g '*.rs' -g '!**/tests.rs' -g '!**/tests/**' -g '!testing.rs' -g '!**/echo/**' | xargs wc -l`. Inspect mixed files by counting production code separately and treat the Echo-only module as test code.
- Validate the documentation and handoffs in [Task 9](#task-9--update-documentation-and-handoffs). P1-M8 runs live requalification on the release candidate.
