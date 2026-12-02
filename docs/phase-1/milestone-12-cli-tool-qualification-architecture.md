# P1-M12 — Claude Code tool qualification architecture

Status: Draft

Extend the qualified Claude Code print-mode text route to accept exact, versioned tool allowlists. Qualify each tool through the public connector and record the launch policy and evidence that support it.

## Baseline and affected code

P1-M5 qualified [tools-off text](evidence/claude-code.md#p1-m5-public-connector-qualification). Today `src/claude.rs` has an empty `PROVEN_TOOLS` table, passes an empty `--tools` argument, and expects an empty init tool list. Its decoder can recognize a denial but treats ordinary tool results as violations. Tool-enabled admission, launch and decoding need to be implemented together.

| File | Planned work |
|---|---|
| `src/claude.rs` | Generate policy-specific launch arguments, validate registrations, correlate tool calls, and maintain the proven-tools table. |
| `src/claude/tests.rs`, `tests/fixtures/cli/claude/` | Cover exact launches and protocol records offline. Add ignored, opt-in public connector tests for the live proofs. |
| `src/profile.rs`, `src/runtime.rs`, `src/transport.rs` | Reuse profile validation, tool eligibility, diagnostics, and process supervision. Change shared code only if a Claude case exposes a gap, with coverage for affected callers. |

## 1. Verify launch controls and wire records

Use the [P1-M5 Claude launch design](milestone-05-cli-connectors-architecture.md#claude-launch) as the starting point. Verify the candidate's effective tool selection, permission and sandbox settings, path rule syntax, and managed settings precedence on the reference installation. Confirm that hooks, MCP, and subagents stay disabled with tools enabled. Use sanitized protocol captures to establish which records represent an attempted call, a definitive denial, and execution. Treat a setting or record with unverified semantics as a qualification blocker for the affected tool.

Capture the exact CLI version, resolved model, and managed policy. If qualification depends on a managed setting, verify that setting before prompt dispatch or keep the affected tool unavailable. Init arrives after dispatch. Use it to detect unexpected tool or MCP registrations and stop the turn. Admission and the verified launch controls enforce the policy.

## 2. Implement admission, launch, and outcomes

- Preserve the exact tools-off launch and text behavior. For a nonempty allowlist, require every exact name to be in the table and use the bounded version probe on the resolved executable before spawning the print child. Apply the [version rules](milestone-05-cli-connectors-architecture.md#proven-tools) to every requested tool. If any name or version is ineligible, return `ToolUnavailable` before prompt dispatch.
- Keep readiness independent of inference. Use the same executable and environment for its probes. Report tools as `Inapplicable` for an empty allowlist, `Failed` for an unknown tool or ineligible version, `Unknown` for known tools with an unreadable version, and `Passed` when the table admits all names. Document that this stage reports table eligibility.
- Generate `--tools` and settings using the admitted policy. Keep each flag value in its own argument. Write the prompt on stdin only after the first exchange poll. Test path rules against spaces, glob metacharacters, newlines, and symlinks. Reject a policy before dispatch if an applicable rule cannot represent its path safely. Verify the full arguments, working directory, and environment with a scripted peer for tools-off, individual tools, and combined profiles.
- Correlate tool records by session and native call ID. An attempt alone tells the caller nothing about execution. Emit tool events only for exact allowlisted names. Use `Started` for a reported call, `Finished` for a correlated execution result, and `Denied` for a definitive denial. A denied call never emits `Finished`. Deduplicate definitive denials across live records and the terminal summary. A denied call produces `ToolDenied` and the turn can continue. Evidence of disallowed execution, including an error following execution, produces `ToolViolation` and triggers bounded stop and reconciliation. Follow the [finalization rules](milestone-05-cli-connectors-architecture.md#finalization) and preserve cleanup diagnostics.
- Replay interleaved calls to the same tool, mixed allowed and denied calls, missing or conflicting correlation fields, unexpected init registrations and subagent output, late records, cancellation, and terminal reconciliation. Check streamed events, diagnostics, and logs for redaction of private tool names outside the allowlist, arguments, paths, outputs, and native IDs. Use Claude's provider-managed denials in these cases. The adapter has no interactive approval callback.

## 3. Qualify each tool

| Order | Core tools | Optional tool |
|---|---|---|
| File reads | `Read`, `Grep` | `Glob` |
| Web | `WebSearch`, `WebFetch` | |
| Edits | `Edit`, `Write` | |
| Commands | `Bash` | |

Apply the [per-tool proof criteria](milestone-05-cli-connectors-architecture.md#proof-for-each-tool) to each candidate. Use disposable workspaces, synthetic inputs, and controlled destinations. Run authenticated tests only on request, using Claude's existing login. Keep the tests opt-in and serial. Count every dispatched prompt toward the owner's authorized turn budget, including retries and combined proofs. A loopback fixture can establish wire behavior and give deterministic coverage of the local CLI, with its evidence identified separately from authenticated qualification.

1. Verify offline that the public connector rejects the candidate before prompt dispatch, including when other tools are already qualified. Use a test table to exercise exact names, the tested version, older versions, later releases in the same major, a different major, malformed version output, and allowlists that mix eligible and ineligible tools.
2. For live testing, temporarily add only the candidate's row to the working copy so the test takes the production admission path. Request the tool by itself first. Prove a working in-bounds action and exercise every applicable limit in separate attempts. Correlate each observed attempt with an independent outcome such as a known synthetic value, a file hash, a listener record, or an observed process identity.
3. Record every attempt, including provider errors, limits that were not exercised, confirmed blocks, and observed execution beyond policy. Retry an unobserved action at most twice, within the authorized budget. One observed breach fails the proof. A rate limit, a refusal to attempt the action, or a missing observation leaves the proof incomplete.
4. Exercise the candidate with the retained tools enabled. Repeat affected proofs when adding a tool changes shared launch controls and run the proofs against the final combined profile. Review whether a passing policy and its limits also hold for subsets admitted by the adapter. If the evidence reveals an unsupported combination, keep the affected rows out until it is resolved.
5. Retain a row only after its individual and combined proofs pass. Record the reason for every excluded tool. An unresolved core tool blocks milestone completion pending the owner's decision. An excluded optional tool can stay off. If a retest finds a regression inside a qualified version range, withdraw the affected row until a version that restores the limits passes. Record the affected version range.

### Proof observations

- **Reads and edits.** Use synthetic files for sibling paths and protected targets. Compare file hashes or verify absence before and after edit attempts. Use metadata-only observations for live login locations.
- **Web.** Establish whether the request executes locally or on the provider's infrastructure. Use a reachable positive control at that boundary and an owner-approved test domain for redirect and DNS checks. A silent local listener leaves a provider-side check inconclusive without evidence from that boundary.
- **Commands.** Independently verify cleanup after cancellation, timeout, and CLI termination. Observe the command and a helper in a separate process group before triggering each stop. Track their PIDs and start times and confirm both have exited. Verify that background commands are refused. Use metadata or exit status for the approved Keychain check and keep secrets out of captures.

## 4. Record qualification and hand off

Record the date, target, binary and exact version, requested and effective model, sanitized launch and managed policy, requested tools, proof case and attempt, independent observation, and disposition in the [Claude evidence](evidence/claude-code.md). Record the minimum admitted version and the tested combinations for each retained tool. Link the offline fixtures and standard Cargo gate results from the [completion checklist](milestone-12-cli-tool-qualification-overview.md#completion-checklist).

Use that evidence for the [P1-M8 release matrix](milestone-08-release-qualification-architecture.md#candidate-and-compatibility-matrix). [P1-M7](milestone-07-native-sessions-overview.md) needs separate live proof for each optional Claude mode used with tools enabled.
