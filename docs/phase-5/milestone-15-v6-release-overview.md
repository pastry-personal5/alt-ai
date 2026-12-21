# P5-M15 v6.0.0 release

Status: Active

Publish opt-in oMLX thinking as `v6.0.0`, a GitHub release with a verified Cargo archive. The major version reflects the behavior change for requests that used to inherit the server's thinking setting.

## Scope

Follow the [release sequence](milestone-03-v5-release-architecture.md#sequence) with the new version and a downstream opt-in request check. Reuse the [P5-M14 live evidence](milestone-14-omlx-thinking-overview.md#verification-record).

## Completion checklist

- [ ] Set the crate version in the manifest and lockfile. Add release notes, migration guidance, and project documentation links.
- [ ] Pass formatting, Clippy, tests, and rustdoc with warnings denied on the clean candidate.
- [ ] Verify the Cargo archive's contents and candidate commit, record its SHA-256, run offline tests from the extracted crate, and compile a downstream oMLX opt-in request.
- [ ] Publish the GitHub release as latest stable and verify its tag and downloaded archive.
