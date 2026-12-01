# alt-ai

alt-ai is a Rust package that manages communication between applications and AI endpoints.

See the [product scope](docs/product-scope.md) for the target platform and technical stack.

The Rust scaffold provides caller-supplied profiles, including a custom Codex configuration and state directory, and async operation and session types. Run `cargo test` to exercise the contract with offline fixtures. This build reports `AdapterUnavailable` for provider requests. Ollama is the first production adapter in Phase 1.

See the [public contract](docs/architecture.md#public-contract) and [caller-supplied configuration](docs/architecture.md#caller-supplied-configuration).

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
