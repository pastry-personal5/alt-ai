# Product scope

Status: Active

Records product-wide decisions for `alt-ai`.

## Decided — ask before changing

- **Technical stack:** Rust with Cargo.
- **Target platform:** macOS 27.2.1 on the MacBook Pro (Mac17,7) with an Apple M5 Max chip (arm64).
- **Package version target:** [Phase 1](phase-1/phase-1.md) targets `alt-ai` version `1.0.0`.
- **1.0.0 connectors:** Qwen Code, Claude Code, and Codex through their CLIs, and Ollama through its API over plain HTTP. Ollama credentials are sent only to literal loopback IPs. HTTPS Ollama endpoints are deferred until after 1.0.0, and LM Studio is also deferred.
- **1.0.0 Ollama target model:** `qwen3.6:35b-a3b` is the reference model for Ollama connector testing and capability evidence.
- **Built-in Ollama connector:** Supports one-shot text and streaming over native HTTP chat. Call `Connector::check` to check server and model readiness without running inference. Call `run_once` with caller-owned history, then use `Operation::events`, `result`, or `cancel`. Cancellation closes the local exchange and can leave the provider outcome uncertain. If the result text limit is exceeded, the outcome retains the text collected up to that point.
- **Runtime and connector availability:** Use a Tokio runtime with I/O and time enabled. Authenticated endpoints require a literal loopback IP and a resolver supplied to `Connector::with_credentials`. Qwen Code and Claude Code profiles currently return `AdapterUnavailable`. Codex App Server is registered for one-shot text.
- **1.0.0 API:** Provide common async one-shot text and streaming with typed provider options, bounded provisional streams, and result provenance. Support structured output, native session continuation, and image input where verified. Offer compaction where completion can be confirmed. Callers own message history, and CLI tool permissions use connector profiles. Request validation is internal, with a public request preview deferred.
- **1.0.0 configuration:** Accept caller-supplied connector profiles with typed provider settings, including a selectable Codex configuration and state directory. See [caller-supplied configuration](architecture.md#caller-supplied-configuration).
- **Downstream adoption:** Design the public API for future consumers. Treat GU and BU as legacy integrations. Switch GU in one cutover after its existing connector workflows reach parity, then migrate BU's Ollama transport and image input. BU retains its caption prompts and application logic.
- **1.0.0 rate limits:** Surface rate-limit failures to callers. The connector ignores provider retry delays and leaves retry scheduling to the caller.
- **1.0.0 performance metrics:** Measure and log connector operation timings, observed waits, and outcomes across the supported CLI and HTTP connectors. See [performance metrics and delay logging](research/connector-operational-research.md#performance-metrics-and-delay-logging).
- **CLI connector compatibility:** Target the Qwen Code, Claude Code, and Codex installations on the reference system. Cover each installed CLI's current major version and later releases. See the [reference versions and verification scope](research/connector-compatibility-research.md#reference-system-and-scope).
- **1.0.0 CLI credentials:** Qwen, Claude, and Codex each use their own login or configuration. `alt-ai` passes them no secrets. It rejects CLI profiles that set `credential` or put the corresponding blocked key variables in `environment`.
- **1.0.0 Qwen and Claude tools:** Profiles allow tools by exact CLI name, covering file reads, web, edits, and commands. Each tool stays off until live tests prove its limits on that CLI. That proof also covers later releases with the same major version. Commands get no network access. **Exception:** an app can opt a Qwen profile into commands without the network and login limits. The profile's other tool limits can't contain those commands. See the [security boundaries](architecture.md#execution-and-data-boundaries).
- **1.0.0 Codex process and tools:** Use a small warm pool, with one turn at a time in each process. Profiles can allow built-in web search. They can also opt in to read-only filesystem access, including MCP resources, for the workspace and any existing folders they list by their full paths, including the home folder and `/`. This can expose login files and other private data. Each tool stays off until a live test proves its limits. That proof also covers later releases with the same major version. Hooks are always off, and remote control must be `disabled`. See the [P1-M6 decisions](phase-1/milestone-06-codex-app-server-architecture.md#decisions).
- **License:** [Apache-2.0](../LICENSE) for all project code.
