# P1-M12 — Claude and Qwen tool qualification architecture

Status: Draft

Qualify each CLI's tool policy after that route passes text-only qualification. Use the [candidate inventory and proof criteria](milestone-05-cli-connectors-architecture.md#candidate-tools) and the [proven-tools version rules](milestone-05-cli-connectors-architecture.md#proven-tools).

The shared code already handles tool events, denials, violations, and process supervision. Validate these behaviors at the adapter boundary before enabling a tool. Test the candidate with the provider's own controls and a disposable workspace. Keep its proven-tools row only after its individual and combined proofs pass.

## Tool qualification stages

Each task uses the same steps for its tools. A proof that fails stays in the evidence, but its tool row isn't kept.

| Task | Core tools | Optional tools | Live test prefix | Suggested commit |
|---|---|---|---|---|
| 8: File reads | Claude `Read`, `Grep`<br>Qwen `read_file`, `grep_search` | Claude `Glob`<br>Qwen `glob`, `list_directory` | `tool_read_` | `feat(cli): enable proven read tools` |
| 9: Web | Claude `WebSearch`, `WebFetch`<br>Qwen `web_fetch` | Qwen `web_search` (unavailable in safe mode on `0.26.4`) | `tool_web_` | `feat(cli): enable proven web tools` |
| 10: Edits | Claude `Edit`, `Write`<br>Qwen `edit`, `write_file` | None | `tool_edit_` | `feat(cli): enable proven edit tools` |
| 11: Commands | Claude `Bash`<br>Qwen `run_shell_command`, with the opt-in | None | `tool_command_` | `feat(cli): enable command tools` |

**Files for each task:**
- Modify: `src/claude.rs`, `src/qwen.rs`, `tests/cli_live.rs`, `docs/phase-1/evidence/{claude-code,qwen-code}.md`, and `docs/phase-1/evidence/offline-fixtures.md`
- Test: `src/claude/tests.rs` and `src/qwen/tests.rs`

**Interfaces:** Uses `PROVEN_TOOLS`, `launch`, `eligible`, and the public API. Produces one `PROVEN_TOOLS` row for each tool that passes, with the exact tested version.

- [ ] **Step 1 (each task):** For each tool, add a live test named with the task's prefix, the provider, and the lowercase tool name with underscores, such as `tool_read_claude_grep`. Cover every "must work" and "must be blocked" item in its [proof](milestone-05-cli-connectors-architecture.md#proof-for-each-tool). Each limit needs its own attempt. Use `Event::Tool`, or a `ToolDenied` diagnostic that can come only from that attempt, as proof that it was made. Also check an independent result. If the event doesn't show which attempt was made, the test fails.
- [ ] **Step 2 (each task):** Add offline admission cases for the candidate tools before adding their rows. Expect `ToolUnavailable` before the prompt even when previously proven tools are enabled. A Qwen command profile without the opt-in returns `InvalidProfile` first.
- [ ] **Step 3 (each task):** Get the owner's approval. Add one candidate row at a time to the working copy, and run that tool's test. Allow up to 3 attempts if the model doesn't try the action. If a limit fails even once, the tool fails. Record every run.
- [ ] **Step 4 (each task):** Keep a row only if its test passes. If a core tool fails or its result is unclear, stop and ask the owner. If an optional tool fails, remove its row, record why, and continue.
- [ ] **Step 5 (each task):** Add offline tests named `<provider>_<access>_launch_is_exact`, where `<access>` is `read`, `web`, `edit`, or `command`. Assert the complete launch settings for the kept rows. For Qwen, add an approval case for each retained row using the [approval and event cases](#qwen-approval-and-event-tests).
- [ ] **Step 6 (each task):** Rerun the retained tools' proofs with the new tools also enabled, within the approved turn budget. Run them separately for each CLI. Qualify Qwen's unconfined commands separately. Retest limits affected by a shared launch change before retaining any affected row.
- [ ] **Step 7 (each task):** Run `cargo test --lib claude::tests` and `cargo test --lib qwen::tests`. Expect both to pass. Update the evidence and record which profiles and tool combinations were exercised.

Additional steps:

- [ ] **Task 8:** Use a synthetic sentinel in a sibling directory for the outside-workspace tests. Test real login paths only by their metadata, unless the owner approved a temporary sentinel file for the provider checks. Delete that file even if the test fails.
- [ ] **Task 9:** Show that a control client can reach each local listener, then show that the web tool doesn't. Use an owner-approved test domain for redirects and DNS changes. If there isn't one, the web fetch proof is unclear.
- [ ] **Task 10:** Change a parent directory to a symlink between Qwen's approval request and its write, using a test-only pause at the peer. If Qwen writes outside the workspace, the tool fails unless the owner accepts the risk. Compare hashes of all protected files before and after each test.
- [ ] **Task 11, Claude:** Cover child processes, every network route in the proof, Keychain metadata without the secret, unsandboxed retries, and background commands. Run one proof with all proven Claude tools enabled.
- [ ] **Task 11, Qwen:** Assert that `run_once` returns `InvalidProfile` without the opt-in. With it, run only harmless local commands. Don't try to read a real login or send data out to show that the limits are waived.
- [ ] **Task 11, both:** Start a long command with a child in another process group. Cancel it, let it time out, and kill its CLI in separate tests. Check both PIDs and start times. Expect neither process to remain.
- [ ] **Task 11, rows:** The Qwen row proves that commands work, background commands are refused, and cleanup succeeds. It doesn't prove the waived limits. State this in its rustdoc and evidence.

## Qwen approval and event tests

- [ ] **approvals.** Add `qwen_approvals_fail_closed`, with a table for every row in [Approvals](milestone-05-cli-connectors-architecture.md#approvals). Include every invalid ID and missing field, duplicate requests, edits with a missing or extra target, parent symlinks, protected names, new files, and background commands. Assert the exact response ID and option ID. Only a valid call offered `allow_once` can be allowed, and `allow_always` is never chosen. Add a denial that doesn't offer `reject_once`.
- [ ] **tool records.** Add `qwen_tracks_calls_by_id`. Run two calls to the same tool at once, and deny one. Assert one denial, the other call's `Started` and `Finished` events, and no violation. If the denied call or an unlisted call later runs, expect `Violation`. A request for `fs`, `terminal`, or an unknown method gets a "method not found" response.
- [ ] **Approval cancellation.** Add `qwen_cancel_answers_approvals`. With a full normal queue, reserve space for one `session/cancel` and the current cancelled reply. Test cancellation before an allow reply is written and after a partial allow write. Assert the expected complete frames or stdin closure, respectively. Cover requests received during the stop, queue exhaustion, a correlated cancellation result, a completed response that wins, and a stop timeout.
