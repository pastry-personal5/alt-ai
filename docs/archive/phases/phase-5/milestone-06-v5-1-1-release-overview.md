# P5-M6 — v5.1.1 release

Status: Done

Publish the dependency update as `v5.1.1`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.1.1`. The only change since `v5.1.0` is the dependency update, including `jsonschema` 0.46 to 0.66. No public API changed, so this is a patch release with no migration steps.
- Reuse the live evidence from [P5-M4](milestone-04-omlx-image-input-overview.md). This milestone runs no new live probes.
- Out of scope: new features, further dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.1.1` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.1.1.md) and the [migration note](../../../user-guide.md#to-511), and update the README install section, the [roadmap](../../../roadmap.md), [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check from the extracted archive.
- [x] Publish the GitHub release `v5.1.1` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

- Candidate commit `93d2269cee83432a0c1db87140fe88677538d8fe`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 256 unit and 3 integration tests, with 42 live tests ignored.
- `cargo package --locked` packaged 193 files and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `ed6ee4759e8fb89ca7b64a453b4cef07a442331c69aca0b488a5cf94c1941820`. The extracted archive passed `cargo test --locked --offline` with the same counts. A separate consumer with a fresh lockfile compiled against the extracted crate, built `ConnectorConfig::Omlx(OmlxConfig::default())`, and checked that `Part::heif` accepts an AV1 fixture and rejects invalid bytes.
- Cargo warned that the manifest has no documentation, homepage, or repository. The earlier yanked `serde` warning no longer appears.
- `gh release create` published [v5.1.1](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.1.1) on 2026-12-17 as the latest stable release, neither draft nor prerelease. The remote tag `v5.1.1` resolves to the candidate commit. The downloaded `alt-ai-5.1.1.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
