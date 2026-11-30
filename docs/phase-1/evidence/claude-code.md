# Claude Code verification

Status: Active

Live probe record for Claude Code. The installed executable initialized correctly but had no active login for the non-interactive request.

- Version: `2.1.332`
- Transport: print-mode stream JSON with verbose lifecycle records
- Command shape: `claude --bare --print --verbose --output-format stream-json --dangerously-skip-permissions <synthetic-marker>`
- Workspace: repository workspace, no files requested or modified by the probe
- Expected invariant: init record, provisional stream records, and a terminal result
- Observed: init succeeded; terminal result reported `authentication_failed`, `Not logged in`; exit code `1`
- Capability status: text, streaming, cancellation, structured output, image input, native resume, and compaction are `unknown`
- Follow-up: authenticate the installed CLI, then repeat one-shot, streaming, cancellation, and capability probes
