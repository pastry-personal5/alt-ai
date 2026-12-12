# P3-M1 — v2.0.0 release

Status: Active

Qualify and publish the completed Phase 2 work as `v2.0.0`. The major version covers the source-breaking model selection API. See the [release architecture](milestone-01-v2-release-architecture.md).

## Scope

- Set the crate version, document migration, qualify the packaged archive, and publish it with release notes to GitHub.
- Use the scoped [Phase 2 live evidence](../archive/phases/phase-2/phase-2.md#milestones). The release introduces no connector behavior changes and requires no new live inference campaign.
- GU and BU upgrades, new features, and registry publication are outside this milestone.

## Completion checklist

- [x] Set `2.0.0` in Cargo metadata and document the breaking API, qualified features, and installation. See the [release notes](../releases/v2.0.0.md) and [migration guide](../user-guide.md#api-migration).
- [ ] Pass formatting, Clippy, offline tests, and rustdoc on the clean release candidate.
- [ ] Verify the packaged contents and VCS identity, record SHA-256, and pass offline tests and a downstream API compile check from the extracted archive.
- [ ] Publish the GitHub release and verify the remote tag, published asset, and downloaded SHA-256.
