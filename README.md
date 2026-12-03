# alt-ai

alt-ai is a Rust package that manages communication between applications and AI endpoints.

See the [product scope](docs/product-scope.md) for the target platform and technical stack.

The built-in Ollama, Codex, Claude Code, and Qwen Code connectors support one-shot text and streaming on a Tokio runtime with I/O and time enabled. Claude Code uses its existing login and runs with tools off by default. An explicit opt-in lets Claude's managed policy choose the tools and hooks. Its live evidence is limited to Claude Code 2.1.334 under the reference host's managed policy, covering one `Read` call, streaming, and cancellation of a turn with no tool running. Turns that delegate to a subagent fail as tool violations. Codex also supports cached web search and opt-in read-only filesystem access. Qualified profiles also support Codex structured output, PNG input, retained sessions and compaction, and PNG input on the reference Ollama endpoint. An opt-in local Ollama profile supports acknowledged model warm-up and bounded non-streaming requests, including JPEG on the qualified server and model. See the [connector support matrix](docs/phase-1/evidence/README.md).

Qwen Code profiles require an empty `allowed_tools` set. Qwen applies its own tool policy. See the [Qwen Code tool warning](docs/user-guide.md#security-warnings).

For Claude Code, requests can set an explicit reasoning effort in `ProviderOptions::Claude`. See the [user guide](docs/user-guide.md#caveats) for an example.

Run `cargo test` for offline tests. The live suites are opt-in. See the [connector qualification records](docs/phase-1/evidence/README.md).

Create a `Client` and submit a `Request` with `Client::run`. The returned `Operation` exposes provisional events and the final `Outcome`.

The outcome reports library timings for admission, startup, streaming, reconciliation, and cleanup. Ollama terminal records can also supply provider timings. [Timing diagnostics](docs/troubleshooting-guide.md#timing-diagnostics).

Start with the [user guide](docs/user-guide.md) for setup, examples, and security warnings. See the [troubleshooting guide](docs/troubleshooting-guide.md) for readiness checks and request failures, or browse the [documentation index](docs/README.md). See the [API migration table](docs/user-guide.md#api-migration) for renamed types and methods.

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
