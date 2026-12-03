# P1-M10 — BU Ollama migration

Status: Done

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

## Private 1.2.0 candidate

| Item | Identifier |
|---|---|
| Clean source revision | `4ef16c2db4acf29c63e0f5ca3469d7ed3791d9e0` |
| Private archive | [alt-ai-1.2.0.crate](../../target/release-qualification/4ef16c2db4acf29c63e0f5ca3469d7ed3791d9e0/alt-ai-1.2.0.crate) |
| SHA-256 | `0393518c8f7eb07429c82c391e23f189781fb5be5908f1b0cde1bb7a71490a3a` |
| Source snapshot | [Git bundle](../../target/release-qualification/4ef16c2db4acf29c63e0f5ca3469d7ed3791d9e0/source.bundle) |

The source passed formatting, offline Clippy, 205 offline tests with 15 ignored, and rustdoc with warnings denied. Cargo verified the 125-file private archive, and the extracted archive passed the same test suite. The independent 1.1.0 consumer compiled against 1.2.0 with its existing public struct literals and enum matches. It passed synthetic loopback readiness, ordered streaming, final and repeated outcome retrieval, and one-shot completion. The archive VCS record matches the candidate revision without a dirty marker.

The candidate passed the existing generic one-shot text, ordered streaming, concurrent cancellation, and independent completion cases in four calls on the reference 8186 endpoint. One-shot completed in 2.400 s (19 input and 1 output token). Streaming completed in 587 ms (34 input and 71 output tokens). The local abort reconciled as uncertain and the concurrent request completed. The existing red and blue PNG cases both passed in two calls. Other connector qualification carries forward for the unchanged profiles and scope.

## BU live parity

BU source baseline `f7d12b852a84b1060edcf11470edf867e4b39db9` was tested with the synthetic harness at `9ff509fc8d1d6c173bf21b7887906bf389aff73d`. The live candidate was `4a76ac405eb78b81755aeb55530d5f447c0048a0`. The final cutover revision `db127834e25c1514b82cf417b2b1763d79b890d2` differs only in offline test code.

All local runs used the BU launcher with cloud disabled, Ollama 0.40.3, `qwen3.6:35b-a3b` with the recorded digest, 8,192 context tokens, 300 predicted tokens, thinking off, and signed keep-alive of −1. Caption temperature was 0.2, and the writers used the default first-attempt temperature. Each endpoint began from a cold server. Both distinct JPEGs passed all three grounding criteria (color, shape, and count). Each script parsed as two turns and fit the existing 12 s slide budget.

| Endpoint and check | Baseline elapsed | Candidate elapsed | Candidate result |
|---|---:|---:|---|
| 11434 cold load | 2,326 ms | 1,478 ms | Accepted |
| 11434 red circle | 853 ms | 847 ms | Grounded, 393 prompt / 91 output tokens |
| 11434 blue squares | 1,011 ms | 890 ms | Grounded, 393 / 101 tokens |
| 11434 English writer | 1,019 ms | 776 ms | Accepted, 352 / 100 tokens |
| 11434 Korean writer | 935 ms | 993 ms | Accepted, 434 / 111 tokens |
| 8186 cold load | 1,321 ms | 1,709 ms | Accepted |
| 8186 red circle | 813 ms | 1,126 ms | Grounded, 393 / 92 tokens |
| 18186 cold load | 6,613 ms | 2,290 ms | Accepted |
| 18186 blue squares | 2,069 ms | 1,186 ms | Grounded, 393 / 108 tokens |

Used 26 of 30 approved chats. BU used nine baseline and nine candidate chats. Two protocol probes confirmed the load and JPEG reply identity. Six generic connector regression chats exercised text, streaming, cancellation, and PNG. There were no reruns.

## BU artifact verification

The locked arm64 macOS metadata resolves `alt-ai` 1.2.0 from the vendored path and excludes it from the workspace. All 125 vendored package files match the digest-checked extraction. The adapter resolves Tokio 1.54.1 with runtime, networking, and time, and base64 0.23.1. The adapter and workspace lockfile no longer depend on `ureq`. The added dependency closure reports Apache-2.0 and MIT-family licenses, Unicode-3.0, BSD-2-Clause, Zlib, and dual Unlicense/MIT expressions. All are compatible with the project’s Apache-2.0 distribution.

## Offline parity

The paired BU fixture uses the same synthetic chat cases before and after migration. The candidate asserts the full warm-up and caption request bodies, exact image bytes, writer message order and temperatures, parser outcomes, and fixed diagnostic classes. The Start and Continue test opens a SQLite cache written by the frozen BU adapter and production store. It verifies a hit with the original provenance, no chat for invalid prompt settings, and a miss followed by a new description after a successful reload.

