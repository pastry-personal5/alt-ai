# Phase 6 changelog

Status: Active

Records owner decisions and plan changes for Phase 6.

## Entries

- 2026-12-28 — The owner requested the next minor release. `6.5.0` ships the [P6-M5 file prompt](milestone-05-transcription-context-overview.md#v650-release), and realtime prompts stay open.

- 2026-12-27 — The owner requested a [transcription context milestone](milestone-05-transcription-context-overview.md), design, and implementation.

- 2026-12-27 — The owner approved fixing the Qwen literal build script and testing it with an isolated fixture.

- 2026-12-27 — Reopened P6-M4 for the requested [code review and fixes](milestone-04-omlx-file-transcription-overview.md#code-review-follow-up) and returned it to `Done` after the offline checks passed. Phase 6 stays `Active`.

- 2026-12-27 — P6-M4 is `Done`. Phase 6 stays `Active`. [File transcription evidence](milestone-04-omlx-file-transcription-overview.md#verification)

- 2026-12-27 — The owner approved the [P6-M4 API](milestone-04-omlx-file-transcription-overview.md), reqwest multipart subject to license review, and the 6.4.0 target.

- 2026-12-26 — Reopened P6-M3 for the requested code review and returned it to `Done` after correcting live limits, request validation, capability reports and transport traces. Phase 6 stays `Active`. [Review verification](milestone-03-omlx-live-transcription-overview.md#phase-6-review-follow-up)

- 2026-12-26 — P6-M3 is `Done`. Phase 6 stays `Active`, and releasing `6.3.0` awaits the owner's direction. [Verification record](milestone-03-omlx-live-transcription-overview.md#verification-record)

- 2026-12-26 — The project owner approved the P6-M3 plan, including version `6.3.0` and the `Client::transcribe_live` API, and directed that work start. [P6-M3](milestone-03-omlx-live-transcription-overview.md#owner-decisions)

- 2026-12-26 — P6-M3 plan reviewed against the oMLX 0.8.9 source and the alt-ai runtime, at the owner's request. The plan now keeps the API key out of library logs, signals readiness, refuses to queue live audio, separates sent audio from public events, and documents the server's speech thresholds. Runtime support now comes before the WebSocket exchange. [Architecture](milestone-03-omlx-live-transcription-architecture.md)

- 2026-12-26 — The project owner added oMLX file transcription as the milestone after P6-M3, which reverses the earlier decision to drop it. Detailed planning waits. [P6-M4](phase-6.md#p6-m4-omlx-file-transcription)

- 2026-12-26 — The project owner requested P6-M3 for live microphone transcription on oMLX and dropped file streaming. The owner approved adding a dependency, chose `mlx-community/Qwen3-ASR-1.7B-bf16` as the first model, and accepted text after each speech pause. Sessions usually last over 30 minutes, and applications convert their own audio. The version target and API shape await confirmation. [P6-M3](milestone-03-omlx-live-transcription-overview.md#owner-decisions)

- 2026-12-25 — The project owner directed the `6.2.0` release, which ships P6-M2. Phase 6 stays `Active`. [Release notes](../releases/v6.2.0.md)

- 2026-12-25 — The project owner kept the warm-up limit for models listed only by an alias, so warm-up runs the same model-list check as chat. P6-M2 is `Done` again, and Phase 6 stays `Active`. [Owner decisions](milestone-02-omlx-app-readiness-overview.md#owner-decisions)

- 2026-12-25 — The project owner reopened P6-M2 for a review with fixes. `thinking_budget` is now sent only when the request turns thinking on, and the docs cover models that can't be warmed up because the server lists only their alias. Both findings come from the installed 0.8.9 server source. [Open items](milestone-02-omlx-app-readiness-overview.md#completion-checklist)

- 2026-12-25 — The project owner exempted the live cold-load test from P6-M2. The milestone is `Done`, and Phase 6 stays `Active`. [Verification record](milestone-02-omlx-app-readiness-overview.md#verification-record)

- 2026-12-25 — The project owner added `top_p`, `top_k`, `min_p`, the three penalties, `seed`, `stop`, and then `thinking_budget` to P6-M2, instead of waiting for buddi's comparison. [Design](milestone-02-omlx-app-readiness-architecture.md#sampling-settings)

- 2026-12-25 — The project owner directed that the oMLX version and model-list lookups get their own fixed limit, such as 1 MiB, and report the real error. The P6-M2 plan now covers `Client::list_models` too, through a new `Error::ModelListFailed(Diagnostic)`. The owner approved the variant and the start of implementation. [Design](milestone-02-omlx-app-readiness-architecture.md#model-list-errors)

- 2026-12-25 — The project owner requested a P6-M2 plan to prepare the oMLX connector for buddi. The project owner then chose the typed `OmlxWarmup` request, set the version target to `6.2.0`, and approved widening and retitling the phase from "Reasoning controls" to "Request controls and application readiness". The owner also directed that Phase 6 stay open after its first two milestones. [P6-M2](milestone-02-omlx-app-readiness-overview.md#owner-decisions)

- 2026-12-22 — The project owner requested explicit per-backend reasoning controls, with Off meaning disable model thinking. [P6-M1](milestone-01-reasoning-effort-overview.md)

- 2026-12-21 — The project owner directed the start of Phase 6 following the closure of [Phase 5](../archive/phases/phase-5/phase-5.md). Phase 6 must stay open until the project owner explicitly approves closure. The phase goal and first milestone are pending owner direction.
