# AGENTS.md

Instructions for contributors and AI coding agents. This is the single source of agent instructions; `CLAUDE.md` imports it with `@AGENTS.md`.

## Project

`alt-ai`: alt-ai is a Rust package that manages communication between applications and AI endpoints.

See [README.md](README.md) for the overview and [docs/product-scope.md](docs/product-scope.md) for product-wide decisions. Setup and contribution rules are in [docs/contribution-guide.md](docs/contribution-guide.md); other docs are indexed at [docs/README.md](docs/README.md).

## Agent workflow

- Work only on a clear task in the active milestone. Read its plans, relevant design docs, and applicable "Undecided" items first.
- Before implementation, add a verifiable completion checklist to the milestone overview. Check items only when evidence exists.
- Keep implementation, tests, and affected docs together. A milestone is done only when its checklist is complete and the gate passes: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`. If a command cannot run, leave its item unchecked and report the blocker.
- Ask before building on an undecided item, changing dependencies or build tools, deleting user data, or broadly restructuring the repository. Other work within the approved task and milestone may proceed.
- Follow the active phase and milestone order in `docs/roadmap.md` unless the phase plan says otherwise. Create the roadmap when planning the first phase.

## Decided — ask before changing

- **Product-wide decisions:** See [docs/product-scope.md](docs/product-scope.md).
- **Process:** numbered phases contain numbered milestones; milestone numbering restarts per phase. IDs use `P1-M2`. See [docs/development-process.md](docs/development-process.md).

## Undecided — ask before inventing

Add open product and architecture questions here.

- **Codex filesystem server version (P1-M6):** which exact version of the chosen package the live tests use. Get approval before installing it for Task 8. See the [open questions](docs/phase-1/milestone-06-codex-app-server-design-notes.md#open-questions).

## Environment

- A stable Rust toolchain with Cargo.
- The `rustfmt` and `clippy` components (`rustup component add rustfmt clippy` when using rustup).

## Commands

```sh
cargo build                                # build the library
cargo test                                 # run the tests
cargo fmt --all                            # format the Rust code
cargo clippy --all-targets -- -D warnings  # lint and treat warnings as errors
```

## Code conventions

- Use `cargo fmt --all` to format Rust code.
- Document public APIs with rustdoc comments.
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
