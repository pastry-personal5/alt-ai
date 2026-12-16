# P5-M3 — v5.0.0 release

Status: Planned

Qualify and publish the Phase 4 and Phase 5 work as `v5.0.0`, a GitHub release with a verified Cargo archive. See the [release architecture](milestone-03-v5-release-architecture.md).

## Scope

- Set the crate version. Write release notes covering installed connector qualification, local Ollama PNG and WebP input, HEIF and HEIC findings, and the oMLX connector. Then qualify the packaged archive and publish it to GitHub.
- Reuse the live evidence from [Phase 4](../archive/phases/phase-4/phase-4.md) and from [P5-M1 and P5-M2](phase-5.md#milestones). The release ships the qualified connector code, so this milestone runs no new live probes.
- The project owner chose `5.0.0`. The public API changes since `v2.0.0` are additive: the new `Omlx` variants are in `#[non_exhaustive]` enums. The release notes say so, and no migration guide is needed.
- Out of scope: GU and BU upgrades, new features, registry publication, and closing Phase 5, which needs separate owner approval under the [exit criteria](phase-5.md#exit-criteria).

## Completion checklist

- [ ] Set `5.0.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add `docs/releases/v5.0.0.md`, and update the README install section, the [roadmap](../roadmap.md) version target, [product scope](../product-scope.md), and the [docs index](../README.md).
- [ ] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate. Record the results in the verification record.
- [ ] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `OmlxConfig` from the extracted archive. Record the results in the verification record.
- [ ] Publish the GitHub release `v5.0.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256. Record the results in the verification record.

## Verification record

Pending.
