# P1-M15 — Security hardening

Status: Done

Harden CLI profile validation after a security review of the package, and release the fixes as `1.2.1`. The changes affect only profile resolution, so connector protocols and their live qualification are unchanged. [Architecture plan](milestone-15-security-hardening-architecture.md)

## Owner decisions

Recorded 2026-12-04 in the [Phase 1 changelog](changelog.md).

- Reject `NODE_TLS_REJECT_UNAUTHORIZED` in Claude Code, Qwen Code, and Codex profile environments. Keep proxy, CA bundle, and base-URL variables allowed, and warn about them in the [user guide](../user-guide.md#security-warnings).
- Reject CLI executables that group or other users can write.
- Review the connector and runtime code not covered by the first pass, and check `Cargo.lock` against the RustSec advisory database with `cargo audit`.
- Ship the fixes as `1.2.1` with release notes. Tagging, pushing, and publishing a GitHub release are outside this milestone.

## Scope

**In scope:** environment name and TLS override checks, the executable write check, the remaining code review, the advisory check, the user guide, troubleshooting guide, and rustdoc, and the `1.2.1` archive and release notes.

**Out of scope:** dependency version changes, which need owner approval; blocking proxy, CA bundle, or base-URL variables; ownership and directory permission checks; live suites, for which no budget was approved.

## Review findings

| Finding | Severity | Disposition |
|---|---|---|
| An environment name containing `=` reaches the child as a different variable, such as `NODE_OPTIONS=--require=/x` becoming `NODE_OPTIONS`. It gets past every exact-name and suffix check, and a `CODEX_HOME=…` name can replace an unset Codex `home`. Exploiting it requires control of the profile. | Medium | Fixed |
| `NODE_TLS_REJECT_UNAUTHORIZED` can turn off TLS verification in Node-based CLIs. | Low | Fixed |
| An executable that group or other users can write can be replaced to run code with the application's account and the CLI's login. | Low | Fixed |
| Proxy, CA bundle, and base-URL variables can route CLI traffic, including login credentials, through another server. They have legitimate uses. | Informational | Documented |
| alt-ai doesn't check who owns an executable or who can write to its directories, `search_path`, or the Codex filesystem server's directory. | Informational | Documented |
| `scripts/build-qwen-literal.py` verifies only the release manifest and the two files it patches. | Informational | Documented |
| Codex reports unknown thread item types as progress. Tool control relies on the launch flags, model catalog, configuration, and MCP checks made before dispatch. Treating new item types as violations would fail turns after benign Codex updates. | Informational | Accepted |
| `cargo audit` found no advisories in 144 crates, but `pin-project-lite` 0.2.18 was yanked. The owner approved the lockfile-only update to 0.2.19 (`Apache-2.0 OR MIT`), and the rerun reported nothing. | Low | Fixed |

## Completion checklist

- [x] Reject environment names that are empty or contain `=` or NUL for every CLI connector. The new case in `rejects_cli_secrets_and_reserved_environment` failed before the fix, with Claude accepting `NODE_OPTIONS=--require=/x`. It passed afterward with the standard Cargo gate (205 offline tests passed, 15 ignored).
- [x] Reject `NODE_TLS_REJECT_UNAUTHORIZED` for Claude Code, Qwen Code, and Codex profiles. The extended `rejects_cli_secrets_and_reserved_environment` failed before the change and passed after it.
- [x] Reject executables, including symlink targets and the Codex filesystem server, that group or other users can write. Resolve a bare executable name to the first executable match in `search_path`. `rejects_executables_others_can_write` failed on mode `775` before the change and passed after it.
- [x] Review the Codex turn, pool, and readiness code, sessions, admission, and Claude stream decoding. The only new item is the informational Codex row above.
- [x] Check `Cargo.lock` with `cargo audit` 0.23.0 against 1,597 RustSec advisories. See the `pin-project-lite` row above.
- [x] Update the user guide, troubleshooting guide, and rustdoc for each rejected configuration.
- [x] Pass the [standard Cargo gate](../contribution-guide.md#required-validation) and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps`. 206 offline tests passed with 15 ignored.
- [x] Set the version to `1.2.1`. Build the archive with `cargo package --locked`, pass the offline suite from the extracted archive, and record the SHA-256 and release notes. See the [1.2.1 release record](#121-release-record).
- [x] Update the phase plan, roadmap, product scope, and documentation index.

## 1.2.1 release record

| Item | Identifier |
|---|---|
| Clean source revision | `62b9a4863ae9ac9dde0750f8df22a07a45e66b21` |
| Archive | [alt-ai-1.2.1.crate](../../target/release-qualification/62b9a4863ae9ac9dde0750f8df22a07a45e66b21/alt-ai-1.2.1.crate) |
| SHA-256 | `85916ad2b36f7ff87c008dba96f68fd2b09504ea7d65c3cdb6c11a7cf679c3a6` |
| Source snapshot | [Git bundle](../../target/release-qualification/62b9a4863ae9ac9dde0750f8df22a07a45e66b21/source.bundle) |
| Release notes | [v1.2.1](../releases/v1.2.1.md) |

At the release revision, the source passed formatting, Clippy, 206 offline tests with 15 ignored, and rustdoc with warnings denied. Cargo verified the 131-file archive. The extracted archive passed the same offline suite, and its VCS record matches the revision without a dirty marker. No public type changed, so the independent consumer check wasn't repeated.

Live qualification carries forward from 1.2.0 because the connectors' launch, protocol, and terminal handling are unchanged. The executables of the reference installations and the pinned GU builds are mode `755`. GU's profile `environment` entries and any Codex filesystem server it configures weren't checked, so GU should check them against the new rejections before upgrading. BU uses only Ollama profiles and isn't affected.
