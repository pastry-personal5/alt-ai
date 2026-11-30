# Qwen Code verification

Status: Active

Live probe record for Qwen Code. The installed executable was present, but the configured environment could not authorize a non-interactive request.

- Version: `0.26.4`
- Transport: headless stream JSON probe; ACP/session capabilities remain unverified live
- Command shape: `qwen --bare --safe-mode --output-format stream-json --prompt <synthetic-marker>`
- Workspace: repository workspace, no files requested or modified by the probe
- Expected invariant: one terminal result correlated with the request and synthetic text
- Observed: terminal error `No auth type is selected`; exit code `1`; no provider request was accepted
- Capability status: text, streaming, cancellation, structured output, image input, native resume, and compaction are `unknown`
- Follow-up: configure an approved non-interactive auth type, then repeat one-shot, streaming, cancellation, and capability probes
