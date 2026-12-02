# P1-M14 — Opt-in Claude Code tools and hooks architecture

Status: Planned

Add a Claude-specific profile setting that delegates tool and hook policy to the installed CLI. Reuse the existing print-mode text transport, credentials, limits, and operation lifecycle.

## Profile and policy

- Use the [Claude connector](../../src/connector/claude/mod.rs) for profile validation and launch policy. The current `ConnectorConfig::Claude` variant shares `CliConfig` with Qwen. Keep the opt-in selection Claude-specific and pass resolved launch inputs through the shared [transport](../../src/transport).
- Require explicit opt-in through the Claude profile. Existing profiles select tools-off mode by default. Keep the exact P1-M12 tools-off launch and its pre-dispatch rejection of nonempty alt-ai `allowed_tools`.
- The opt-in profile also requires an empty alt-ai `allowed_tools` set. Reject conflicting settings before launching Claude. In opt-in mode the installed CLI and its administrator choose available tools, permissions, and hooks. Document the effective behavior of user and project configuration sources and any other loaded extensions.
- Use Claude's installed executable and existing login. Establish the launch flags and permission mode during qualification. Preserve normal administrator controls and verify whether the launch can operate without an interactive permission prompt. Do not grant a broader permission mode to make an automated check pass.
- Keep CLI and administrator policy distinct from the connector's request limits, framing, cancellation, and outcome checks. A tool enabled by Claude's own policy does not produce an alt-ai tool-policy violation solely because alt-ai’s `allowed_tools` is empty. Only expose tool observations supported by the wire records and preserve diagnostic and log redaction.
- Treat opt-in as permission for policy-controlled side effects. The user guide must explain that the installation can allow file access or edits, network access, and command or hook execution. Report the tested scope and observed cleanup behavior.

## Verification

1. Use scripted peers to verify profile selection, conflict rejection, launch arguments, readiness, and first-poll prompt dispatch for both modes. Exercise tool and hook records, denials, cancellation, and terminal reconciliation.
2. Confirm the effective launch on the reference installation. Record the tool inventory, permission behavior, active configuration sources, and observable hook activity using benign controls in a disposable workspace. Record blocked checks and their reasons.
3. Run approved live one-shot, streaming, and cancellation checks through `Client::check` and `Client::run` with the installed CLI and existing login. Confirm the positive tool and hook observations independently and record observed process cleanup. Rerun the tools-off baseline.
4. Qualify only the observed profile and policy scope. Record the executable version, effective model, reproduction commands, and unresolved limitations for the release matrix.
