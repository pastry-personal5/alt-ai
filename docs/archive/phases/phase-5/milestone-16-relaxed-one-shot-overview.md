# P5-M16 — Relaxed one-shot qualification

Status: Done

Add an opt-in policy for applications to attempt one-shot image and structured output requests without exact model, effort, or digest qualification across Codex, Claude Code, Ollama, and oMLX. The default client keeps requiring evidence.

## Owner decision and scope

On 2026-12-21 the owner requested relaxed qualification across the Agentic Graph RAG backends. Allow requests with missing qualification when the connector can represent them and the observed backend supports the request path. Keep connector restrictions, tool isolation, local endpoint and response validation, explicit negative evidence, and native session qualification. Report admission without evidence separately from verified capability.

## Completion checklist

- [x] The opt-in policy reaches inspection, initial admission, and dispatch on the four backends.
- [x] Existing strict behavior and known unsupported paths remain covered.
- [x] Offline tests exercise different model IDs and reasoning effort, plus oMLX preset names and Ollama vision declarations.
- [x] Formatting, Clippy, tests, and documentation checks pass.

## Verification record

- Offline fixtures completed image and schema requests on an oMLX alias, a local Ollama model with a changed digest, Codex image plus schema on a different model at high effort, and Claude Code schema on a different model. Strict-client fixtures still cover rejection of unqualified models and unsupported paths.
- `cargo test --offline` passed 266 tests (263 library and 3 documentation), with 46 ignored live or platform-specific tests. Formatting, Clippy with warnings denied, and rustdoc with warnings denied passed.
- Merged the v6.0.0 release into the relaxed qualification branch. The merged source passed 266 offline tests with 46 ignored, formatting, Clippy with warnings denied, and rustdoc with warnings denied.
