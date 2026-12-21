# P5-M8 — v5.2.0 release

Status: Done

Publish the P5-M7 connector requalification and the P5-M9 Ollama PNG qualification as `v5.2.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.2.0`. The only public API change since `v5.1.1` is the additive `SubmissionCondition::MentionNeedsVersionFrom`, so this is a minor release with no migration steps.
- Reuse the live evidence from [P5-M7](milestone-07-connector-requalification-overview.md) and [P5-M9](milestone-09-ollama-png-digest-overview.md). This milestone runs no new live probes.
- The first candidate, `3a4f73e`, passed its gates but predated P5-M9. The owner then asked to release with the P5-M9 fix, so the candidate was rebuilt.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.2.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../../../releases/v5.2.0.md) and the [migration note](../../../user-guide.md#to-520), and update the README install section, the [roadmap](../../../roadmap.md), [product scope](../../../product-scope.md), and the [docs index](../../../README.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [x] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `SubmissionCondition::MentionNeedsVersionFrom` from the extracted archive.
- [x] Publish the GitHub release `v5.2.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

- Candidate commit `dbc192d2cf90ed8e37e787d12bf1ad92fe80306a`.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` passed. `cargo test --locked` passed 257 unit and 3 integration tests, with 43 live tests ignored.
- `cargo package --locked` packaged 197 files and passed verification. `.cargo_vcs_info.json` names the candidate commit. The archive SHA-256 is `8940ab2ba25432bb235e77de75e4efb41716585a86275ce7dbe9f88b38ddb1a9`. The extracted archive passed `cargo test --locked --offline` with the same counts. A separate consumer with a fresh lockfile compiled against the extracted crate, built `ConnectorConfig::Omlx(OmlxConfig::default())`, checked `Part::heif` on an AV1 fixture, and matched `SubmissionCondition::MentionNeedsVersionFrom`.
- Cargo warned that the manifest has no documentation, homepage, or repository.
- `gh release create` published [v5.2.0](https://github.com/pastry-personal5/alt-ai/releases/tag/v5.2.0) on 2026-12-17 as the latest stable release, neither draft nor prerelease. The remote tag `v5.2.0` resolves to the candidate commit. The downloaded `alt-ai-5.2.0.crate` matched the qualified archive byte for byte, and GitHub reports the same SHA-256 for the asset.
