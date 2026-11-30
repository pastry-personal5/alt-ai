# Ollama HTTP verification

Status: Active

Live probe record for the local Ollama HTTP server supplied by the operator.

- Client version: `0.40.3`
- Endpoint: `http://127.0.0.1:8186`
- Models observed: local model catalog included `gemma4:31b`, `gemma4:12b`, and `qwen3.6:35b-a3b`
- Reference model for 1.0.0 testing: `qwen3.6:35b-a3b`; request option `think:false`; bounded `num_predict` values
- Expected invariant: NDJSON chat terminal frame with `done: true`, stop reason, and synthetic text
- One-shot observed: HTTP success; response contained `message.content: "SMOKE_OK"`, `done:true`, and `done_reason:"stop"`
- Streaming observed: HTTP success; 24 NDJSON frames; provisional message deltas arrived before a terminal frame with `done:true` and `done_reason:"stop"`
- Additional model evidence: `translategemma:12b`, `gemma4:12b`, and `gemma4:31b` also returned qualifying terminal text with bounded requests
- Capability status: endpoint reachability, model listing, one-shot text, and streaming are verified; cancellation, structured output, image input, and overflow behavior remain `unknown`
- Follow-up: run a client-abort probe that records whether the server emits a terminal frame after disconnect, then exercise schema, image, and overflow behavior

Prior-art note: the existing BU adapter uses bounded response reads, explicit `done`/`done_reason` validation, structured-content parsing, separate connect/total deadlines, missing-model classification, and sanitized timing diagnostics. These are implementation requirements for the shared connector, while its caption-specific YAML and callback API are not carried forward.
