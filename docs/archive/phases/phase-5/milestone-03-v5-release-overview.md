# P5-M3 — v5.0.0 release

Status: Done

Qualify and publish the Phase 4 and Phase 5 work as `v5.0.0`, a GitHub release with a verified Cargo archive. See the [release architecture](milestone-03-v5-release-architecture.md).

## Scope

- Set the crate version. Write release notes covering installed connector qualification, local Ollama PNG and WebP input, HEIF and HEIC findings, and the oMLX connector. Then qualify the packaged archive and publish it to GitHub.
- Reuse the live evidence from [Phase 4](../phase-4/phase-4.md) and from [P5-M1 and P5-M2](phase-5.md#milestones). The release ships the qualified connector code, so this milestone runs no new live probes.
- The project owner chose `5.0.0`. The public API changes since `v2.0.0` are additive: the new `Omlx` variants are in `#[non_exhaustive]` enums. The release notes say so, and no migration guide is needed.
- Out of scope: GU and BU upgrades, new features, registry publication, and closing Phase 5, which needs separate owner approval under the [exit criteria](phase-5.md#exit-criteria).

## Completion checklist

- [x] Set `5.0.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.0.0.md) and the [migration note](../../../user-guide.md#to-500), and update the README install section, the [roadmap](../../../roadmap.md) version target, [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate. Record the results in the verification record.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `OmlxConfig` from the extracted archive. Record the results in the verification record.
- [x] Publish the GitHub release `v5.0.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256. Record the results in the verification record.

## Verification record

- Candidate commit `5e47cba313975b82c1b7dcf80b322aa5773d4de6`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 252 unit and 3 integration tests, with 41 live tests ignored.
- `cargo package --locked` packaged 185 files and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `d801a159774b9dd2c72d49e282a58e70e5149d213b76122a1210a0f5efa27207`. The extracted archive passed `cargo test --locked --offline` with the same counts. A separate consumer with a fresh lockfile compiled against the extracted crate, using `ConnectorConfig::Omlx(OmlxConfig::default())`, `OmlxOptions`, and `Part::webp`.
- Cargo warned that the locked `serde`, `serde_core`, and `serde_derive` `1.0.229` are yanked, as it did for v2.0.0, and that the manifest has no documentation, homepage, or repository. Dependencies were left unchanged.
- `gh release create` published [v5.0.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.0.0) on 2026-12-17 as the latest stable release, neither draft nor prerelease. The remote tag `v5.0.0` resolves to the candidate commit. The downloaded `alt-ai-5.0.0.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
