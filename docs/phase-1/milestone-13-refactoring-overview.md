# P1-M13 — Refactoring

Status: Done

Make alt-ai easier to maintain and extend before 1.0.0. Move connector rules to their owners, give the public API and internal code consistent names, and update the documentation and release handoffs while preserving qualified behavior. See the [architecture and implementation plan](milestone-13-refactoring-architecture.md).

## Prerequisites

- Start after the completed [P1-M12 Claude text-only disposition](milestone-12-cli-tool-qualification-overview.md). Use its offline Claude regressions during the refactor.
- Follow [Phase 1 order](phase-1.md#milestones). P1-M14 uses the new Claude connector boundaries, and P1-M8 requalifies the release candidate.

## Scope

- Define a glossary and apply it to source, tests, public rustdoc, and maintained documentation. Update the public entry point, connector identity and configuration names, and the listed extensible enums before downstream migration.
- Keep built-in connectors crate-private. Move profile, request, launch, and protocol rules to connector modules. Separate the public API, runtime, and provider-neutral transport. Share test fixture support and exercise built-in registration with a test-only connector.
- Preserve request and profile validation, credential handling, tool and capability policy, scope identity, one-shot and streaming behavior, terminal reconciliation, cancellation, cleanup, timing and limits. Apply only the planned public names and terminology changes to diagnostic text, debug labels, and tracing.
- Update consumer documentation, developer instructions, current evidence references, and downstream handoffs in the [documentation task](milestone-13-refactoring-architecture.md#task-9--update-documentation-and-handoffs).
- Public connector registration, dependency or build-tool changes, policy or feature changes, and live qualification fall outside this milestone. Archived documents and the facts recorded by prior qualification runs remain historical records.

## Baseline

Baseline revision `3d8ac0a`. The working tree contained the P1-M13 plans and their index, changelog, Phase 1, and P1-M8 references. Source and test files matched the baseline revision.

- `cargo test -q` passed with loopback socket access. The library target passed 182 tests and ignored 12. The Codex integration target ignored six, the Ollama integration target ignored one, and there were zero doctests.
- `cargo test -- --ignored --list` listed 19 ignored tests. The library inventory includes the Claude and Qwen text suites, four optional-capability checks, and four subprocess fixture entry points. The integration targets contain the six Codex live checks and one Ollama live check.
- Provider-specific rules were in `src/profile.rs` (validation, login paths, endpoint origin), `src/runtime.rs` (construction, role and prompt checks, stop reconciliation), `src/cli.rs` (Claude prompt limits and restrictions), and `src/transport.rs` (CLI profile dispatch and Codex environment handling).

## Completion checklist

- [x] Record the baseline and publish the glossary, indexed in `docs/README.md` and referenced by `AGENTS.md`.
- [x] Verify that connector-specific policy resides in connector modules and that the API, runtime, and transport follow the documented ownership boundary. Production files contain at most 800 lines of production code.
- [x] Preserve and pass the offline regression suite, including scope and origin identity, validation order and byte boundaries, child environment ordering and cleanup, and Claude stop reconciliation. Account for changes to test counts and selectors.
- [x] A test-only Echo connector added through built-in registration passes one-shot and streaming checks through the public client. The contributor guide records all extension touchpoints.
- [x] Review the API migration against the rename map and glossary, compile the external integration tests and ignored live suites, and build rustdoc with warnings denied.
- [x] Complete [Task 9](milestone-13-refactoring-architecture.md#task-9--update-documentation-and-handoffs). Compile maintained external examples, verify changed links and runnable selectors, and confirm that the P1-M12 regressions, P1-M14 Claude plan, and P1-M8 release instructions use the refactored API and layout.
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and record the evidence. Update the phase status, changelog, and documentation index.


## Completion evidence

- The [connector registry](../../src/connector.rs) owns built-in registration and configuration dispatch. The ownership review found no connector-specific implementation rules in the client, runtime, or transport. The largest production file is the [Codex connector module](../../src/connector/codex/mod.rs) at 793 lines.
- `cargo test -q` passed 188 library tests, six more than the baseline. The added cases cover Codex scope identity, validation order, request-size boundaries, Codex environment precedence in probes and workers, and both Echo request modes. All baseline test cases and 19 ignored entries are accounted for. The moved Claude, Qwen, Codex, and Ollama tests use their new module paths. See the [fixture inventory](evidence/offline-fixtures.md#p1-m13-cases).
- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` passed. The production rustdoc has no Echo variants. The ignored inventory compiled and each [release selector](milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix) matched the intended tests.
- All four [user-guide Rust examples](../user-guide.md) compiled in a separate Cargo consumer. The maintained Markdown review checked 766 repository-relative links and heading references and verified that prior qualification commands remain recorded. The [contribution guide](../contribution-guide.md#adding-a-connector) documents the touchpoints exercised by Echo.
- The [Claude regression handoff](milestone-12-cli-tool-qualification-overview.md#release-handoff), [Claude opt-in plan](milestone-14-claude-managed-tools-architecture.md#profile-and-policy), and [release plan](milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix) use the current API and layout. Live qualification runs on the P1-M8 release candidate.
