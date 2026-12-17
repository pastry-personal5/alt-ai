# P5-M8 — v5.2.0 release

Status: Active

Publish the P5-M7 connector requalification and the P5-M9 Ollama PNG qualification as `v5.2.0`, a GitHub release with a verified Cargo archive. Follow the [v5.0.0 release sequence](milestone-03-v5-release-architecture.md#sequence).

## Scope

- The project owner requested `v5.2.0`. The only public API change since `v5.1.1` is the additive `SubmissionCondition::MentionNeedsVersionFrom`, so this is a minor release with no migration steps.
- Reuse the live evidence from [P5-M7](milestone-07-connector-requalification-overview.md) and [P5-M9](milestone-09-ollama-png-digest-overview.md). This milestone runs no new live probes.
- The first candidate, `3a4f73e`, passed its gates but predated P5-M9. The owner then asked to release with the P5-M9 fix, so the candidate was rebuilt.
- Out of scope: new features, dependency changes, registry publication, and closing Phase 5.

## Completion checklist

- [x] Set `5.2.0` in `Cargo.toml` and the crate's own `Cargo.lock` entry. Add the [release notes](../releases/v5.2.0.md) and the [migration note](../user-guide.md#to-520), and update the README install section, the [roadmap](../roadmap.md), [product scope](../product-scope.md), and the [docs index](../README.md).
- [ ] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied on the clean release candidate.
- [ ] Verify the packaged contents and VCS identity, and record the SHA-256. Pass offline tests and a downstream compile check that uses `SubmissionCondition::MentionNeedsVersionFrom` from the extracted archive.
- [ ] Publish the GitHub release `v5.2.0` as the latest stable release. Verify the remote tag, the published asset, and the downloaded SHA-256.

## Verification record

Pending.
