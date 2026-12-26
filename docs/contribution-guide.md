# Contribution guide

Status: Active

How to set up `alt-ai`, validate a change, choose live-test models, and write commit messages.

## Setup and development

- A stable Rust toolchain with Cargo.
- The `rustfmt` and `clippy` components (`rustup component add rustfmt clippy` when using rustup).
- Permission to bind loopback TCP sockets for the local HTTP fixtures.

```sh
cargo build                                # build the library
cargo test                                 # run the tests
cargo fmt --all                            # format the Rust code
cargo clippy --all-targets -- -D warnings  # lint and treat warnings as errors
make clean                                 # remove build output and .DS_Store files
```

## Required validation

Before opening a pull request, run the full checks from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The Qwen literal build script has a separate offline check. Run `python3 -B scripts/test-build-qwen-literal.py` after changing the script. It uses a temporary synthetic distribution.

## Live tests

The default suite uses offline fixtures, including loopback HTTP servers. Live tests are ignored by default. See the [connector evidence](phase-1/evidence/README.md) for opt-in commands and required profiles.

Where possible, run live tests with GPT-5.6-Luna or Sonnet 4.6. Use the one the connector can serve, such as GPT-5.6-Luna for Codex and Sonnet 4.6 for Claude Code. If a connector can serve neither, record the model you used in the test's evidence.

### oMLX key

On the reference system, the oMLX inference key is in `config/global_config.yaml` under `config.ai_backend.omlx.api_key`. Git ignores `config/`. The project owner approved using this key, including by coding agents, when a test needs a direct oMLX connection.

Load it only for the command that needs it:

```sh
OMLX_API_KEY="$(sed -nE 's/^ *api_key: *"?([^" ]+)"? *$/\1/p' config/global_config.yaml)" \
  ALT_AI_OMLX_MODEL=Qwen4-35B-A3B-oQ6e-mtp \
  cargo test --test omlx_live -- --ignored --skip reference_omlx_long_live_transcription
```

Run the skipped 31-minute test [by itself](phase-1/evidence/README.md#omlx-live-transcription).

The command expects exactly one `api_key` in the file. Adjust it if you add another.

Never print the key, commit it, put it in a command argument, or copy it into docs, fixtures, or logs. Send it only to the loopback oMLX server. Don't read keys from oMLX's own settings files.

## Adding a connector

The built-in registry supplies the connectors used by `Client::new()` and `Client::with_credentials()`. The [test-only Echo connector](../src/connector/echo/mod.rs) exercises that path with one-shot and streaming requests.

1. Add a module under [`src/connector/`](../src/connector) and implement the private `Connector` and `Exchange` contracts. Own the connector’s profile, request, launch, and protocol rules there. Reuse the runtime for admission, cancellation, and final outcome publication. Use the shared transport for bounded I/O and cleanup.
2. Add a `ConnectorId` in [`src/api/request.rs`](../src/api/request.rs), then add the configuration variant and its provider and connector identity projections in [`src/api/profile.rs`](../src/api/profile.rs). Add a `Provider` variant for a new provider. Extend `ProviderOptions` only when the provider needs typed generation settings. Model selection uses `Request::model`.
3. Register the built-in in [`src/connector.rs`](../src/connector.rs) and handle its configuration in each exhaustive dispatch match. Select the connector’s profile resolution, message and request checks, scope and tool-policy projections, and terminal reconciliation rule through those matches. Protocol specifics belong in the connector module.
4. Add scripted peers or sanitized wire fixtures that exercise readiness and the public `Client` lifecycle. Cover one-shot text, streaming and final reconciliation, limits, failure mapping, cancellation, and cleanup. Update the [offline fixture inventory](phase-1/evidence/offline-fixtures.md).
5. Record the installed version, model, and profile scope in the [support matrix](phase-1/evidence/README.md). Advertise optional capabilities when the applicable live evidence qualifies them. Document setup and provider-specific behavior in the [user guide](user-guide.md).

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

## Release versioning

Use the `v` prefix for the Git tag and the GitHub release title, such as
`v1.0.0`. Use the bare version in `Cargo.toml`, such as `version = "1.0.0"`.
