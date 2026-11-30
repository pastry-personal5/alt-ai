# Product scope

Status: Active

Records product-wide decisions for `alt-ai`.

## Decided — ask before changing

- **Technical stack:** Rust with Cargo.
- **Target platform:** macOS 27.2.1 on the MacBook Pro (Mac17,7) with an Apple M5 Max chip (arm64).
- **Package version target:** [Phase 1](phase-1/phase-1.md) targets `alt-ai` version `1.0.0`.
- **1.0.0 connectors:** Qwen Code, Claude Code, and Codex through their CLIs, and Ollama through its HTTP API. LM Studio is deferred.
- **1.0.0 rate limits:** Surface rate-limit failures to callers. The connector ignores provider retry delays and leaves retry scheduling to the caller.
- **1.0.0 performance metrics:** Measure and log connector operation timings, observed waits, and outcomes across the supported CLI and HTTP connectors. See [performance metrics and delay logging](research/connector-operational-research.md#performance-metrics-and-delay-logging).
- **CLI connector compatibility:** Target the Qwen Code, Claude Code, and Codex installations on the reference system. Cover each installed CLI's current major version and later releases. See the [reference versions and verification scope](research/connector-compatibility-research.md#reference-system-and-scope).
- **License:** [Apache-2.0](../LICENSE) for all project code.
