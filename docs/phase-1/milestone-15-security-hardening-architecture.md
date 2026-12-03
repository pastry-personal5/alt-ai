# P1-M15 security hardening architecture plan

Status: Active

Tightens CLI profile resolution so unsafe environment names and writable executables fail with `Error::InvalidProfile` before any process launches. See the [overview](milestone-15-security-hardening-overview.md) for scope and the completion checklist.

## Affected modules

| Module | Change |
|---|---|
| [`src/connector/cli.rs`](../../src/connector/cli.rs) | `resolve_cli` rejects empty environment names and names containing `=` or NUL, checking the raw bytes. `executable` rejects files that group or other users can write. A bare name resolves to the first existing file in `search_path`, so an unsafe first match fails instead of falling through to a later directory. `reserved_variable` adds `NODE_TLS_REJECT_UNAUTHORIZED`. |
| [`src/connector/codex/configuration.rs`](../../src/connector/codex/configuration.rs) | `restrict_codex` adds `NODE_TLS_REJECT_UNAUTHORIZED`. The filesystem server command goes through the same `executable` check. |
| [`src/api/profile.rs`](../../src/api/profile.rs) | Rustdoc for `CliConfig::executable`, `CliConfig::environment`, and `CodexFilesystem::command` states the new rules. |
| [`src/profile.rs`](../../src/profile.rs) | Regression tests for every CLI connector. |

## Approach

`resolve_cli` is the shared entry for Claude Code, Qwen Code ACP, Qwen Code headless, and Codex, so the name check runs once before each connector's own blocklist. The blocklists stay per connector, matching the [CLI credential decision](../product-scope.md#decided--ask-before-changing).

The executable check runs on the canonical path, so a symlink is judged by its target. Ownership and directory permissions stay unchecked and are covered by the [user guide warning](../user-guide.md#security-warnings).

## Sequencing

1. Fix the environment names, the TLS override, and the executable check, each with tests.
2. Review the remaining code and run `cargo audit`. Bring any dependency change or out-of-scope fix to the owner.
3. Update the guides and rustdoc, then pass the standard gate and rustdoc check.
4. Commit the version change, then build and verify the archive from that clean revision as in the [P1-M8 package gate](milestone-08-release-qualification-architecture.md). Record the archive under `target/release-qualification/<revision>/` and write the release notes.
