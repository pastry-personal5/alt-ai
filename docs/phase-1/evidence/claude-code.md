# Claude Code verification

Status: Active

Live probe record for Claude Code. The installed executable initialized correctly after the official Claude.ai login flow. The earlier `--bare` probe continued to report `authentication_failed`; the authenticated live route is the normal print-mode invocation without `--bare`.

- CLI version: `2.1.332`
- Transport: print-mode stream JSON with verbose lifecycle records
- Command shape: `CLAUDE_CONFIG_DIR=/Users/user1/.claude claude --print --verbose --output-format stream-json --dangerously-skip-permissions <synthetic-marker>`
- Workspace: repository workspace, no files requested or modified by the probe
- Version: `2.1.332`; model: `claude-opus-5-5`; profile: Claude.ai Pro; auth expiry: `2026-12-29T08:48:56Z`
- Expected invariant: init record, streamed assistant content, and a terminal result
- Observed: init succeeded; assistant returned the expected synthetic marker; terminal reason `completed`; exit code `0`; request ID `req_011ChZgyZhYhHeEXceaWffui`
- Capability status: one-shot text, streaming, cancellation, structured output, and native resume are verified; image input and compaction remain `unknown`
- Root cause of prior failure: `--bare` bypassed the authenticated runtime path and produced `authentication_failed` despite `claude auth status` reporting a valid Claude.ai login
- Cancellation: synthetic long-response request interrupted after 5 seconds; stream emitted `[Request interrupted by user]`; terminal reason `aborted_streaming`
- Structured output: `--json-schema` accepted the required object and returned a validated structured result
- Native resume: session `3d7c9c7e-1db0-4d51-96b6-c8fd5d2a4e71` resumed across two CLI invocations and recalled the synthetic marker
- Image input: unverified; installed CLI `--file` accepts remote `file_id:relative_path` downloads and rejected the local fixture because `CLAUDE_CODE_SESSION_ACCESS_TOKEN` was unavailable
- Compaction: unverified; the installed CLI requires a 100k-token autocompact threshold, and forcing that probe would consume substantial remaining account quota
- Follow-up: provide a supported remote file/session token for image input and a controlled compaction fixture before claiming those capabilities
