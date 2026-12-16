# alt-ai

**One Rust API for every AI endpoint your application talks to.**

![Your Rust app talks to alt-ai's one Client, which reaches Ollama over HTTP and Codex, Claude Code, and Qwen Code through their CLIs.](docs/images/alt-ai-overview.svg)

Ollama, Codex, Claude Code, and Qwen Code each speak a different protocol, fail in different ways, and can leave processes behind. alt-ai puts them behind one async `Client`. Submit a request, stream the text, cancel when your user presses stop, and get a typed final outcome you can trust.

```rust
let operation = client.run(profile, Request::text("Name one advantage of Rust.")).await?;
let outcome = operation.result().await;
println!("{}", outcome.text);
```

## Why alt-ai

- **Switch providers without rewriting.** Use local Ollama over HTTP, or Codex, Claude Code, and Qwen Code through their own CLIs and logins. All of them use the same `Client::run` and return the same `Outcome`.
- **Streams you can trust.** Text arrives live, and the final status tells you whether it completed, was cancelled, or is uncertain. A partial answer never passes as a whole one.
- **Cancellation that finishes the job.** `operation.cancel()` stops the turn, waits for the provider's answer, and cleans up the processes alt-ai started.
- **Safe defaults.** Tools stay off until you opt in. CLIs get no secrets from alt-ai, Ollama credentials go only to loopback, and every request has size and time limits.
- **Timings included.** Every outcome reports how long each stage took, along with typed diagnostics.
- **More than text, where proven.** Qualified profiles can use JSON Schema, image input, retained Codex and Qwen ACP sessions, Codex compaction, and Codex web search. The [support matrix](docs/phase-1/evidence/README.md#optional-capability-evidence) gives the tested scopes, including combined PNG and schema output on Codex 0.178.0 and JPEG recognition with local Ollama.
- **Live-tested.** Every listed capability was tested against real installations. See the [support matrix](docs/phase-1/evidence/README.md).
- **Pick a model at run time.** `Client::list_models` lists a profile's models and their reasoning levels, so your app can let users choose. Set `Request::model` for one turn or `SessionOptions::model` for a retained session. Optional features require evidence for the selected model. See the [user guide](docs/user-guide.md#list-and-choose-models).

- **Know before you send.** `Profile::access` shows what a profile lets its backend reach without starting it, and `Client::capabilities` says whether a request shape can run on the selected model. Neither sends user content. See the [user guide](docs/user-guide.md#inspect-before-sending).

## How it works

![Layers from top to bottom: your application, Client, Runtime, Connectors for Ollama, Codex, Claude, and Qwen, Transport, and the real endpoints.](docs/images/alt-ai-architecture.svg)

Your app talks only to the `Client`. The runtime handles admission, limits, streaming events, cancellation, and the final outcome for every provider. Each connector translates to its provider's protocol, and the shared transport keeps HTTP, processes, and pipes bounded and cleaned up. See the [architecture](docs/architecture.md) for details.

## Get started

Download the crate from the [v2.0.0 GitHub release](https://github.com/pastry-personal5/alt-ai/releases/tag/v2.0.0) or use a checkout as a Cargo path dependency. Follow the [user guide](docs/user-guide.md) for your first request, streaming, cancellation, and connector setup. The reference platform is macOS on Apple silicon. See the [product scope](docs/product-scope.md) and [v2.0.0 release notes](docs/releases/v2.0.0.md).

| Need | Read |
|---|---|
| Setup, examples, and security warnings | [User guide](docs/user-guide.md) |
| Tested connector versions and capabilities | [Support matrix](docs/phase-1/evidence/README.md) |
| Readiness, failures, and timing diagnostics | [Troubleshooting guide](docs/troubleshooting-guide.md) |
| Upgrading from an earlier API | [API migration](docs/user-guide.md#api-migration) |
| Everything else | [Documentation index](docs/README.md) |

## Contributing

See [AGENTS.md](AGENTS.md) and the [contribution guide](docs/contribution-guide.md).

## License

[Apache-2.0](LICENSE).
