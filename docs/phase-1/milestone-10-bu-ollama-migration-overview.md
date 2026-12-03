# P1-M10 — BU Ollama migration

Status: Active

Move Ollama transport and photo preview input for buddi (BU) to `alt-ai` while preserving caption prompts, parsing, cache provenance, and slideshow behavior. The [architecture plan](milestone-10-bu-ollama-migration-architecture.md) compares the current BU worker with the qualified `alt-ai` 1.1.0 candidate and defines the parity checks.

## Prerequisites

- [P1-M9 is done](milestone-09-gu-parity-cutover-overview.md#p1-m10-handoff). Use its [private 1.1.0 candidate](milestone-09-gu-parity-cutover-overview.md#110-candidate-record) as the package baseline.
- The inspected BU baseline is `f7d12b852a84b1060edcf11470edf867e4b39db9`. Recheck the actual implementation base and preserve any intervening changes. BU’s active Phase 2 has open speech and playback work. Agree where the migration fits, then add the corresponding milestone and checklist in BU before editing its source or manifests.
- Resolve the decisions below and record the answers in the applicable phase changelogs before implementation.

## Baseline verification

BU’s clean checkout matched `f7d12b852a84b1060edcf11470edf867e4b39db9`. `cargo metadata --locked --offline --no-deps --format-version 1` resolved the BU workspace. `cargo test -p buddi-ollama --offline` passed 21 unit, 9 integration, and 3 diagnostics tests, with 2 live tests ignored. This is the baseline before adding paired fixtures.

The private 1.1.0 archive matched the P1-M9 SHA-256 `287afbe1182658a64c02c6a9a2ed54f15cfc5806db19226496d7519dd67a4553`. The recorded source revision `c09b956bccfa1e0897d4aa685cc447f13c1449f7` identifies `alt-ai` 1.1.0 under Apache-2.0. [P1-M9 candidate record](milestone-09-gu-parity-cutover-overview.md#110-candidate-record)

The extracted 1.1.0 archive passed all 199 offline tests with 15 ignored. Its P1-M9 independent consumer is retained for recompilation against the candidate.

The BU baseline through the production adapter on cloud-disabled Ollama 0.40.3 at `127.0.0.1:11434` passed five chats. Cold warm-up took 2,326 ms. The red circle and two blue squares were grounded on color, shape, and count, taking 853 ms (91 output tokens) and 1,011 ms (112 tokens). The English and Korean scripts parsed as two turns, taking 1,019 ms and 935 ms. Port 8186 passed cold warm-up in 1,321 ms and the red circle in 813 ms (81 output tokens). The port 18186 override passed cold warm-up in 6,613 ms and the blue squares in 2,069 ms (114 tokens). Two additional protocol probes confirmed the exact `qwen3.6:35b-a3b:local` reply identity and the `load` and `stop` terminal reasons. The installed model manifest digest is `0ce5ff81f9ffdf89dd8192ca7b5d34cefd8996a875b3aaaaafaf5c4813569eba`.

## Scope

- Move startup and Continue readiness, model warm-up, and photo caption requests to the shared connector. Preserve local-only routing, the existing JPEG preview, generation settings, caption and detail parsing, and cache provenance.
- The proposed cutover includes the dialogue writer’s transport because it uses the same worker and ready model. Preserve the writer’s prompts, roleplay rules, validation, retries, and shared slide deadline. If the owner defers the writer, resolve how it will share readiness and residency with the caption path, then revise the architecture and acceptance rows before implementation.
- Keep the Google Photos fetch and display paths, Qt and application ports, cache schema, speech, and playback outside the migration. Limit any `alt-ai` API or connector changes to gaps confirmed by parity checks.

## Owner decisions

| Decision | Approved on 2026-12-03 |
|---|---|
| BU scope and sequencing | Run BU P2-M9 next and migrate the describer and writer together. |
| Ollama compatibility | Use bounded non-streaming exchanges. Preserve the documented loopback rules, JPEG bytes, local model selection, generation settings, and load acknowledgement. Restrict JPEG captions to the live-qualified version and model. Bring any further compatibility loss or public API break back for approval. |
| Dependencies and private artifact | Vendor the digest-verified private crate in BU. Approved direct alt-ai, Tokio, and the existing base64 version. Approved private version 1.2.0. GU remains pinned to its 1.1.0 digest. |
| Live campaign | Up to 30 chat requests total across baseline and candidate, including warm-ups and retries. Use cloud-disabled Ollama 0.40.3 with `qwen3.6:35b-a3b` and cover launcher port 8186, standard port 11434, and loopback overrides. Ground captions on synthetic JPEGs with known color, shape, and count. Exercise English and Korean scripts, keep the existing deadlines, and record baseline and candidate timings. |

## Completion checklist

- [ ] Owner decisions and BU milestone order are recorded, and BU has a linked implementation checklist. The actual BU baseline and candidate revision are recorded.
- [ ] Paired loopback fixtures confirm equivalent prompts, JPEG bytes, model locality, warm-up, generation options, and caption and writer results. Document and obtain approval for any caller-visible difference.
- [ ] Start and Continue revalidate the launch-time host setting and reload the staged prompt YAML. A failed check invalidates previous readiness, and a successful check restores operation. Existing caption cache entries retain their provenance.
- [ ] The worker preserves FIFO processing, request IDs, and one completion per accepted job while the GUI remains responsive. Expired writer jobs send no request. A stalled preflight or generation respects the approved deadline and cleanup bounds, completes once, and leaves the worker ready for the next eligible job.
- [ ] Negative fixtures cover bad configuration, connection vs. protocol failures, model-specific vs. generic 404s, 413/415, non-local routing, malformed or oversized previews and responses, model mismatch, unqualified images, and truncated or missing terminals. Only a validated final result reaches the application. Diagnostics use fixed labels and omit request and reply content.
- [ ] Existing Ollama text, streaming, and qualified PNG cases pass on the candidate. An existing public API consumer builds with any required source changes documented and approved.
- [ ] The selected private artifact passes package and downstream consumer checks. BU builds from a clean checkout against the verified artifact. Record the source revision, SHA-256, and dependency approvals.
- [ ] Live BU checks on the approved local scope demonstrate warm-up, two image-grounded captions from distinct synthetic JPEGs, and, if included, valid English and Korean scripts. Record timings, statuses, grounding and parser results, the tested version, model, and endpoint scope, and attempts used. Link the recorded evidence from this checklist.
- [ ] The [alt-ai Cargo gate](../contribution-guide.md#required-validation) and BU’s documented `make check` gate pass. The cutover can be reverted as one change and the restored BU tree builds.
- [ ] Update affected guides and the [connector support matrix](evidence/README.md). Record acceptance and mark P1-M10 done in the phase plan. Close Phase 1 once its [exit criteria](phase-1.md#exit-criteria) hold.
