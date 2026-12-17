# P5-M13 — v5.4.0 release

Status: Active

Publish the P5-M12 oMLX structured output and same-major version rule as `v5.4.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.4.0`. The public API is unchanged since `v5.3.0`. The release admits more requests, so it is a minor release with no migration steps.
- Reuse the live evidence from [P5-M12](milestone-12-structured-output-overview.md). This milestone runs no new live probes.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.4.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../releases/v5.4.0.md) and the [migration note](../user-guide.md#to-540), and update the README install section, the [roadmap](../roadmap.md), [product scope](../product-scope.md), and the [docs index](../README.md).
- [ ] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [ ] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that builds an oMLX request with `OutputMode::JsonSchema` from the extracted archive.
- [ ] Publish the GitHub release `v5.4.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

Pending.
