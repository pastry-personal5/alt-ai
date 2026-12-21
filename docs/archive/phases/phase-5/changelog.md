# Phase 5 changelog

Status: Done

Records owner decisions and plan changes for Phase 5.

## Entries

- 2026-12-21 — The project owner approved closing Phase 5 and starting Phase 6. The 15 milestones in the closure record were complete, including the verified `v6.0.0` release. [Phase 6 plan](../../../phase-6/phase-6.md)
- 2026-12-21 — The owner requested opt-in relaxed one-shot qualification for the Agentic Graph RAG connectors. [P5-M16](milestone-16-relaxed-one-shot-overview.md)
- 2026-12-21 — Published `v6.0.0` from commit `55430a7` and verified the downloaded Cargo archive. [Verification record](milestone-15-v6-release-overview.md#verification-record)
- 2026-12-21 — The project owner requested publication of the oMLX thinking change. P5-M15 targets `v6.0.0` because the change affects requests that inherited the server's thinking setting. [Release plan](milestone-15-v6-release-overview.md)
- 2026-12-21 — The project owner requested opt-in thinking for Qwen4 on oMLX. [P5-M14](milestone-14-omlx-thinking-overview.md)

- 2026-12-18 — Completed P5-M13. v5.4.0 was published from commit `9c9c141` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-13-v5-4-release-overview.md#verification-record)
- 2026-12-18 — The project owner requested P5-M13 to release `v5.4.0` with the P5-M12 work and to update the agentic-graph-rag pin. The public API is unchanged since `v5.3.0`. [Milestone plan](milestone-13-v5-4-release-overview.md)
- 2026-12-18 — The project owner asked to relax the oMLX and Ollama version qualification to the major version only. Later releases with the same major version as oMLX `0.8.5` or Ollama `0.40.3` now qualify. [P5-M12 follow-up](milestone-12-structured-output-overview.md#version-rule-follow-up)
- 2026-12-18 — Completed P5-M12. oMLX `0.8.5` with `Qwen4-35B-A3B-oQ6e-mtp` qualifies one-shot structured output. Ollama `0.40.3` and stock Qwen ACP still have no schema path. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-12-structured-output-overview.md#verification-record)
- 2026-12-18 — The project owner requested P5-M12 to find out structured output support on every connector and update the capabilities. [Milestone plan](milestone-12-structured-output-overview.md)
- 2026-12-17 — Completed P5-M11. v5.3.0 was published from commit `f4b4b9d` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-11-v5-3-release-overview.md#verification-record)
- 2026-12-17 — The project owner requested P5-M11 to release `v5.3.0` with the P5-M10 WebP input. The public API is unchanged since `v5.2.0`. [Milestone plan](milestone-11-v5-3-release-overview.md)
- 2026-12-17 — Completed P5-M10. Still WebP is qualified on both local Ollama digests, the reference Ollama profile, and Codex one-shot image input. Claude Code and Qwen Code stay without image transport. [Verification record](milestone-10-webp-input-overview.md#verification-record)
- 2026-12-17 — The project owner requested P5-M10 to find out WebP input support on every backend and update the capabilities. [Milestone plan](milestone-10-webp-input-overview.md)
- 2026-12-17 — Completed P5-M8. v5.2.0 was published from commit `dbc192d` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-08-v5-2-release-overview.md#verification-record)
- 2026-12-17 — The project owner asked to release `v5.2.0` with the P5-M9 PNG fix. P5-M8 resumes with a rebuilt candidate. [Milestone plan](milestone-08-v5-2-release-overview.md)
- 2026-12-17 — Completed P5-M9. PNG input is qualified on the `0ce5ff81…` Qwen digest on Ollama `0.40.3`, verified live on port 8186. [Verification record](milestone-09-ollama-png-digest-overview.md#verification-record)
- 2026-12-17 — The project owner reported that PNG photo jobs wait on the port 8186 endpoint, whose `0ce5ff81…` Qwen digest was qualified for JPEG only, and requested P5-M9 to check PNG on it. P5-M8 is paused until P5-M9 is complete. [Milestone plan](milestone-09-ollama-png-digest-overview.md)
- 2026-12-17 — The project owner requested P5-M8 to release `v5.2.0` with the P5-M7 requalification. The only API change since `v5.1.1` is the additive `SubmissionCondition::MentionNeedsVersionFrom`. [Milestone plan](milestone-08-v5-2-release-overview.md)
- 2026-12-17 — Completed P5-M7. Claude Code `2.1.351`, Codex `0.178.0` sessions, and Qwen Code `0.30.3` passed their live requalification. Version gates for these connectors now match from the qualified version within the same major version. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-07-connector-requalification-overview.md#verification-record)
- 2026-12-17 — The project owner requested P5-M7 to requalify the installed Claude Code `2.1.351`, Qwen Code `0.30.3`, and Codex `0.178.0` session capabilities. A qualification now covers later versions with the same major version, with the first qualified version as the floor. [Milestone plan](milestone-07-connector-requalification-overview.md)
- 2026-12-17 — Completed P5-M6. v5.1.1 was published from commit `93d2269` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-06-v5-1-1-release-overview.md#verification-record)
- 2026-12-17 — The project owner requested P5-M6 to release `v5.1.1` with the dependency update. No public API changed since `v5.1.0`. [Milestone plan](milestone-06-v5-1-1-release-overview.md)
- 2026-12-17 — Completed P5-M5. v5.1.0 was published from commit `251ea0d` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-05-v5-1-release-overview.md#verification-record)
- 2026-12-17 — Completed P5-M4. The project owner requested P5-M5 to release `v5.1.0` with the oMLX image input. The only API change since `v5.0.0` is the additive `Part::heif`. [Milestone plan](milestone-05-v5-1-release-overview.md)
- 2026-12-17 — The project owner requested P5-M4 to admit oMLX image input. Images qualify on oMLX 0.8.5 with `Qwen4-35B-A3B-oQ6e-mtp` listed as `vlm`, in PNG, JPEG, WebP, and AV1 HEIF. [Milestone plan](milestone-04-omlx-image-input-overview.md)
- 2026-12-17 — Completed P5-M3. The project owner approved publication, and v5.0.0 was published from commit `5e47cba` with a verified archive. Phase 5 stays open until the owner approves closing it. [Verification record](milestone-03-v5-release-overview.md#verification-record)
- 2026-12-17 — The project owner requested P5-M3 to release `v5.0.0`. The API changes since `v2.0.0` are additive. [Milestone plan](milestone-03-v5-release-overview.md)
- 2026-12-17 — Updated oMLX readiness to retain catalog and version observations when health stalls. Stream completion now requires a clean end to the HTTP response after `[DONE]`. [P5-M2 implementation review](../../milestone-02-omlx-connector-overview.md#implementation-review-follow-up)
- 2026-12-17 — Added a per-request oMLX thinking override and verified both settings on the reference model. [P5-M2 follow-up](../../milestone-02-omlx-connector-overview.md#per-request-thinking-follow-up)
- 2026-12-17 — Completed P5-M2 with qualified local oMLX text, discovery, and streaming. Recorded raw still-image results. Public image admission remains unqualified because the inference catalog does not identify the backing checkpoint. [Milestone evidence](../../milestone-02-omlx-connector-overview.md)
- 2026-12-17 — The P5-M2 plan review aligned text delivery with the existing operation API and added acceptance criteria for tools-off requests, model fallback, terminal reconciliation, and image admission. [Architecture](../../milestone-02-omlx-connector-architecture.md)
- 2026-12-17 — The project owner requested oMLX support in P5-M2 and specified port 8196 as the system default. [Milestone plan](../../milestone-02-omlx-connector-overview.md)
- 2026-12-17 — The project owner directed closure of P5-M1 after the local-only Ollama PNG and WebP additions. [Completion checklist](../../milestone-01-heif-image-input-overview.md#completion-checklist)
- 2026-12-17 — The project owner approved adding still WebP and PNG input to the local-only Ollama profile. Keep P5-M1 open for review. [Integration scope](../../milestone-01-heif-image-input-overview.md#local-ollama-png-and-webp)
- 2026-12-17 — The project owner requested a local Ollama WebP probe. Both lossy and lossless stills passed on the tested native chat route. [WebP results](milestone-01-heif-image-input-findings.md#local-ollama-webp-probe)
- 2026-12-17 — The project owner kept P5-M1 open and requested HEIF and HEIC verification on Codex, Claude Code, and Qwen Code after the Ollama report. [Second test round](../../milestone-01-heif-image-input-overview.md#second-test-round)
- 2026-12-16 — The project owner directed P5-M1 to stop after reporting the first Ollama test round and wait for review before making any runtime changes or starting further probes. [Review gate](../../milestone-01-heif-image-input-overview.md#owner-review-gate)
- 2026-12-16 — The project owner selected local Ollama as the only backend for the first native image test round. [Qualification sequence](../../milestone-01-heif-image-input-architecture.md#qualify-the-delivery-path)
- 2026-12-16 — The project owner directed P5-M1 to test native image support first and excluded conversion inside alt-ai. Record unsupported formats in the [milestone findings](milestone-01-heif-image-input-findings.md).
- 2026-12-16 — The project owner required an explicit decision before closing Phase 5. [Exit criteria](phase-5.md#exit-criteria)
