# P5-M14 oMLX thinking overview

Status: Done

Make Qwen4 thinking opt-in through the oMLX connector. Callers enable it with the existing per-request option. See the [architecture plan](milestone-14-omlx-thinking-architecture.md).

## Completion checklist

- [x] Verify the public client sends `enable_thinking: false` by default and with explicit false, and sends true for explicit opt-in. [Loopback test](../../../../src/connector/omlx/tests.rs)
- [x] Verify the Qwen4 reference model yields a final answer in every case and emits reasoning progress only after opt-in. [Live test](../../../../tests/omlx_live.rs)
- [x] Document the new default and the [opt-in example](../../../user-guide.md#configure-omlx).
- [x] Pass the [standard Cargo gate](../../../contribution-guide.md#required-validation).

## Verification record

On 2026-12-21, formatting, Clippy with warnings denied, and the default test suite passed. The targeted live `reference_omlx_thinking_toggle` test passed on `Qwen4-35B-A3B-oQ6e-mtp`. It verified final text for all four settings and reasoning progress only with `Some(true)`. The live run did not record the serving version.
