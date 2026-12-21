# P5-M10 — WebP input across backends

Status: Done

Record the WebP input disposition for every backend and admit still WebP wherever the public client can deliver it and a live check passes. Earlier milestones qualified WebP on oMLX and on one local Ollama digest only.

## Scope

The project owner asked to find out WebP input support on every backend and update the capabilities to match.

| Backend | WebP before P5-M10 | Plan |
|---|---|---|
| oMLX 0.8.5 | Qualified. [P5-M4](milestone-04-omlx-image-input-overview.md) | No change. |
| `OllamaLocal`, `ea74e05c…` digest | Qualified. [P5-M1 findings](milestone-01-heif-image-input-findings.md#public-local-ollama-image-input) | No change. |
| `OllamaLocal`, `0ce5ff81…` digest | Not probed. [P5-M9](milestone-09-ollama-png-digest-overview.md) | Probe on port 8186, then admit. |
| Reference `Ollama` profile | PNG only | Probe on port 8186, then admit. |
| Codex App Server 0.178.0, `gpt-5.6-luna` | PNG only. The raw App Server route recognized both WebP variants. [Probe](milestone-01-heif-image-input-findings.md#additional-still-format-probes) | Admit WebP on the one-shot image shape. WebP with structured output stays unqualified. |
| Claude Code, Qwen Code ACP | Raw routes recognized WebP, but alt-ai sends no images on these routes. | Out of scope. Adding image transport is a new feature. |

WebP means the simple opaque still accepted by `Part::webp` (lossy VP8 or lossless VP8L). Animation, alpha, and extended VP8X files stay rejected. If a live check fails, record the result and leave that path unadmitted.

## Completion checklist

- [x] Probe both WebP fixtures directly on the `0ce5ff81…` digest at port 8186.
- [x] Admit WebP on the `0ce5ff81…` digest, update the offline digest test, and pass `ollama_local_png_and_webp_live` against port 8186.
- [x] Admit WebP on the reference `Ollama` profile with an offline test, and pass a public live WebP check against port 8186.
- [x] Admit WebP on the Codex one-shot image shape with an offline test, and pass a public live WebP check on Codex 0.178.0.
- [x] Update the [support matrix](../../../phase-1/evidence/README.md), [user guide](../../../user-guide.md), [README](../../../../README.md), [findings table](milestone-01-heif-image-input-findings.md), and [offline fixture inventory](../../../phase-1/evidence/offline-fixtures.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied.

## Verification record

- Direct probe, 2026-12-17: Ollama `0.40.3` on `127.0.0.1:8186` served the `0ce5ff81…` digest. With thinking off, temperature 0, and the shape prompt, `red-circle.webp` (lossy VP8) returned `red circle 1` and `blue-squares.webp` (lossless VP8L) returned `blue square 2`, both HTTP 200 with `done_reason` `stop`.
- Public client against port 8186: `ollama_local_png_and_webp_live`, `ollama_local_png_live`, `ollama_local_jpeg_live`, `ollama_images_live`, and `ollama_webp_live` passed. Both WebP shapes were inspected as `Verified`. The reference profile sets no temperature, and one run answered `red circle1`, so `ollama_webp_live` compares answers without whitespace.
- Codex App Server `0.178.0`, `gpt-5.6-luna`: `codex_webp_live` passed. Inspection reported the one-shot WebP shape as `Verified` and WebP with a schema as not verified, and both fixtures returned the expected answers. `codex_images_live` passed as a PNG regression check.
- `cargo test --locked --lib` passed 257 tests with 32 ignored. Formatting, Clippy with warnings denied, and rustdoc with warnings denied passed.
- Claude Code and Qwen Code ACP are unchanged. Their raw routes recognized WebP in [P5-M1](milestone-01-heif-image-input-findings.md#additional-still-format-probes), but alt-ai sends no images on them.
