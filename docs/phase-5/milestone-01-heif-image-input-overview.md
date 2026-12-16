# P5-M1 — HEIF image input

Status: Active

Test whether the backend accepts HEIF and HEIC file bytes natively, then qualify any resulting public API path. Verify the existing JPEG route and record unsupported combinations by connector and format. [Architecture](milestone-01-heif-image-input-architecture.md) · [Format findings](milestone-01-heif-image-input-findings.md)

## Current support

- Callers can submit JPEG file bytes with `Part::jpeg`. Local Ollama qualifies one user message with text followed by one JPEG in a non-streaming request on Ollama 0.40.3 with `qwen3.6:35b-a3b` at a qualified manifest digest. [User guide](../user-guide.md#local-ollama-warm-up-and-jpeg) · [Live evidence](../archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md#live-evidence)
- Shared request validation limits image input to PNG and JPEG, with JPEG enabled only for local Ollama. HEIF and HEIC inputs are rejected before dispatch. [Request validation](../../src/runtime/request.rs)

## Scope

- The first test round covered one-shot, non-streaming text output on the existing local Ollama JPEG profile. The second covered direct probes on Codex, Claude Code, and Qwen Code. Both rounds tested the source formats through the backend or CLI protocol before any change to runtime admission.
- Scope any qualified delivery to caller-owned bytes for a single primary still image. Define coverage by input MIME type, container brand, and primary-image codec. Use a verified HEIC fixture and a separate verified HEIF fixture. Record which variants each fixture covers.
- Preserve existing JPEG input and regression-test PNG if runtime behavior changes. Image conversion inside alt-ai, additional JPEG profiles, new Claude Code and Qwen Code image transports, file-path handling, image sequences, and auxiliary images as separate inputs are outside implementation scope.
- Record each unsupported, unverified, or deferred format and profile in the [format findings](milestone-01-heif-image-input-findings.md), including any caller-side workaround. An unsupported format can be the outcome of qualification. The [Phase 5 exit criteria](phase-5.md#exit-criteria) govern closure.

## Owner review gate

The owner reviewed the Ollama report and requested the second test round. Publish those findings for review before changing runtime admission or marking P5-M1 done. Phase 5 closure also requires explicit owner approval. [Phase 5 exit criteria](phase-5.md#exit-criteria)

## Second test round

Test native HEIF and HEIC delivery on Codex App Server, Claude Code print mode, and Qwen Code ACP with the configured local Ollama endpoint. Use synthetic inputs and a JPEG or PNG image recognition control on each route. Record the installed CLI, effective model, destination, format, and failure stage. If a route cannot deliver the control, explain what the result establishes and leave backend decoding unverified.

## Completion checklist

- [x] Record native probe results with passing JPEG controls and the planned disposition of each format and profile. [First-round results](milestone-01-heif-image-input-findings.md#local-ollama-first-round)
- [x] Verify the existing local Ollama JPEG route and record unsupported-format notes, including the failure stage and control result. [Public JPEG control and native failures](milestone-01-heif-image-input-findings.md#local-ollama-first-round)
- [x] Publish the first Ollama test report, link the limitations from the connector support matrix, and run the [standard Cargo gate](../contribution-guide.md#required-validation). Formatting and Clippy passed. The offline test suites passed 242 tests and skipped 37 opt-in tests.
- [x] Record the owner’s decision on the first round. [Phase 5 changelog](changelog.md)
- [x] Record the HEIF, HEIC, and control results on [Codex and Claude Code](milestone-01-heif-image-input-findings.md#codex-and-claude-code-second-round) and [Qwen Code ACP](milestone-01-heif-image-input-findings.md#qwen-code-acp-second-round).
- [ ] Record the owner’s decision on the second-round results.
- [ ] For any native path selected for implementation, document supported MIME types, brands, codecs, request shapes, and limits. Obtain approval before changing dependencies or build tools.
- [ ] For any runtime change, verify that public capability inspection and request admission agree. Use offline fixtures to cover valid, malformed, mislabeled, unsupported, and oversized inputs, including wire size limits and rejection before dispatch.
- [ ] For any newly admitted format, submit paired synthetic files through the public API and verify expected color, shape, and count. Record exact versions, models, profiles, and variants. Verify JPEG and PNG regressions.
- [ ] If support changes after review, update the README, user guide, and connector support matrix and rerun the standard Cargo gate.
