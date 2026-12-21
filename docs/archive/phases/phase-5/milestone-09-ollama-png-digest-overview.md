# P5-M9 — Ollama PNG on the earlier Qwen digest

Status: Done

Qualify PNG input on the local Ollama profile for the earlier `0ce5ff81…` `qwen3.6:35b-a3b` digest. The default endpoint on port 8186 serves that digest, so PNG photo jobs there waited for the `ea74e05c…` digest.

## Scope

- The project owner reported that PNG jobs on port 8186 wait because that endpoint's model digest is qualified for JPEG only, and asked to check whether the current model accepts PNG.
- Add `image/png` to the `0ce5ff81…` digest on Ollama `0.40.3`. JPEG stays qualified on both digests. WebP stays scoped to `ea74e05c…` because it was not probed on the earlier digest.
- Out of scope: WebP on `0ce5ff81…`, other models, and other Ollama versions.

## Completion checklist

- [x] Probe the 8186 model directly with the red-circle and blue-squares PNG fixtures.
- [x] Map the `0ce5ff81…` digest to JPEG and PNG, and update the offline digest test.
- [x] Add `ollama_local_png_live` and pass it, with `ollama_local_jpeg_live`, against port 8186 through the public client.
- [x] Update the [support matrix](../../../phase-1/evidence/README.md) and the [user guide](../../../user-guide.md).
- [x] Pass formatting, Clippy, offline tests, and rustdoc with warnings denied.

## Verification record

- Direct probe, 2026-12-17: Ollama `0.40.3` on `127.0.0.1:8186` listed one `qwen3.6:35b-a3b` entry with digest `0ce5ff81f9ffdf89dd8192ca7b5d34cefd8996a875b3aaaaafaf5c4813569eba`, and `/api/show` reported `vision`. With thinking off, temperature 0, and the qualification prompt, `shape-a.png` returned `red circle 1` and `shape-b.png` returned `blue square 2`.
- Public client, same endpoint: `ollama_local_png_live` passed. Capability inspection reported both PNG shapes as `Verified`, and both fixtures returned the expected answers. `ollama_local_jpeg_live` passed as a regression check.
- `cargo test --locked` passed 257 unit tests with the updated digest test. Formatting, Clippy, and rustdoc passed with warnings denied.
