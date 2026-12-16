# P4-M1 — App connector qualification

Status: Done

Verify the installed Codex and Claude Code versions and the installed local Qwen model for app workloads. Preserve qualification boundaries for each connector.

## Owner decision

- 2026-12-16 — Qualify the installed `ea74e05c…` Qwen model digest for local JPEG input.

## Completion checklist

- [x] Codex 0.178.0 lists models through the public API.
- [x] Codex 0.178.0 completes schema-only, PNG-only, and combined PNG and schema turns with `gpt-5.6-luna` and the restricted tools-off profile.
- [x] Claude Code 2.1.348 completes a tools-off Sonnet 4.6 schema turn.
- [x] Claude Code 2.1.348 preserves literal synthetic references without attaching file contents.
- [x] Local Ollama verifies the entire installed digest and recognizes a synthetic JPEG through the non-streaming text route.
- [x] Document the verified scopes and run the standard Cargo gate.

## Live evidence

- **Codex App Server 0.178.0.** The public model-list and selection test passed, including a turn using the listed `gpt-5.6-luna` and explicit low effort. Two schema-only, two PNG-only, and four combined PNG and schema turns passed. The combined check verified color, shape and count on two synthetic PNGs with streamed and final-only consumption. One-shot qualification uses the restricted catalog with tools and filesystem MCP off. Retention and compaction keep their 0.172.0 qualification.
- **Claude Code 2.1.348.** A tools-off `claude-sonnet-4-6` turn with explicit low effort returned the locally validated `{"answer":"orchid"}` object. The provider reported the selected model and a completed terminal. The schema and literal-mention live tests verified process-group cleanup. A loopback request capture compared the same CLI launch with and without `CLAUDE_CODE_DISABLE_FILE_MENTIONS=1`. With the flag set, both file-reference forms and the email address reached the API as literal text, with the synthetic file contents absent. The control attached those contents. The public literal-mention live check then returned the expected `@fixture.txt`.
- **Ollama 0.40.3.** A temporary loopback server with cloud features disabled reported exactly one `qwen3.6:35b-a3b` entry with digest `ea74e05c0c271485864cebc537b70e9af425b60ad29603063c46f81fec29a318`. The public client verified image support, submitted the fixture JPEG, and returned the expected answer `red circle` with a completed terminal and the selected model. The local profile uses text output for this route. The earlier `0ce5ff81…` manifest remains qualified.

## Reproduce the live checks

- Set `ALT_AI_CODEX_BIN` and `ALT_AI_CODEX_HOME` to the installed Codex binary and its signed-in profile home. Run the ignored library selectors `codex_model_list_and_selection_live`, `codex_schema_live`, `codex_images_live`, and `codex_image_schema_live` against that profile.
- Set `ALT_AI_LIVE_CLAUDE` to the installed Claude binary and `ALT_AI_LIVE_CLAUDE_MODEL=claude-sonnet-4-6`. From the signed-in macOS account, run the ignored selectors `claude_schema_live` and `claude_literal_mentions_live`.
- Set `ALT_AI_LOCAL_OLLAMA_ENDPOINT` to the cloud-disabled loopback server. Verify the digest via `/api/tags` and run `cargo test --locked --lib ollama_local_jpeg_live -- --ignored`. [Ollama local-only server settings](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features)

## Offline verification

`cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked --quiet` passed. Across the suites, 242 tests passed and 37 opt-in tests were skipped. The HTTP fixtures ran with loopback sockets available.
