# AGENTS.md

Instructions for contributors and AI coding agents. This is the single source of agent instructions; `CLAUDE.md` imports it with `@AGENTS.md`.

## Project

`alt-ai`: alt-ai is a Rust package that manages communication between applications and AI endpoints.

See [README.md](README.md) for the overview and [docs/product-scope.md](docs/product-scope.md) for product-wide decisions. Setup and contribution rules are in [docs/contribution-guide.md](docs/contribution-guide.md); other docs are indexed at [docs/README.md](docs/README.md).

## Agent workflow

- Work only on a clear task in the active milestone. Read its plans, relevant design docs, and applicable "Undecided" items first.
- Before implementation, add a verifiable completion checklist to the milestone overview. Check items only when evidence exists.
- Keep implementation, tests, and affected docs together. Follow the [milestone definition of done](docs/development-process.md#definition-of-done). If a command cannot run, leave its item unchecked and report the blocker.
- Ask before building on an undecided item, changing dependencies or build tools, deleting user data, or broadly restructuring the repository. Other work within the approved task and milestone may proceed.
- Follow the active phase and milestone order in `docs/roadmap.md` unless the phase plan says otherwise. Create the roadmap when planning the first phase.

## Decided — ask before changing

- **Product-wide decisions:** See [docs/product-scope.md](docs/product-scope.md).
- **Process:** numbered phases contain numbered milestones; milestone numbering restarts per phase. IDs use `P1-M2`. See [docs/development-process.md](docs/development-process.md).
- **Live-test models:** use GPT-5.6-Luna or Sonnet 4.6 where possible. See [live tests](docs/contribution-guide.md#live-tests).

## Undecided — ask before inventing

Add open product and architecture questions here.

- **P2-M2 capability report, generation settings, and session option shape:** See the [remaining choices](docs/phase-2/milestone-02-backend-capabilities-overview.md#prerequisites-and-decisions).
- **Phase 2 release version and timing:** Deferred by the owner. Do not bump, tag, or publish. See [P2-M3](docs/phase-2/milestone-03-capability-experiments-overview.md#prerequisites).

## Environment and commands

See the [contribution guide](docs/contribution-guide.md#setup-and-development) for the Rust toolchain, Cargo commands, and validation.

## Code conventions

- Use `cargo fmt --all` to format Rust code.
- Document public APIs with rustdoc comments.
- Use the [project glossary](docs/glossary.md) in code, rustdoc, and documentation.
- Use `Result` for recoverable errors.

## Dependencies

Approved dependencies must have licenses compatible with Apache-2.0.

## Documentation

- `README.md` is user-facing. `AGENTS.md` holds contributor rules. Store topic research in `docs/research/` and numbered milestone documents with their phase.
- Use lowercase kebab-case filenames. Start each doc with a title, `Status:` line, and one- to three-sentence summary.
- Add every doc to [docs/README.md](docs/README.md). Follow [docs/development-process.md](docs/development-process.md) for phase and milestone plans.
- Update affected docs with code. Update `README.md` for user-visible changes, [docs/product-scope.md](docs/product-scope.md) for product-wide decisions, and this file for contributor tooling, commands, or workflow decisions.
- Link instead of copying facts.
- Mark concluded research `Archived` in place. Move other completed or superseded docs to `docs/archive/` and completed phase directories to `docs/archive/phases/`, then fix links. Archived docs are not maintained.

## Token efficiency

- Skip build/dependency output (`target/`), lockfiles, `LICENSE`, and `docs/archive/` unless needed. Search with `git grep` or `rg`.
- Start at `docs/README.md` and read only relevant docs or sections.
- Keep logs short with quiet flags or filtering. Run affected tests while iterating and the full gate once at the end.
- Consult only the needed dependency source/module for API details.
- Make targeted edits; inspect `git diff --stat` before a full diff.
- Reply with concise summaries, not raw logs.
