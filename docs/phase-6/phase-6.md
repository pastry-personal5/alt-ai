# Phase 6 — Request controls and application readiness

Status: Active

Phase 6 adds per-request controls across backends and prepares connectors for the applications that use them. P6-M1 shipped in `6.1.0`, and P6-M2 in `6.2.0`. P6-M3 and P6-M4 shipped together in [v6.4.0](../releases/v6.4.0.md). The P6-M5 file prompt shipped in [v6.5.0](../releases/v6.5.0.md), and its realtime work remains open. The phase stays open.

## Exit criteria

- Applications can select a model's supported reasoning settings per request, including Off where supported.
- Applications can move local Ollama caption and script requests to oMLX with their temperature, output limit, warm-up, and error reporting intact.
- Applications can stream microphone audio to an oMLX speech model and receive its text during the session.
- Applications can upload a WAV to oMLX and receive provisional text during transcription and a final outcome after it ends.
- Complete the approved milestones and meet the defined exit criteria under the [definition of done](../development-process.md#definition-of-done).
- Keep Phase 6 `Active` when P6-M1 and P6-M2 are both done. Finishing every listed milestone doesn't close the phase.
- Obtain explicit project owner approval to close Phase 6 and record that decision in the [Phase 6 changelog](changelog.md) before marking the phase `Done` here or in the [roadmap](../roadmap.md).

## Milestones

### P6-M1 Explicit reasoning effort

Status: Done

Expose per-request reasoning controls across backends. See the [overview](milestone-01-reasoning-effort-overview.md) and [architecture](milestone-01-reasoning-effort-architecture.md).

### P6-M2 oMLX application readiness

Status: Done

Prepare the oMLX connector for applications moving from local Ollama. The [owner decisions](milestone-02-omlx-app-readiness-overview.md#owner-decisions) are recorded, and the live cold-load test is exempted. See the [overview](milestone-02-omlx-app-readiness-overview.md), [architecture](milestone-02-omlx-app-readiness-architecture.md), and [execution plan](milestone-02-omlx-app-readiness-execution-plan.md).

### P6-M3 oMLX live transcription

Status: Done

Stream microphone audio to oMLX and receive text while the person is speaking. See the [overview](milestone-03-omlx-live-transcription-overview.md), [architecture](milestone-03-omlx-live-transcription-architecture.md), and [execution plan](milestone-03-omlx-live-transcription-execution-plan.md).

### P6-M4 oMLX file transcription

Status: Done

Transcribe a complete WAV through oMLX and stream the resulting text. See the [overview](milestone-04-omlx-file-transcription-overview.md) and [architecture](milestone-04-omlx-file-transcription-architecture.md).

### P6-M5 Transcription context

Status: Active

Pass vocabulary hints to the oMLX file route and design session-wide hints for realtime. See the [overview](milestone-05-transcription-context-overview.md) and [architecture](milestone-05-transcription-context-architecture.md).
