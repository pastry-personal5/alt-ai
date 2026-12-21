# P5-M7 — Connector requalification

Status: Done

Requalify the installed Claude Code, Qwen Code, and Codex builds, and accept later builds within the qualified major version. Version-gated capabilities then follow minor and patch updates without a code change.

## Owner decisions

- Requalify Claude Code `2.1.351`, stock Qwen Code `0.30.3`, and Codex `0.178.0` sessions.
- A capability qualified on a version also applies to later versions with the same major version. The first qualified version stays the floor, matching the existing tool-proof rule. For `0.x` connectors, any later `0.x` version qualifies.

## Scope

- Claude Code: structured output and literal mentions, from `2.1.334`.
- Codex: one-shot structured output and image input from `0.172.0`. Retention and compaction from `0.172.0`, after a live run on `0.178.0`.
- Qwen Code: stock ACP native resume from `0.29.4`.
- Out of scope: oMLX, Ollama, and the patched Qwen headless build. oMLX tool suppression and the image scope were verified only on `0.8.5`, and the headless build is identified by its exact build string. These pins stay exact.

## Completion checklist

- [x] Record the owner decisions in the [changelog](changelog.md) and [product scope](../../../product-scope.md).
- [x] Replace the exact version lists for Claude Code, Codex, and Qwen Code with a same-major floor check. Add `SubmissionCondition::MentionNeedsVersionFrom` and emit it for Claude mentions. Cover the rule with offline tests.
- [x] Pass the Claude Code `2.1.351` schema and literal-mention live tests with `claude-sonnet-4-6`.
- [x] Pass the Codex `0.178.0` retained live test with `gpt-5.6-luna`.
- [x] Pass the Qwen Code `0.30.3` retained live test on the reference Ollama endpoint.
- [x] Update the [support matrix](../../../phase-1/evidence/README.md), the connector evidence files, and the [user guide](../../../user-guide.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied.

## Verification record

- Offline: `cargo test --locked` passed 257 unit and 3 integration tests, with 42 live tests ignored. The new `qualifies_from_floor_within_major` test covers the floor, later minor and patch versions, a new major version, and invalid input. Inspection tests check that Claude `2.4.0` keeps the schema row and that `2.1.333` and `3.0.0` lose it. Clippy passed with warnings denied.
- Claude Code `2.1.351`, `claude-sonnet-4-6`: `claude_schema_live` and `claude_literal_mentions_live` passed, each with one completed turn and process-group cleanup.
- Codex `0.178.0`, `gpt-5.6-luna`: `codex_retained_live` passed.
- Qwen Code `0.30.3`, `qwen3.6:35b-a3b` on the reference Ollama `0.40.3` endpoint: `qwen_retained_live` passed.
- `SubmissionCondition::MentionNeedsVersionFrom` is a new public variant. The enum is `#[non_exhaustive]`, and the unused `MentionNeedsOneOfVersions` is kept for compatibility.
