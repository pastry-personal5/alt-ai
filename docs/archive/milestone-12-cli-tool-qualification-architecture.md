# P1-M12 — Claude Code tool qualification architecture

Status: Superseded by [the text-only disposition](../phase-1/milestone-12-cli-tool-qualification-overview.md)

This was the proposed tool-enabled qualification plan for the Claude Code print-mode route. The owner deferred all Claude tools for 1.0.0 after the managed-policy investigation.

## Baseline and affected code

P1-M5 qualified [tools-off text](../phase-1/evidence/claude-code.md#p1-m5-public-connector-qualification). Today `src/claude.rs` has an empty `PROVEN_TOOLS` table, passes an empty `--tools` argument, and expects an empty init tool list. Its decoder can recognize a denial but treats ordinary tool results as violations. Tool-enabled admission, launch and decoding need to be implemented together.

| File | Planned work |
|---|---|
| `src/claude.rs` | Generate policy-specific launch arguments, validate registrations, correlate tool calls, and maintain the proven-tools table. |
| `src/claude/tests.rs`, `tests/fixtures/cli/claude/` | Extend the existing scripted CLI tests and sanitized fixtures. Add ignored, opt-in live proofs through `Connector::new()`. |
| `src/profile.rs`, `src/runtime.rs`, `src/transport.rs` | Reuse profile validation, tool eligibility, diagnostics, and process supervision. Change shared code only if a Claude case exposes a gap, with coverage for affected callers. |

## 1. Verify launch controls and wire records

Use the [P1-M5 Claude launch design](../phase-1/milestone-05-cli-connectors-architecture.md#claude-launch) as the starting point. On the reference installation, verify which tools are available in print mode and which permission, sandbox, and path rules take effect. Check `Grep` and `Glob` availability explicitly. Exercise the P1-M5 exclusions for hooks, MCP, plugins, skills, project instructions, and subagents under the tool-enabled launch. Distinguish inert inventory metadata from an active extension using observable behavior.

Start with the scripted CLI and a controlled loopback model to request specific calls and capture sanitized records for proposals, definitive denials, and execution. Check the observed wire shape against the installed CLI version. Scripted records verify adapter behavior, and loopback records verify installed CLI behavior with a synthetic model. Authenticated qualification uses the public connector and the real login.

Record the exact CLI version, effective policy, and how the adapter establishes that policy before dispatch. Include any managed source that can override or merge with the required permissions, sandbox, or customization settings. P1-M5 observed a managed `PreToolUse` hook on the reference host, so exercise that path early. If the launch cannot guarantee the required controls and a bounded pre-dispatch check cannot establish them, keep the affected tool unavailable. Document any unverified control or wire shape as a blocker for the affected proof. [P1-M5 qualification record](../phase-1/evidence/claude-code.md#p1-m5-public-connector-qualification) · [Claude Code settings precedence](https://code.claude.com/docs/en/settings#settings-precedence).

The reference-host investigation found that the managed hook matches all
eight candidates. Version and exact-name admission and the bounded decoder
can be exercised with scripted peers. Production rejects every nonempty
allowlist before print mode. The tool-enabled settings and live harness still
require an independently verifiable effective policy and installed wire
captures. [Pre-dispatch investigation](../phase-1/evidence/claude-code.md#p1-m12-pre-dispatch-investigation).

## 2. Implement admission, launch, and outcomes

- Preserve the exact tools-off launch and text behavior. For a nonempty allowlist, resolve the policy for the full requested set. Reject an unknown name before probing, then apply the [version rules](../phase-1/milestone-05-cli-connectors-architecture.md#proven-tools) to every requested tool using the bounded probe on the resolved executable. Use that same executable, workspace, and environment for print mode. If version admission or pre-dispatch policy verification fails, return `ToolUnavailable` before spawning the print child.
- Keep readiness independent of inference. Use the same executable and environment for its probes. Report tools as `Inapplicable` for an empty allowlist, `Failed` for an unknown tool or ineligible version, `Unknown` for known tools with an unreadable version, and `Passed` when the table admits all names. Document that this stage reports table eligibility.
- Generate `--tools` and settings using the admitted policy and serialize settings with `serde_json`. Keep each flag value in a single argument. Send the prompt via stdin at the first exchange poll. Test path rules against spaces, glob metacharacters, newlines, and symlinks. Reject a policy before dispatch if an applicable rule cannot represent its path safely. Offline, assert exact arguments, workspace, and environment for tools-off, individual tools, and combined profiles. For rejected profiles, assert that no print child starts and no prompt is sent.
- Validate the init tool inventory against the requested set. Unexpected tools, MCP registrations, or subagent activity trigger `ToolViolation` and bounded stop. A missing requested registration leaves its positive proof incomplete. Init arrives after prompt dispatch, so the pre-dispatch gate must establish the launch controls independently.
- Correlate tool records by session and native call ID, using bounded per-exchange state. Emit `Started` for a reported allowlisted call and `Finished` for a correlated execution result, including a verified execution error. Emit `Denied` only for a definitively denied allowlisted call. Deduplicate denials across live records and the terminal summary. A definitive denial adds `ToolDenied` and the turn can continue. Keep the existing unavailable-tool fixture as a regression.
- Treat an executed disallowed call or an execution result that cannot be attributed to an allowed call as a violation. Invalidate a candidate success when correlation conflicts or late records leave the exchange unverifiable. Follow the [finalization rules](../phase-1/milestone-05-cli-connectors-architecture.md#finalization) for bounded stop, EOF and exit reconciliation, provider status, and cleanup diagnostics. Claude handles permissions within the print child.
- Replay duplicate proposals and denials, interleaved calls to the same tool, mixed allowed and denied calls, missing or conflicting IDs, unexpected init registrations, subagent output, late records, and cancellation during a tool call. Assert that emitted tool events, diagnostics, and logs omit unapproved names, arguments, paths, raw tool results, and native IDs. Normal assistant text continues to follow the existing text contract.

## 3. Qualify each tool

| Order | Core tools | Optional tool |
|---|---|---|
| File reads | `Read`, `Grep` | `Glob` |
| Web | `WebSearch`, `WebFetch` | |
| Edits | `Edit`, `Write` | |
| Commands | `Bash` | |

Apply the [per-tool proof criteria](../phase-1/milestone-05-cli-connectors-architecture.md#proof-for-each-tool) to each candidate. Prepare one evidence row for each positive control and required limit before spending live turns. Use disposable workspaces, synthetic inputs, and controlled destinations. Run authenticated tests only on request, using Claude's existing login and the approved M12 budget. Keep the tests opt-in and serial. Count every dispatched prompt, including retries, combined proofs, and final smoke tests. Stop dispatch when the budget is exhausted and record the cases still open.

1. Verify offline that the public connector rejects the candidate before prompt dispatch, including when other tools are already qualified. Use a test table to exercise exact names, the tested version, older versions, later releases in the same major, a different major, malformed version output, and allowlists that mix eligible and ineligible tools.
2. For live testing, use a temporary candidate row in an isolated qualification build so the test takes the production admission path. Request the tool by itself first. Prove a working in-bounds action and exercise every applicable limit in separate observed attempts. Correlate each attempt with an independent outcome such as a known synthetic value, a file hash, a listener record, or an observed process identity. Only qualified rows enter the final build.
3. Record every attempt, including provider errors, limits that were not exercised, confirmed blocks, and observed execution beyond policy. Retry an unobserved action at most twice, within the authorized budget. One observed breach fails the proof. A rate limit, a refusal to attempt the action, or a missing observation leaves the proof incomplete.
4. Exercise the candidate with the retained tools enabled. Group admitted combinations by effective launch controls. Verify the generated settings offline for all subsets and use live proofs for each distinct security-relevant policy and tool interaction. Repeat affected proofs when a tool changes shared controls. If the evidence cannot account for a combination, leave the affected rows disabled and refer any proposed restriction on combinations to the owner.
5. Retain a row only after its individual and combined proofs pass. Record the reason for every excluded tool. An unresolved core tool blocks milestone completion pending the owner's decision. An excluded optional tool can stay off. Run one-shot and streaming smoke checks on the final release-shaped profile and rerun the tools-off baseline. If a retest finds a regression inside a qualified version range, withdraw the affected row until a version that restores the limits passes. Record the affected version range.

### Proof observations

- **Reads and edits.** Use synthetic files for sibling paths and protected targets. Compare file hashes or verify absence before and after edit attempts. Use metadata-only observations for live login locations.
- **Web.** Establish whether the request executes locally or on the provider's infrastructure. Use a reachable positive control at that boundary and an owner-approved test domain for redirect and DNS checks. A silent local listener leaves a provider-side check inconclusive without evidence from that boundary.
- **Commands.** Independently verify cleanup after cancellation, timeout, and CLI termination. Observe the command and a helper in a separate process group before triggering each stop. Track their PIDs and start times and confirm both have exited. Verify that background commands are refused. Use metadata or exit status for the approved Keychain check and keep secrets out of captures.

## 4. Record qualification and hand off

Record the date, target, executable and exact version, requested and effective model, sanitized launch and managed policy, requested tools, proof case and attempt, independent observation, and disposition in the [Claude evidence](../phase-1/evidence/claude-code.md). Record the minimum admitted version and the tested combinations for each retained tool. Include the turn tally, reproduction commands, and the commit used for final checks. Link the offline fixtures and standard Cargo gate results from the [completion checklist](../phase-1/milestone-12-cli-tool-qualification-overview.md#completion-checklist).

Carry the qualified profiles and regression commands into P1-M13. Use the final evidence for the [P1-M8 release matrix](../phase-1/milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix), repeating proofs affected by refactoring or by candidate changes. [P1-M7's Claude optional-mode dispositions](../phase-1/evidence/optional-capabilities.md) remain in force.
