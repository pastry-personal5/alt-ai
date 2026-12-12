# P3-M1 — v2.0.0 release

Status: Done

Qualify and publish the completed Phase 2 work as `v2.0.0`. The major version covers the source-breaking model selection API. See the [release architecture](milestone-01-v2-release-architecture.md).

## Scope

- Set the crate version, document migration, qualify the packaged archive, and publish it with release notes to GitHub.
- Use the scoped [Phase 2 live evidence](../phase-2/phase-2.md#milestones). The release used the qualified connector code.
- GU and BU upgrades, new features, and registry publication are outside this milestone.

## Completion checklist

- [x] Set `2.0.0` in Cargo metadata and document the breaking API, qualified features, and installation. See the [release notes](../../../releases/v2.0.0.md) and [migration guide](../../../user-guide.md#api-migration).
- [x] Pass formatting, Clippy, offline tests, and rustdoc on the clean release candidate. See the [verification record](#verification-record).
- [x] Verify the packaged contents and VCS identity, record SHA-256, and pass offline tests and a downstream API compile check from the extracted archive. See the [verification record](#verification-record).
- [x] Publish the GitHub release and verify the remote tag, published asset, and downloaded SHA-256. See the [verification record](#verification-record).

## Verification record

- Candidate and published tag commit `983f27775ee2acc195302f0c6c224d57afcd2f15`.
- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed.
- `cargo package --locked --offline` verified the archive. Its VCS metadata matched the candidate commit. The source and extracted archive each passed 238 unit and 3 integration tests. The extracted crate also compiled as a dependency in a separate consumer with a fresh lockfile.
- Cargo warned that the existing locked `serde`, `serde_core`, and `serde_derive` versions (`1.0.229`) were yanked. Both packaging and the fresh downstream dependency resolution passed.
- `gh release create` published [v2.0.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v2.0.0) as the latest stable release. The downloaded `alt-ai-2.0.0.crate` matched the qualified archive byte for byte, with SHA-256 `6f363f27d23a699fc92f77fcc74bd70603bf2b5e093f02e5495bec070e1a0de6`.
