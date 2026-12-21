# P5-M13 — v5.4.0 release

Status: Done

Publish the P5-M12 oMLX structured output and same-major version rule as `v5.4.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.4.0`. The public API is unchanged since `v5.3.0`. The release admits more requests, so it is a minor release with no migration steps.
- Reuse the live evidence from [P5-M12](milestone-12-structured-output-overview.md). This milestone runs no new live probes.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.4.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.4.0.md) and the [migration note](../../../user-guide.md#to-540), and update the README install section, the [roadmap](../../../roadmap.md), [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that builds an oMLX request with `OutputMode::JsonSchema` from the extracted archive.
- [x] Publish the GitHub release `v5.4.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

- Candidate commit `9c9c14115852b591e95dca3f53d2654811230868`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 260 unit and 3 integration tests, with 32 unit tests ignored.
- `cargo package --locked` packaged 203 files and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `a3d85cc2d1d50e30fdcef70fedb02582313fbaea93e9bbcd2637fcb0d786394e`. The extracted archive passed `cargo test --locked --offline` with 260 unit tests passed and 32 ignored. A separate consumer with a fresh lockfile compiled and ran against the extracted crate, building `ConnectorConfig::Omlx(OmlxConfig::default())` and a request with `OutputMode::JsonSchema`.
- Cargo warned that the manifest has no documentation, homepage, or repository.
- `gh release create` published [v5.4.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.4.0) on 2026-12-18 as the latest stable release, neither draft nor prerelease. The remote tag `v5.4.0` resolves to the candidate commit. The downloaded `alt-ai-5.4.0.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
