# P5-M3 — v5.0.0 release architecture

Status: Archived

Package the completed Phase 4 and Phase 5 code from a clean Git revision and publish the verified Cargo archive with the GitHub CLI. This follows the [v2.0.0 release sequence](../archive/phases/phase-3/milestone-01-v2-release-architecture.md).

## Sequence

1. **Candidate.** Update `Cargo.toml` and the crate's own `Cargo.lock` entry to `5.0.0`. Write `docs/releases/v5.0.0.md` with highlights, tested configurations, installation, limitations, and verification. Link the release notes from the README install section, then update the roadmap, product scope, and docs index. Commit the candidate on `main`.
2. **Source gate.** Run the [standard Cargo gate](../contribution-guide.md#required-validation) and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps` on the clean candidate.
3. **Archive gate.** Run `cargo package --locked` with verification enabled. Confirm that `.cargo_vcs_info.json` names the candidate commit and that the expected files are packaged. Record the SHA-256. From the extracted archive, run offline tests, then compile a separate consumer with a fresh lockfile that builds a `ConnectorConfig::Omlx(OmlxConfig { .. })` profile.
4. **Publish.** Push the candidate. Run `gh release create v5.0.0` with `--target` set to the full candidate SHA, title `v5.0.0`, the prepared notes, `--latest`, and the verified `alt-ai-5.0.0.crate` asset.
5. **Verify.** Check the remote tag commit and the release, download the asset, and compare its digest with the local archive. Record the evidence in the [overview](milestone-03-v5-release-overview.md#verification-record) and the release notes, then commit the record.

## Release notes content

- **Highlights:** connector versions qualified for installed builds (Phase 4), still PNG and WebP input on local-only Ollama, and HEIF and HEIC disposition by backend with links to the [findings](milestone-01-heif-image-input-findings.md). Also the local oMLX connector: authenticated discovery, text, streaming, and the per-request thinking override.
- **Compatibility:** no source-breaking API changes since `v2.0.0`. New variants are in `#[non_exhaustive]` enums.
- **Limitations:** oMLX image input is not admitted. HEIF and HEIC are not admitted where the findings say unsupported. Claude session resume remains disabled.
- Link docs at the `v5.0.0` tag, as the v2.0.0 notes do.

## Risks

- **Yanked locked dependencies.** The v2.0.0 packaging warned about yanked `serde` versions. Record any such warning. Change dependencies only with owner approval, as required by [AGENTS.md](../../AGENTS.md#agent-workflow).
- **Publishing cannot be fully undone.** Once the tag and release are pushed, they are public. Steps 4 and 5 run only after steps 2 and 3 pass and the owner confirms publication.
