# P5-M6 — v5.1.1 release

Status: Active

Publish the dependency update as `v5.1.1`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.1.1`. The only change since `v5.1.0` is the dependency update, including `jsonschema` 0.46 to 0.66. No public API changed, so this is a patch release with no migration steps.
- Reuse the live evidence from [P5-M4](milestone-04-omlx-image-input-overview.md). This milestone runs no new live probes.
- Out of scope: new features, further dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.1.1` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../releases/v5.1.1.md) and the [migration note](../user-guide.md#to-511), and update the README install section, the [roadmap](../roadmap.md), [product scope](../product-scope.md), and the [docs index](../README.md).
- [ ] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [ ] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check from the extracted archive.
- [ ] Publish the GitHub release `v5.1.1` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

Pending.
