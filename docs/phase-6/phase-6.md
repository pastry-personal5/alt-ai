# Phase 6 — Request controls and application readiness

Status: Active

Phase 6 adds per-request controls across backends and prepares connectors for the applications that use them. P6-M1 shipped in `6.1.0`, and P6-M2 targets `6.2.0`. The phase stays open for further milestones after P6-M2.

## Exit criteria

- Applications can select a model's supported reasoning settings per request, including Off where supported.
- Applications can move local Ollama caption and script requests to oMLX with their temperature, output limit, warm-up, and error reporting intact.
- Complete the approved milestones and meet the defined exit criteria under the [definition of done](../development-process.md#definition-of-done).
- Keep Phase 6 `Active` when P6-M1 and P6-M2 are both done. Finishing every listed milestone doesn't close the phase.
- Obtain explicit project owner approval to close Phase 6 and record that decision in the [Phase 6 changelog](changelog.md) before marking the phase `Done` here or in the [roadmap](../roadmap.md).

## Milestones

### P6-M1 Explicit reasoning effort

Status: Done

Expose per-request reasoning controls across backends. See the [overview](milestone-01-reasoning-effort-overview.md) and [architecture](milestone-01-reasoning-effort-architecture.md).

### P6-M2 oMLX application readiness

Status: Active

Prepare the oMLX connector for applications moving from local Ollama. The [owner decisions](milestone-02-omlx-app-readiness-overview.md#owner-decisions) are recorded, and the live cold-load test is exempted. The milestone was reopened for review fixes. See the [overview](milestone-02-omlx-app-readiness-overview.md), [architecture](milestone-02-omlx-app-readiness-architecture.md), and [execution plan](milestone-02-omlx-app-readiness-execution-plan.md).
