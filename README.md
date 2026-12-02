# alt-ai

alt-ai is a Rust package that manages communication between applications and AI endpoints.

See the [product scope](docs/product-scope.md) for the target platform and technical stack.

The built-in Ollama, Codex, and Claude Code connectors support one-shot text and streaming on a Tokio runtime with I/O and time enabled. Claude Code uses its existing login and runs with tools off. Codex also supports cached web search and opt-in read-only filesystem access. Qualified profiles also support Codex structured output, PNG input, retained sessions and compaction, and PNG input on the reference Ollama endpoint. See the [connector support matrix](docs/phase-1/evidence/README.md).

Run `cargo test` for offline tests. The [live Ollama](docs/phase-1/evidence/ollama.md#p1-m4-connector-verification) and [live Codex](docs/phase-1/evidence/codex.md#p1-m6-connector-qualification) tests are opt-in.

Start with the [user guide](docs/user-guide.md) for setup, examples, and security warnings. See the [troubleshooting guide](docs/troubleshooting-guide.md) for readiness checks and request failures, or browse the [documentation index](docs/README.md).

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
