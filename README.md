# alt-ai

alt-ai is a Rust package that manages communication between applications and AI endpoints.

See the [product scope](docs/product-scope.md) for the target platform and technical stack.

The built-in connectors support native Ollama chat and Codex App Server one-shot text. Codex supports streaming, cancellation, cached web search, and opt-in read-only filesystem access. See the [Codex profile settings and qualification status](docs/phase-1/milestone-06-codex-app-server-overview.md). Claude Code and Qwen Code are pending live qualification in [P1-M5](docs/phase-1/milestone-05-cli-connectors-overview.md).

Run `cargo test` for offline tests. The [live Ollama](docs/phase-1/evidence/ollama.md#p1-m4-connector-verification) and [live Codex](docs/phase-1/evidence/codex.md#p1-m6-connector-qualification) tests are opt-in.

See the [public contract](docs/architecture.md#public-contract) and [caller-supplied configuration](docs/architecture.md#caller-supplied-configuration).

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
