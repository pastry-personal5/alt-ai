# alt-ai

alt-ai is a Rust package that manages communication between applications and AI endpoints.

See the [product scope](docs/product-scope.md) for the target platform and technical stack.

The built-in Ollama connector supports one-shot text and streaming over native HTTP chat. Call `Connector::check` to check server and model readiness without running inference. Call `run_once` with a caller-owned history, then use `Operation::events`, `result`, or `cancel`. Cancellation closes the local exchange and can leave the provider outcome uncertain. If the result text limit is exceeded, the outcome retains the text collected up to that point.

Use a Tokio runtime with I/O and time enabled. Authenticated endpoints require a literal loopback IP and a resolver supplied to `Connector::with_credentials`. Qwen Code, Claude Code, and Codex profiles currently return `AdapterUnavailable`.

Run `cargo test` for offline tests. The [live Ollama test](docs/phase-1/evidence/ollama.md#p1-m4-connector-verification) is opt-in.

See the [public contract](docs/architecture.md#public-contract) and [caller-supplied configuration](docs/architecture.md#caller-supplied-configuration).

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
