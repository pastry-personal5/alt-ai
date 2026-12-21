# P5-M5 — v5.1.0 release

Status: Done

Publish the oMLX image input from P5-M4 as `v5.1.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.1.0`. The only public API change since `v5.0.0` is the additive `Part::heif`, so this is a minor release with no migration steps.
- Reuse the live evidence from [P5-M4](milestone-04-omlx-image-input-overview.md). This milestone runs no new live probes.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.1.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.1.0.md) and the [migration note](../../../user-guide.md#to-510), and update the README install section, the [roadmap](../../../roadmap.md), [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `Part::heif` from the extracted archive.
- [x] Publish the GitHub release `v5.1.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

- Candidate commit `251ea0d8551ee7bbe5a25e89e15f28c29e59a454`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 256 unit and 3 integration tests, with 42 live tests ignored.
- `cargo package --locked` packaged 191 files, including the oMLX image fixtures, and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `ab3240059d96e301e02c105958f3bea35756460152bccd27667903aa42a804ff`. The extracted archive passed `cargo test --locked --offline` with the same counts. A separate consumer with a fresh lockfile compiled against the extracted crate, built `ConnectorConfig::Omlx(OmlxConfig::default())`, and checked that `Part::heif` accepts an AV1 fixture and rejects invalid bytes.
- Cargo again warned that the locked `serde`, `serde_core`, and `serde_derive` `1.0.229` are yanked and that the manifest has no documentation, homepage, or repository. Dependencies were left unchanged.
- `gh release create` published [v5.1.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.1.0) on 2026-12-17 as the latest stable release, neither draft nor prerelease. The remote tag `v5.1.0` resolves to the candidate commit. The downloaded `alt-ai-5.1.0.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
