# Connector verification evidence

Status: Active

Find tested connector versions, profile settings, and feature combinations for this checkout. For a packaged release, use the [release notes and corresponding source tag](../../../README.md#releases).

See [P1-M8 release qualification](../milestone-08-release-qualification-overview.md) for the 1.0.0 candidate and GU handoff.

## Built-in connector support

| Provider | Connector protocol | Baseline qualification | Cancellation |
|---|---|---|---|
| [Ollama](ollama.md#p1-m4-connector-verification) | Native HTTP chat | Ollama `0.40.3`, reference loopback endpoint, `qwen3.6:35b-a3b`. Readiness, one-shot text, and streaming. | Local abort. Provider outcome remains uncertain without a terminal. |
| [Codex](codex.md#p1-m6-connector-qualification) | App Server over stdio | Codex `0.172.0` with `gpt-5.6-luna`. Readiness, one-shot text, streaming, cached web search, and opt-in read-only filesystem MCP. | Provider-confirmed in the live checks. |
| [Claude Code](claude-code.md#p1-m14-managed-tools-qualification) | Print-mode stream JSON | Claude Code `2.1.334` with `claude-sonnet-4-6`. Readiness, one-shot text, and streaming with tools off. | Provider-confirmed in the live text check. |
| [Qwen Code](qwen-code.md#qwen-code-0284-requalification) | Stock ACP over stdio | Qwen Code `0.28.4` with `qwen3.6:35b-a3b`. Readiness, one-shot text, and streaming under Qwen’s default tool policy. | Provider-confirmed through the built-in connector. |

The table records representative baseline runs. See the [optional capability evidence](#optional-capability-evidence) for later versions qualified for specific workloads.

Qwen Code owns permissions for its built-in tools. Qwen profiles with any alt-ai allowed tool fail configuration validation. A successful `Client::check` verifies ACP initialization and leaves authentication, model, inference and tools unknown. The scoped native-session row requires an advertised resume path. See the [user guide warning](../../user-guide.md#security-warnings).

Claude Code profiles require an empty `allowed_tools` set. The project owner
deferred all alt-ai-selected Claude tools for 1.0.0 after the P1-M12 managed-hook investigation.
[P1-M12 disposition](../milestone-12-cli-tool-qualification-overview.md).
The `managed_tools` opt-in delegates tools to Claude's managed policy, and `check()` reports `tools: Unknown`.
Its live evidence is Claude Code `2.1.334` with `claude-sonnet-4-6`, under the reference host's managed policy.
That covers workspace `Read`, text delivery, and cancellation with no tool running. Subagent delegation ends with `ToolViolation`.
The [release qualification](../milestone-08-release-qualification-overview.md) records the tested `prompt_commands` cases. Claude decides which slash commands are available in print mode.
[P1-M14 evidence](claude-code.md#p1-m14-managed-tools-qualification).

## Model discovery

The [user guide](../../user-guide.md#list-and-choose-models) maps each connector to its discovery source, reported reasoning choices, and tested version. See the [Phase 2 discovery record](../../archive/phases/phase-2/milestone-01-model-discovery-overview.md#completion-checklist) and the later [Codex](../../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence) and [Claude Code](claude-code.md#model-listing) checks.

## Optional capability evidence

These capabilities are gated by the exact model, version, policy, and feature combination. See the [P1-M7 live scope and dispositions](optional-capabilities.md) and the [P4-M1 live evidence](../../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence).

| Connector | Structured output | Image input | Native resume | Compaction |
|---|---|---|---|---|
| [Ollama](ollama.md) | Unsupported on the reference endpoint | One trailing PNG on the original reference profile. One trailing JPEG on the local non-streaming profile with Ollama `0.40.3` and a qualified model digest. [Original digest](../milestone-10-bu-ollama-migration-overview.md#baseline-verification) · [Installed digest](../../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence). [BU live parity](../milestone-10-bu-ollama-migration-overview.md#bu-live-parity) | Unsupported on native chat | Unsupported on native chat |
| [Codex](codex.md) | One-shot on `0.172.0` and `0.178.0` with `gpt-5.6-luna` and tools off | One-shot inline PNG. Schema also qualifies with exactly one text part followed by one PNG and explicit low effort. | 0.172.0 with explicit persistence opt-in | 0.172.0 in retained sessions |
| [Claude Code](claude-code.md) | One-shot on `2.1.334` and `2.1.348` with `claude-sonnet-4-6` and the isolated profile | Deferred | Disabled under the qualified tool policy | Deferred |
| [Qwen Code](qwen-code.md) | P1-M9 headless one-shot on the `0.28.4-alt-ai-literal.1` build against a loopback endpoint, with GU's two schemas | Unqualified | Stock ACP `0.29.4`, `qwen3.6:35b-a3b(openai-responses)`, default approvals and both persistence opt-ins. Verified on local Ollama. | Unqualified |

`Client::capabilities` reports the same rows for a whole request shape, together with the connector restrictions that rows do not record. [Inspection evidence](../../archive/phases/phase-2/milestone-03-backend-capabilities-overview.md#verification-evidence).

The [offline fixture inventory](offline-fixtures.md) links deterministic tests and sanitized fixtures.

On local Ollama 0.40.3 with the qualified `qwen3.6:35b-a3b` digest, both JPEG controls passed. Native AV1-in-HEIF and HEVC-in-HEIC samples returned HTTP 400. [P5-M1 first-round results](../../phase-5/milestone-01-heif-image-input-findings.md#local-ollama-first-round)

Direct CLI probes found a processing failure on Codex App Server, PNG conversion in Claude Code, and omission of HEIF and HEIC image blocks on Qwen Code ACP with local Ollama. These probes cover the tested AV1-in-HEIF and HEVC-in-HEIC samples. [Codex and Claude Code results](../../phase-5/milestone-01-heif-image-input-findings.md#codex-and-claude-code-second-round) · [Qwen Code results](../../phase-5/milestone-01-heif-image-input-findings.md#qwen-code-acp-second-round)

The [P2-M2 model-selection record](../../archive/phases/phase-2/milestone-02-model-selection-overview.md#verification-evidence) links the scripted, loopback and live regressions for the selected-model API.

The [capability experiments](../../archive/phases/phase-2/milestone-04-capability-experiments-findings.md) record combined recognition, retention dispositions and paired performance results.
