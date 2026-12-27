# alt-ai

**An async Rust API for Ollama, oMLX, Codex, Claude Code, and Qwen Code.**

![Your Rust app talks to alt-ai's one Client, which reaches Ollama over HTTP and Codex, Claude Code, and Qwen Code through their CLIs.](docs/images/alt-ai-overview.svg)

Use the same `Client` to submit requests, stream text, request cancellation, and inspect the final outcome across providers.

```rust
let operation = client.run(profile, Request::text("Name one advantage of Rust.")).await?;
let outcome = operation.result().await;
if outcome.status == alt_ai::FinalStatus::Completed {
    println!("{}", outcome.text);
}
```

## Why alt-ai

- **Streaming and final results.** Stream provisional text where supported. Check the final status before using an answer. For example, local Ollama can return partial text with `FinalStatus::Incomplete` when it reaches the prediction limit.
- **Cancellation.** `operation.cancel()` requests a stop and waits for reconciliation. The outcome can remain `Uncertain` if the provider gives no conclusive result.
- **Profile controls.** Requests have size and time limits. Ollama and oMLX credentials go only to literal loopback IPs. Tool access depends on the connector and profile, and stock Qwen ACP applies its own tool policy. See the [security warnings](docs/user-guide.md#security-warnings).
- **More than text, where proven.** Qualified profiles can use JSON Schema (Claude Code, Codex, Qwen headless, and oMLX), image input, retained Codex and Qwen ACP sessions, Codex compaction, and Codex web search. The [support matrix](docs/phase-1/evidence/README.md#optional-capability-evidence) gives the tested scopes, including PNG or still WebP and combined PNG and schema output on Codex 0.178.0, JPEG, PNG, and still WebP with local Ollama, PNG and still WebP on the reference Ollama profile, and PNG, JPEG, WebP, and AV1 HEIF with oMLX.
- **File transcription.** Submit a complete WAV to oMLX and read provisional text as the model decodes it. Supply an optional prompt with expected names and spellings on `Qwen3-ASR-1.7B-bf16`. [WAV example](docs/user-guide.md#transcribe-a-wav-with-omlx)
- **Live transcription.** Stream microphone audio to oMLX and read provisional text while the person is speaking. Check the final outcome for completion even if the event stream ends early. [Live transcription and byte limits](docs/user-guide.md#transcribe-live-audio-with-omlx)
- **Set reasoning effort per request.** Choose the model's supported levels and explicitly disable thinking where supported. [Reasoning controls](docs/user-guide.md#set-reasoning-effort)
- **Pick a model at run time.** Use `Client::list_models` to build a model picker where the connector supports discovery. See the [user guide](docs/user-guide.md#list-and-choose-models).
- **Know before you send.** `Profile::access` shows what a profile lets its backend reach without starting it, and `Client::capabilities` reports support for a request shape under the selected model and profile. Neither sends user content. See the [user guide](docs/user-guide.md#inspect-before-sending).

## How it works

![Layers from top to bottom: your application, Client, Runtime, Connectors for Ollama, Codex, Claude, and Qwen, Transport, and the real endpoints.](docs/images/alt-ai-architecture.svg)

Your app talks only to the `Client`. The runtime handles admission, limits, streaming events, cancellation, and the final outcome for every provider. Each connector translates to its provider's protocol, and the shared transport keeps HTTP, processes, and pipes bounded and cleaned up. See the [architecture](docs/architecture.md) for details.

## Get started

Use this checkout as a Cargo path dependency or install the packaged release below. The reference platform is macOS on Apple silicon. Follow the [user guide](docs/user-guide.md) for your first request, streaming, cancellation, and connector setup. The oMLX profile provides local model discovery, streaming text, and per-request opt-in for thinking. [oMLX setup](docs/user-guide.md#configure-omlx)

| Need | Read |
|---|---|
| Setup, examples, and security warnings | [User guide](docs/user-guide.md) |
| Tested connector versions and capabilities | [Support matrix](docs/phase-1/evidence/README.md) |
| Readiness, failures, and timing diagnostics | [Troubleshooting guide](docs/troubleshooting-guide.md) |
| Upgrading from an earlier API | [API migration](docs/user-guide.md#api-migration) |
| Everything else | [Documentation index](docs/README.md) |

## Releases

Download the crate from the [v6.4.0 GitHub release](https://github.com/pastry-personal5/alt-ai/releases/tag/v6.4.0). See the [v6.4.0 release notes](docs/releases/v6.4.0.md) for live and file transcription with oMLX and installation.

## Contributing

See [AGENTS.md](AGENTS.md) and the [contribution guide](docs/contribution-guide.md).

## License

[Apache-2.0](LICENSE).
