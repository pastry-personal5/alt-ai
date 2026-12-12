# P3-M1 — v2.0.0 release architecture

Status: Archived

Package the completed Phase 2 code from a clean Git revision and publish its verified Cargo archive with the GitHub CLI.

## Sequence

1. Update `Cargo.toml` and the crate's own `Cargo.lock` entry, then update the README, migration guide, and release notes. Commit the candidate with the completed Phase 2 code.
2. Run the [standard Cargo gate](../../../contribution-guide.md#required-validation) and rustdoc with warnings denied. Run `cargo package --locked` with Cargo verification enabled. Record the candidate commit and archive SHA-256, confirm embedded VCS metadata and expected package contents, then run offline tests and compile a separate consumer of the extracted crate using the v2 API.
3. Push the candidate to GitHub. Use `gh release create` with the full candidate SHA, title `v2.0.0`, prepared notes, and the verified `alt-ai-2.0.0.crate` asset. Publish as the latest stable release.
4. Verify the GitHub tag and release, download the asset, and check its digest against the local archive. Record the evidence and archive the completed phase.
