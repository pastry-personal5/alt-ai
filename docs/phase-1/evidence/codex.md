# Codex verification

Status: Active

Live probe record for Codex CLI using the installed authenticated configuration.

- Version: `0.172.0`
- Transport: `codex exec --json`
- Workspace: repository workspace; `--skip-git-repo-check`; no files requested or modified
- Expected invariant: thread start, turn start, assistant output, and terminal turn event
- One-shot observed: exit `0`; `thread.started`, `turn.started`, assistant item containing the synthetic success marker, and `turn.completed`
- Cancellation observed: an app-server probe using `CODEX_HOME=/Users/user1/.codex-pp8` initialized successfully, created an ephemeral read-only thread, started a turn, and received an acknowledgement for correlated `turn/interrupt`; the bounded follow-up did not produce a correlated `turn/completed` terminal event before the local wait ended
- Capability status: one-shot text verified; app-server interrupt acknowledgement verified; interrupted terminal status, streaming granularity, structured output, image input, resume, and compaction remain `unknown`
- Follow-up: classify cancellation terminal behavior as unresolved and repeat with a transport trace that remains attached until `turn/completed` or a bounded worker shutdown
