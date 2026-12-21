# P5-M11 — v5.3.0 release

Status: Done

Publish the P5-M10 WebP input as `v5.3.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.3.0`. The public API is unchanged since `v5.2.0`. The release admits more image input, so it is a minor release with no migration steps.
- Reuse the live evidence from [P5-M10](milestone-10-webp-input-overview.md). This milestone runs no new live probes.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.3.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.3.0.md) and the [migration note](../../../user-guide.md#to-530), and update the README install section, the [roadmap](../../../roadmap.md), [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `Part::webp` from the extracted archive.
- [x] Publish the GitHub release `v5.3.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

- Candidate commit `f4b4b9dc85f68a47efe3d013035c38a422b1b176`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 257 unit and 3 integration tests, with 32 unit tests ignored.
- `cargo package --locked` packaged 200 files and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `5f360760cc2152cc9fc1ddc8dec8f81ad705c3d998cfc573c302d4e9cd860005`. The extracted archive passed `cargo test --locked --offline` with 257 unit tests passed and 32 ignored. A separate consumer with a fresh lockfile compiled against the extracted crate, built `ConnectorConfig::Omlx(OmlxConfig::default())`, and accepted the packaged `red-circle.webp` fixture with `Part::webp`.
- Cargo warned that the manifest has no documentation, homepage, or repository.
- `gh release create` published [v5.3.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.3.0) on 2026-12-17 as the latest stable release, neither draft nor prerelease. The remote tag `v5.3.0` resolves to the candidate commit. The downloaded `alt-ai-5.3.0.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