The worker fixtures cover FIFO request IDs and completions, nonblocking enqueue and drop, failed-check recovery, queue expiry without dispatch, and cancellation before dispatch or after a partial reply. The connector fixtures verify the 64 KiB and 16 KiB boundaries, including cumulative response chunks. They also exercise missing-model 404s, generic 404s, non-HTTP peers, remote and mismatched replies, version and digest invalidation, and malformed input or terminals.

## Parity dispositions

- The local profile preserves the non-streaming chat body and adds observational probes. The JPEG version, exact model manifest, and preview framing are checked before any prompt is sent. The owner approved restricting JPEG to the qualified version and model. The local writer can still use other local models.
- The happy-path chat payload preserves the model suffix, message order, preview bytes, and options. The local connector enforces the model identity on terminal replies. Oversized or malformed previews are rejected before chat. Final caption and writer parsing stays in BU.
- Diagnostics report fixed classes with HTTP error codes from typed connector diagnostics where available. The success trace uses final connector observations and token counts. A writer deadline covers queue, preparation, probes, and chat. The worker finishes bounded cancellation before dispatching the next accepted job.

The owner accepted these differences on 2026-12-03 and approved landing the BU cutover locally once the build and revert gates pass.

## Cutover gates

On 2026-12-03, the alt-ai Cargo gate passed at `4ef16c2`: formatting, Clippy with warnings denied, and 205 tests with 24 ignored. BU's `make check` passed from a clean worktree at `db127834e25c1514b82cf417b2b1763d79b890d2` against the vendored 1.2.0 crate: 104 tests passed and 2 live tests were ignored. Reverting `db12783` alone restores a tree identical to the pre-cutover fixture revision `9ff509f`, which removes alt-ai and restores `ureq`. `make check` passed on the reverted tree: 153 tests passed and the same 2 live tests were ignored. The higher count reflects the baseline wire-format tests that the cutover replaces. The cutover then fast-forwarded BU `main` locally to `f8a3f489bc42e8429fa8f5d9d4fdd0fabc5f6c6f`, which adds the BU P2-M9 closing record.

## Completion checklist

- [x] Owner decisions and BU milestone order are recorded, and BU has a linked implementation checklist. The actual BU baseline and candidate revision are recorded. [Owner decisions](#owner-decisions) · [BU live parity](#bu-live-parity)
- [x] Paired loopback fixtures confirm equivalent prompts, JPEG bytes, model locality, warm-up, generation options, and caption and writer results. Document and obtain approval for any caller-visible difference. [Offline parity](#offline-parity) · [Parity dispositions](#parity-dispositions)
- [x] Start and Continue revalidate the launch-time host setting and reload the staged prompt YAML. A failed check invalidates previous readiness, and a successful check restores operation. Existing caption cache entries retain their provenance. [Offline parity](#offline-parity)
- [x] The worker preserves FIFO processing, request IDs, and one completion per accepted job while the GUI remains responsive. Expired writer jobs send no request. A stalled preflight or generation respects the approved deadline and cleanup bounds, completes once, and leaves the worker ready for the next eligible job. [Offline parity](#offline-parity)
- [x] Negative fixtures cover bad configuration, connection vs. protocol failures, model-specific vs. generic 404s, 413/415, non-local routing, malformed or oversized previews and responses, model mismatch, unqualified images, and truncated or missing terminals. Only a validated final result reaches the application. Diagnostics use fixed labels and omit request and reply content. [Offline parity](#offline-parity)
- [x] Existing Ollama text, streaming, and qualified PNG cases passed on the candidate. The existing public API consumer built unchanged and passed the synthetic exchange. [Candidate verification](#private-120-candidate)
- [x] The selected private artifact passes package and downstream consumer checks. BU builds from a clean checkout against the verified artifact. Record the source revision, SHA-256, and dependency approvals. [Candidate](#private-120-candidate) · [BU artifact verification](#bu-artifact-verification) · [Cutover gates](#cutover-gates)
- [x] Live BU checks passed warm-up, two image-grounded captions, and valid English and Korean scripts. The record includes timings, statuses, grounding, parser results, scope, and attempts. [BU live parity](#bu-live-parity)
- [x] The [alt-ai Cargo gate](../contribution-guide.md#required-validation) and BU’s documented `make check` gate pass. The cutover can be reverted as one change and the restored BU tree builds. [Cutover gates](#cutover-gates)
- [x] Update affected guides and the [connector support matrix](evidence/README.md). Record acceptance and mark P1-M10 done in the phase plan. The owner kept Phase 1 Active and will close it as a separate task. [Phase 1 changelog](changelog.md)
