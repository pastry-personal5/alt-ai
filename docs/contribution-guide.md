# Contribution Guide

Status: Active

How to set up `alt-ai`, validate a change, write commit messages, and open a pull request.

## Setup and development

- A stable Rust toolchain with Cargo.
- The `rustfmt` and `clippy` components (`rustup component add rustfmt clippy` when using rustup).

```sh
cargo build                                # build the library
cargo test                                 # run the tests
cargo fmt --all                            # format the Rust code
cargo clippy --all-targets -- -D warnings  # lint and treat warnings as errors
```

## Required validation

Before opening a pull request, run the full checks from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):
`<type>[(scope)]: <imperative summary>`. Keep the lowercase title at most 50
characters with no period. Every commit must include a body that briefly
explains why the change was made. The title and body must not mention a phase
or milestone.

Keep each commit focused. Example:

    feat(parser): add support for nested lists

    Nested list items were flattened into a single level. Keep the nesting
    so the parsed document matches the source.

## Pull requests

TBD
