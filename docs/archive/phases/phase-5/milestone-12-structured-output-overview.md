# P5-M12 — Structured output across connectors

Status: Done

Records the JSON Schema output status of every connector and admits it on oMLX, where the server enforces the schema. Before P5-M12, Claude Code, Codex, and the patched Qwen headless build were qualified, and oMLX and Ollama had no schema path.

## Scope

The project owner asked whether each connector can return structured output and to update the capabilities to match.

| Connector | Before P5-M12 | Probe on 2026-12-18 | Plan |
|---|---|---|---|
| oMLX 0.8.5, `Qwen4-35B-A3B-oQ6e-mtp` | No connector path | `response_format` with `json_schema` and `strict: true` returned JSON that matched the schema, even when the prompt asked for plain text and the schema allowed only enum values. This held for streamed output, nested schemas, and a schema with optional properties, with thinking off and on. | Send `response_format`, admit one-shot schema output on the probed model and version, and validate the reply locally. |
| Ollama 0.40.3 on port 8186, `0ce5ff81…` digest | Unsupported | Native `format` with a schema, `format: "json"`, and `/v1/chat/completions` `response_format` each returned HTTP 501 `structured output is unavailable`. Port 11434 was not running and was not probed. | No change. |
| Codex App Server 0.178.0, `gpt-5.6-luna` | Qualified from 0.172.0 | Not repeated. 0.178.0 is within the qualified major version. | No change. |
| Claude Code 2.1.352, `claude-sonnet-4-6` | Qualified from 2.1.334 | Not repeated. 2.1.352 is within the qualified major version. | No change. |
| Qwen Code stock ACP 0.30.3 | No connector path | `--help` still marks `--json-schema` as headless-only, and `qwen --acp --json-schema '{"type":"object"}'` exited with status 1. | No change. |
| Qwen Code patched headless build | Qualified on `0.28.4-alt-ai-literal.1` | Not repeated. The build is pinned to its exact version. | No change. |

Schema output combined with image input on oMLX stays unqualified. Sessions stay outside the oMLX connector's scope.

## Completion checklist

- [x] Send `response_format` for `OutputMode::JsonSchema` on oMLX, and parse the completed reply as the structured value.
- [x] Add a one-shot `StructuredOutput` evidence row for oMLX 0.8.5 with `Qwen4-35B-A3B-oQ6e-mtp`, and recheck the model before dispatch.
- [x] Offline tests cover the request body, a valid reply, an invalid reply, an unqualified model or version, and image input combined with a schema.
- [x] Pass a public live schema check on oMLX 0.8.5.
- [x] Update the [support matrix](../../../phase-1/evidence/README.md#optional-capability-evidence), [user guide](../../../user-guide.md), [README](../../../../README.md), [offline fixture inventory](../../../phase-1/evidence/offline-fixtures.md), and [Ollama evidence](../../../phase-1/evidence/ollama.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied.

## Verification record

- Direct probes, 2026-12-18: oMLX `0.8.5` on `127.0.0.1:8196` with `Qwen4-35B-A3B-oQ6e-mtp`. A plain-text prompt with an enum-only schema returned `{"zq_code": "ALPHA7"}`. A streamed nested schema returned a matching object. A claim schema with optional properties parsed with thinking off and with thinking on, which also streamed 9 reasoning frames before the content.
- Public client: `reference_omlx_structured_output` passed. Inspection reported `StructuredOutput` as `Verified`. A prose prompt completed with a locally validated object with thinking off and on. `reference_omlx_connector`, `reference_omlx_thinking_toggle`, and `reference_omlx_image_formats` passed as regression checks.
- Ollama `0.40.3` on port 8186 and stock Qwen ACP `0.30.3`: see the scope table. Both are unchanged.
- `cargo test --locked` passed 262 tests with 46 ignored, including 259 in the library. Formatting, Clippy with warnings denied, and rustdoc with warnings denied passed.
- With thinking off, the live claim reply had empty `evidence` arrays. The schema allows that, so the server constrains structure, not answer quality.

## Version rule follow-up

The project owner asked to relax the oMLX and Ollama version qualification to the major version only. Their gates now use the same-major floor check that P5-M7 added for the CLI connectors. Qualifications stay at oMLX `0.8.5` and Ollama `0.40.3`, and later releases with the same major version also qualify. For these `0.x` versions, that means any later `0.x` release. The oMLX tools gate also follows this rule. It relies on `tool_choice: "none"` suppressing server-configured MCP tools, which was observed only on `0.8.5`. Evidence rows now record the observed version instead of the qualified constant.

- [x] Switch the oMLX readiness, evidence, and dispatch version checks and the reference and local Ollama checks to the same-major floor rule.
- [x] Offline tests accept a later `0.x` version and reject a version below the floor and the next major version.
- [x] Update the [product scope](../../../product-scope.md), [support matrix](../../../phase-1/evidence/README.md#optional-capability-evidence), [user guide](../../../user-guide.md), and [troubleshooting guide](../../../troubleshooting-guide.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied.

Verification, 2026-12-18: `cargo test --locked` passed 263 tests with 32 library tests ignored. The new `later_versions_within_the_major_qualify` test verified schema and image evidence on oMLX `0.12.1`. A local Ollama image test passed on `0.41.0`. `0.8.4`, `0.40.2`, and `1.0.0` were rejected. Formatting, Clippy, and rustdoc passed with warnings denied. The four oMLX live tests passed again on `0.8.5`. `transport::tests::drop_stops_known_helpers` failed once in an earlier run and passed on every rerun. That code is outside this change.
