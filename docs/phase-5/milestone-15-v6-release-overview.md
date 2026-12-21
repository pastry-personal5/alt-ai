# P5-M15 v6.0.0 release

Status: Done

Publish opt-in oMLX thinking as `v6.0.0`, a GitHub release with a verified Cargo archive. The major version reflects the behavior change for requests that used to inherit the server's thinking setting.

## Scope

Follow the [release sequence](milestone-03-v5-release-architecture.md#sequence) with the new version and a downstream opt-in request check. Reuse the [P5-M14 live evidence](milestone-14-omlx-thinking-overview.md#verification-record).

## Completion checklist

- [x] Set the crate version in the manifest and lockfile. Add release notes, migration guidance, and project documentation links.
- [x] Pass formatting, Clippy, tests, and rustdoc with warnings denied on the clean candidate.
- [x] Verify the Cargo archive's contents and candidate commit, record its SHA-256, run offline tests from the extracted crate, and compile a downstream oMLX opt-in request.
- [x] Publish the GitHub release as latest stable and verify its tag and downloaded archive.

## Verification record

- Candidate commit `55430a79fd4d6bae2fb10a86ecc46591f486dade`.
- Formatting, locked Clippy with warnings denied, and locked rustdoc with warnings denied passed. `cargo test --locked` passed 260 unit and 3 integration tests, with 32 unit and 4 live tests ignored.
- `cargo package --locked` packaged 207 files and passed verification. Cargo warned that the manifest lacks documentation, homepage, and repository metadata. The archive's `.cargo_vcs_info.json` identifies the candidate commit. Archive SHA-256 `77a1b937936982caf74a12d7dbb56279a600dbf15fc056d0aa09801ff9b1c869`.
- The extracted archive passed `cargo test --locked --offline`. A separate consumer with a fresh lockfile compiled and ran against the extracted crate using the public oMLX profile and thinking opt-in.
- GitHub published `v6.0.0` as latest stable. The remote tag resolves to the candidate commit, and the downloaded `alt-ai-6.0.0.crate` matched the qualified archive byte for byte and matched GitHub's SHA-256. [GitHub release](https://github.com/pastry-personal5/alt-ai/releases/tag/v6.0.0)
