# Product scope

Status: Active

Records product-wide decisions for `alt-ai`. See the [connector support matrix](phase-1/evidence/README.md) for current availability and qualification.

## Decided — ask before changing

- **Technical stack:** Rust with Cargo.
- **Target platform:** macOS 27.2.1 on the MacBook Pro (Mac17,7) with an Apple M5 Max chip (arm64).
- **Package version target:** [Phase 1](phase-1/phase-1.md) targets `alt-ai` version `1.0.0`.
- **1.0.0 connectors:** Qwen Code, Claude Code, and Codex through their CLIs, and Ollama through its API over plain HTTP. Ollama credentials are sent only to literal loopback IPs. HTTPS Ollama endpoints are deferred until after 1.0.0, and LM Studio is also deferred.
- **1.0.0 Ollama target model:** `qwen3.6:35b-a3b` is the reference model for Ollama connector testing and capability evidence.
- **1.0.0 API:** Provide common async one-shot text and streaming with typed provider options, bounded provisional streams, and result provenance. Support structured output, native session continuation, and image input where verified. Offer compaction where completion can be confirmed. Callers own message history, and alt-ai-managed CLI tool permissions use connector profiles. Request validation is internal, with a public request preview deferred.
- **1.0.0 native sessions:** Qualify retained sessions where a new provider process can reload them. In-memory handles are bound to their originating client and its clones. See the [P1-M7 session contract](phase-1/milestone-07-native-sessions-architecture.md#decisions-before-session-implementation).
- **1.0.0 configuration:** Accept caller-supplied connector profiles with typed connector settings, including a selectable Codex configuration and state directory. See [caller-supplied configuration](architecture.md#caller-supplied-configuration).
- **Downstream adoption:** Design the public API for future consumers. Treat GU and BU as legacy integrations. Switch GU in one cutover after its existing connector workflows reach parity, then migrate BU's Ollama transport and image input. BU retains its caption prompts and application logic.
- **1.0.0 rate limits:** Surface rate-limit failures to callers. The connector ignores provider retry delays and leaves retry scheduling to the caller.
- **1.0.0 performance metrics:** Measure and log connector operation timings, observed waits, and outcomes across the supported CLI and HTTP connectors. See [performance metrics and delay logging](research/connector-operational-research.md#performance-metrics-and-delay-logging).
- **CLI connector compatibility:** Target the Qwen Code, Claude Code, and Codex installations on the reference system. Cover each installed CLI's current major version and later releases. See the [support matrix and linked probe records](phase-1/evidence/README.md) for tested versions.
- **1.0.0 CLI credentials:** Qwen, Claude, and Codex each use their own login or configuration. `alt-ai` passes them no secrets. It rejects CLI profiles that set `credential` or put the corresponding blocked key variables in `environment`.
- **1.0.0 Qwen Code:** Use stock ACP with Qwen Code’s default approval mode and built-in tool policy. Qwen profiles require an empty alt-ai `allowed_tools` set. The connector launches safe mode, supplies no MCP servers, and declines client-side permissions. See the [launch policy](phase-1/milestone-11-qwen-acp-text-architecture.md#launch-and-tool-policy) and [user guide warning](user-guide.md#security-warnings).
- **1.0.0 Claude Code:** Use the installed CLI and its existing login for one-shot and streaming text. Profiles require an empty alt-ai `allowed_tools` set. Tools are off by default. `ClaudeConfig::managed_tools` delegates tools and hooks to Claude's managed policy only; user, project, and MCP sources stay suppressed. A separate `prompt_commands` opt-in, which requires `managed_tools`, allows `@` mentions and slash commands. [P1-M12 disposition](phase-1/milestone-12-cli-tool-qualification-overview.md) · [P1-M14 plan](phase-1/milestone-14-claude-managed-tools-overview.md).
- **1.0.0 Codex process and tools:** Use a small warm pool, with one turn at a time in each process. Profiles can allow built-in web search. They can also opt in to read-only filesystem access, including MCP resources, for the workspace and any existing folders they list by their full paths, including the home folder and `/`. This can expose login files and other private data. Each tool stays off until a live test proves its limits. That proof also covers later releases with the same major version. Hooks are always off, and remote control must be `disabled`. See the [P1-M6 decisions](phase-1/milestone-06-codex-app-server-architecture.md#decisions).
- **License:** [Apache-2.0](../LICENSE) for all project code.
