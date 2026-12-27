# User guide

Status: Active

Configure alt-ai in a Rust application, submit a text request, and handle streaming, completion, and cancellation. Review the security warnings before connecting a provider or enabling tools.

## Choose a connector

| Connector | Available in this checkout |
|---|---|
| [oMLX](#configure-omlx) | Loopback model discovery and text, with caller-managed history and provisional events. One still image on the qualified model. |
| Ollama chat | One-shot text and streaming over HTTP. Pass conversation history as ordered system, user, and assistant messages. |
| Ollama local-only | Non-streaming generation and model warm-up on a cloud-disabled loopback server. See [local Ollama setup](#local-ollama-warm-up-and-image-input). |
| Codex | App Server with one-shot text and streaming. Use user-role text messages. Cached web search and read-only filesystem access are opt-in. |
| Claude Code | Print mode with one-shot text, streaming, and cancellation that Claude confirms through its interrupt result. Use user-role text messages and keep `allowed_tools` empty. |
| Qwen Code ACP | One-shot text, streaming, and cancellation. Use user-role text messages and an empty alt-ai `allowed_tools` set. Qwen Code applies its own tool permissions. |
| Qwen Code headless | Isolated one-shot text or schema output on the pinned literal build. See [Qwen setup](#configure-qwen-code). |

See the [support matrix](phase-1/evidence/README.md) for qualification and tested versions and the [product scope](product-scope.md) for the reference platform.

## Set reasoning effort

Set `reasoning_effort` on the options for your connector and assign the options to `Request::options`. `Off` asks the selected model to disable thinking. Omit the setting to use the connector's default.

| Backend | How to select effort |
|---|---|
| Codex | Set `CodexOptions::reasoning_effort` to `Off`, `Minimal`, `Low`, `Medium`, `High`, `ExtraHigh`, or `Max`, as advertised by `list_models`. Off sends `none` to App Server. [Codex App Server](https://learn.chatgpt.com/docs/app-server) |
| Claude Code | Set `ClaudeOptions::reasoning_effort` to the model's advertised `Low`, `Medium`, `High`, `ExtraHigh`, or `Max`. `Off` uses Claude Code's extended-thinking switch. Always-thinking models and some third-party routes can still think. [Claude Code thinking controls](https://code.claude.com/docs/en/model-config#extended-thinking) |
| Qwen Code ACP and headless | Set `QwenOptions::reasoning_effort` to `Off` or a level supported by the selected model. ACP requires a CLI that supports the `reasoning_effort` session option and checks the returned selection. Headless requires the `0.28.4-alt-ai-literal.2` build for explicit effort. Qwen Code maps the setting through the configured provider. Its OpenAI Responses adapter can defer to the endpoint's default when Qwen thinking is off. [Qwen model providers](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/) |
| Ollama chat and local-only | Set `OllamaOptions::reasoning_effort` or `OllamaLocalOptions::reasoning_effort` to `Off`, `On`, or an exact model level such as `OllamaReasoningEffort::Level("medium".into())`. Explicit settings require a corresponding value in `/api/show` thinking metadata. This avoids fallback to a default or to the lowest level on models such as GPT-OSS. The legacy `think` field applies when effort is omitted. [Ollama thinking controls](https://docs.ollama.com/capabilities/thinking) |
| oMLX | For Qwen4, set `OmlxOptions::reasoning_effort` to `Off`, `Low`, `High`, or `ExtraHigh`. Off overrides the thinking toggle and a positive level opts in when the toggle is omitted. An explicitly false toggle disables thinking. For models that expose a boolean switch, use `enable_thinking`. [Qwen4 thinking controls](https://github.com/jundot/omlx/issues/6038) |

```rust
use alt_ai::{CodexOptions, ProviderOptions, ReasoningEffort, Request};

let mut options = CodexOptions::default();
options.reasoning_effort = Some(ReasoningEffort::Off);
let mut request = Request::text("Summarize this in one sentence.");
request.options = ProviderOptions::Codex(options);
```

## Relax one-shot qualification

By default, optional capability requests require scoped evidence. To allow an application to attempt implemented one-shot image or schema request paths on Codex, Claude Code, Ollama, or oMLX when exact qualification is missing, create the client with `Client::new().allow_unqualified_one_shot()` or call the method on a credentialed client. `CapabilityReport::support` returns `Support::AllowedUnqualified` for an admitted shape without verified evidence. The model must be available, local image paths require a vision declaration, and the connector still validates requests and completed replies. Native sessions and tool policies continue using their existing qualification rules. The provider-specific qualification descriptions below refer to strict clients. [Policy](archive/phases/phase-5/milestone-16-relaxed-one-shot-overview.md)

## Configure oMLX

Start your oMLX server and make a chat model visible in its catalog. Use `ConnectorConfig::Omlx(OmlxConfig::default())` for `http://127.0.0.1:8196`, or set `OmlxConfig::endpoint` to another plain HTTP literal loopback origin. If authentication is enabled, supply a non-secret `CredentialRef` in the profile and create the client with `Client::with_credentials` and your application's resolver.

Use `Client::list_models` to discover model IDs, then set `Profile::model` or override the selection with `Request::model`. Submit text with `Client::run` using the default provider options. Supply ordered system, user, and assistant messages for your own history. Await `result()` for final text or also consume `events()` for provisional deltas. The connector confirms completion or a token-limited result after the HTTP response ends cleanly.

alt-ai explicitly requests that oMLX turn thinking off by default. With `Qwen4-35B-A3B-oQ6e-mtp`, set `enable_thinking = Some(true)` to opt in for one request. The selected model's chat template controls support. When oMLX streams reasoning, alt-ai reports it as `Event::Progress` and delivers the answer as text.

Use `OmlxReasoningEffort::Off` to override a Qwen4 preset's effort. See [reasoning effort](#set-reasoning-effort) for the available levels.

```rust
use alt_ai::{OmlxOptions, ProviderOptions, Request};

let mut options = OmlxOptions::default();
options.enable_thinking = Some(true);
let request = Request {
    options: ProviderOptions::Omlx(options),
    ..Request::text("What is 17 times 19?")
};
```

Set `OmlxOptions::temperature` and `OmlxOptions::max_tokens` to override the server's settings for one request. Invalid values return `Error::InvalidRequest`. Reaching `max_tokens` returns `FinalStatus::Incomplete` with the partial text. With thinking on, reasoning can use up the limit before any answer text arrives.

`OmlxOptions` also takes these settings. An unset field keeps the server's value.

| Field | Accepted values |
|---|---|
| `top_p` | Above 0, up to 1 |
| `top_k` | Any `u32`; 0 turns it off |
| `min_p` | 0 to 1 |
| `repetition_penalty` | Finite, above 0; 1.0 turns it off |
| `presence_penalty`, `frequency_penalty` | Any finite value |
| `seed` | Any `u64`. Best effort: the same seed can still give different text. |
| `thinking_budget` | Maximum reasoning tokens. Sent only when the request turns thinking on. The model may continue its working in the answer, so also set `max_tokens` if length matters. |
| `stop` | Nonempty strings that end the reply. The reply completes normally and leaves the matched string out. |

If the server has `force_sampling` on, it ignores the requested `temperature`, `top_p`, and `top_k`, and alt-ai can't detect that.

To load a model before the first prompt, send a warm-up:

```rust
use alt_ai::{ProviderOptions, Request};

let request = Request {
    options: ProviderOptions::OmlxWarmup,
    ..Request::default()
};
```

The operation completes when the server confirms the load. `Limits::no_progress`, 90 seconds by default, bounds the wait, so raise it for a slower load. Use the model's own ID, because the load route rejects aliases. If `Client::list_models` shows an alias in place of that ID, the model can't be warmed up. An ID that contains `/` can't be loaded either. The load route needs the server's API key even if the server allows inference without one. Cancelling leaves the outcome `Uncertain`, and the server may finish loading. Context length, pinning, and idle unloading are server settings.

Health, version, model-list, and load replies have a fixed 1 MiB limit. `Limits::wire_bytes` bounds incoming chat and live transcription streams. Chat requests count stop strings toward `Limits::request_bytes` along with message content and any schema. Warm-up rejects the exact model IDs `.` and `..` because they change the load URL.

The public connector qualifies text on oMLX 0.8.5 and later `0.x` releases. It checks the serving version and selected model and disables tool use before sending chat. Image input is qualified from oMLX 0.8.5 within the same major version, with `Qwen4-35B-A3B-oQ6e-mtp` listed as `vlm`. Send one user message with a text part followed by one image built with `Part::png`, `Part::jpeg`, `Part::webp`, or `Part::heif`. `Part::heif` accepts only AV1 files with the `avif` brand; HEVC HEIC is rejected. Other models, versions, and layouts return `Error::CapabilityUnavailable`. One-shot `OutputMode::JsonSchema` is qualified on the same version and model, text only. The server constrains the reply to the schema, and alt-ai still validates it into `Outcome::structured`. A schema with an image returns `Error::CapabilityCombinationUnavailable`. A cancelled HTTP exchange can leave the provider outcome uncertain. [oMLX evidence and opt-in command](phase-1/evidence/README.md#omlx-reference-verification)

## Transcribe a WAV with oMLX

Use oMLX 0.8.9 or a later `0.x` release with a catalog entry of type `audio_stt`. The reference model is `Qwen3-ASR-1.7B-bf16`. Pass the complete WAV in memory. The client checks RIFF/WAVE lengths, chunk boundaries and padding, a format chunk of at least 16 bytes and a data chunk. The server decodes the samples.

```rust,no_run
use alt_ai::{Client, Error, Event, FileTranscriptionOptions, Outcome, Profile};

async fn transcribe_file(client: &Client, profile: Profile, wav: Vec<u8>) -> Result<Outcome, Error> {
    let mut options = FileTranscriptionOptions::default();
    options.model = Some("Qwen3-ASR-1.7B-bf16".into());
    options.prompt = Some("Football commentary for Arsenal vs. Liverpool. Expected names include Bukayo Saka and Dominik Szoboszlai.".into());
    let operation = client.transcribe_file(profile, wav, options).await?;
    let mut events = operation.events().unwrap();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            print!("{delta}");
        }
    }
    Ok(operation.result().await)
}
```

Omit the model to use the profile default. Set `language` to a code such as `en` or omit it for detection. Files wait for a slot under `queue_wait`. The default 4 MiB request budget includes multipart framing, so allow room for metadata. Upload and model load count toward `no_progress`. The server can delay headers until the first token. The response counts toward `wire_bytes` and the final event repeats the transcript within `record_bytes`.

Omit `prompt` when there are no vocabulary hints. Prompted file transcription is qualified with `Qwen3-ASR-1.7B-bf16`. A short, recording-specific prompt can help with names and acronyms, and its UTF-8 bytes count toward `request_bytes`. An unqualified speech model yields `Diagnostic::CapabilityUnverified` before upload. The model can still mishear a name or insert a listed name it did not hear. [Transcription prompt research](research/transcription-context.md)

Read the final outcome even after event overflow. A clean finish confirms that the deltas match the final text. The server supplies neither model attribution nor a truncation indicator. The reference model invented speech on silent WAVs. Verify accuracy before relying on the transcript. Cancellation closes the connection and an ongoing decode can continue on the server.

## Transcribe live audio with oMLX

`Client::transcribe_live` turns microphone audio into text while the person is speaking. It needs oMLX 0.8.9 or a later `0.x` release and a speech model. It's qualified with `Qwen3-ASR-1.7B-bf16`.

Vocabulary prompts are available on the file route. The oMLX 0.8.9 live route has no prompt field. [Realtime prompt design](phase-6/milestone-05-transcription-context-architecture.md#realtime-transcription)

Your application records the audio and converts it to 16 kHz mono 16-bit samples.

```rust,no_run
use alt_ai::{Client, Error, Event, LiveTranscriptionOptions, Outcome, Profile};
use std::time::Duration;
use tokio::sync::mpsc;

async fn transcribe(
    client: &Client,
    mut profile: Profile,
    mut microphone: mpsc::Receiver<Vec<i16>>,
) -> Result<Outcome, Error> {
    // The defaults stop a session after 5 minutes.
    profile.limits.wall_time.default = Duration::from_secs(4 * 3600);
    profile.limits.wall_time.ceiling = Duration::from_secs(4 * 3600);
    profile.limits.no_progress = Duration::from_secs(300);

    let (audio, operation) = client
        .transcribe_live(profile, LiveTranscriptionOptions::default())
        .await?;
    let mut events = operation.events().expect("first claim");
    let recorder = async {
        while let Some(samples) = microphone.recv().await {
            audio.send(samples).await?;
        }
        audio.finish();
        Ok::<(), Error>(())
    };
    let reader = async {
        while let Some(event) = events.recv().await {
            match event {
                Event::Progress => println!("ready, start speaking"),
                Event::Text(text) => print!("{text}"),
                _ => {}
            }
        }
    };
    // The server can reject the session before the microphone starts.
    let recording = async {
        tokio::select! {
            outcome = operation.result() => Ok(outcome),
            sent = recorder => match sent {
                Ok(()) | Err(Error::AudioInputClosed) => Ok(operation.result().await),
                Err(error) => Err(error),
            },
        }
    };
    let ((), result) = tokio::join!(reader, recording);
    result
}
```

Check `Outcome::status` before you treat the text as complete. If the event buffer overflows, the reader ends early. Recording can continue and the final outcome still carries the transcript.

- **Model.** Set the profile's model to the exact ID in oMLX's `/v1/models`, without the `mlx-community/` prefix. `Client::list_models`, `check`, and `capabilities` cover chat only, so they leave out speech models or report them as unavailable.
- **Start.** The first `Event::Progress` means that the server has loaded the model. Start recording then, or buffer the audio yourself. `AudioInput::send` takes up to one second at a time and waits while 16 chunks are buffered. An audio callback can't wait, so pass its samples to an async task through a channel.
- **When text arrives.** Qwen3-ASR returns text after about 0.7 seconds of quiet, or after 30 seconds of continuous sound. Steady background noise hides the pauses and delays the text.
- **Silence.** Keep sending audio while nobody speaks. The server measures pauses in the audio it receives, and the operation ends after `Limits::no_progress` without any.
- **Input level.** The server ignores sound below about -40 dBFS and isolated sounds shorter than 0.3 seconds. A quiet microphone can produce `Completed` with missing or empty text, and alt-ai can't detect that.
- **Language.** Omit `LiveTranscriptionOptions::language` for automatic detection. Otherwise use an ISO code or English name, such as `ko` or `Korean`. The server doesn't reject an unknown language.
- **End.** `AudioInput::finish` transcribes the remaining audio. Dropping the input without it cancels the operation, which ends as `Uncertain` and keeps the text received so far.
- **One session per model.** A second session on the same model ends as `Rejected` with `ProviderReplyError`. After a cancel, the model stays busy until its current decode ends, so retry a few times with a short delay. `Error::QueueFull` means that the profile or endpoint has no free slot.
- **Long sessions.** A session holds one of the profile's active slots until it ends. The final message repeats the whole transcript, so `Limits::record_bytes` limits its size to about 1 MiB by default.
- **Byte limits.** The encoded start message, including the model, language and any key, must fit `Limits::request_bytes`. Incoming ping and pong payloads count toward `Limits::wire_bytes`. Outgoing audio uses a separate 16-chunk buffer.
- **Logging.** The WebSocket library writes audio and transcripts to trace-level log records. Keep the `tungstenite` log target at `info` or higher. The API key isn't logged.

[Live evidence](phase-1/evidence/README.md#omlx-live-transcription)

## Run an Ollama request

Have an Ollama endpoint running and make the selected model available on it. This example assumes a local endpoint on port 11434. Adjust the endpoint and model to match your installation.

Add the checkout to your application's `Cargo.toml` and adjust the relative path if needed. If your application already creates a Tokio runtime, use it with I/O and time enabled.

```toml
[dependencies]
alt-ai = { path = "../alt-ai" }
tokio = { version = "1", features = ["macros", "rt", "net", "time"] }
```

```rust,no_run
use alt_ai::{
    Client, FinalStatus, Limits, OllamaConfig, Profile, ConnectorConfig, Request,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();
    let profile = Profile {
        id: "local-ollama".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ConnectorConfig::Ollama(OllamaConfig {
            endpoint: "http://127.0.0.1:11434".into(),
            credential: None,
        }),
        limits: Limits::default(),
    };

    let readiness = client.check(&profile).await;
    eprintln!("{readiness:?}");

    let operation = client
        .run(profile, Request::text("Name one advantage of Rust."))
        .await?;
    let outcome = operation.result().await;
    if outcome.status == FinalStatus::Completed {
        println!("{}", outcome.text);
    } else {
        eprintln!("{:?}: {:?}", outcome.status, outcome.diagnostics);
    }
    Ok(())
}
```

`check()` probes the profile's default model without running inference. A stage can remain `Unknown` even when a request works. See the [readiness table](troubleshooting-guide.md#readiness-and-configuration) for how to interpret the report.

For a credentialed Ollama endpoint, set `credential` to a non-secret `CredentialRef` and create the client with `Client::with_credentials` and your application's `CredentialResolver`. The client resolves the reference once per credentialed readiness check, capability inspection, model listing, or admitted operation. Use a literal loopback IP in the endpoint, such as `127.0.0.1` or `[::1]`.

### Local Ollama warm-up and image input

Select `ConnectorConfig::OllamaLocal { endpoint }` for a server you control and run with cloud disabled. Use a plain HTTP literal loopback origin such as `http://127.0.0.1:8186` or `http://[::1]:11434`. The local profile has no credential field. The connector disables proxies, redirects, and retries, applies a two-second connect timeout, and appends `:local` to the wire model. It rejects replies with a different model or remote execution fields.

Call `client.run` with an empty message list and `ProviderOptions::OllamaWarmup(OllamaWarmupOptions::new(num_ctx, keep_alive))` to load the model. Publish readiness after the operation completes with a validated load acknowledgement. `client.check` performs observational probes and does not load the model.

For generation, use `ProviderOptions::OllamaLocal(OllamaLocalOptions::new(num_ctx, keep_alive, think, prediction_limit, temperature))` and text output. Set `keep_alive` in signed seconds. Zero requests immediate unload and negative values request indefinite residency. The operation publishes text only after validating the full JSON reply. When Ollama returns `done_reason: "length"`, the outcome keeps the partial text and reported usage with `FinalStatus::Incomplete`. Use the profile’s record and wire limits to bound the reply and the request limit to bound the serialized JSON.

For image input, send one user message with one text part followed by one image from `Part::jpeg`, `Part::png`, or `Part::webp`. JPEG, PNG, and simple opaque WebP stills (lossy VP8 and lossless VP8L) are qualified on both recorded model digests. The connector validates the container and encoded body size, then verifies Ollama 0.40.3 or a later `0.x` release, the selected `qwen3.6:35b-a3b` model, and the digest for the requested format before dispatch. [JPEG qualification](phase-1/milestone-10-bu-ollama-migration-overview.md#owner-decisions) · [PNG and WebP qualification](archive/phases/phase-5/milestone-01-heif-image-input-findings.md#public-local-ollama-image-input) · [PNG on `0ce5ff81…`](archive/phases/phase-5/milestone-09-ollama-png-digest-overview.md) · [WebP on every Ollama profile and Codex](archive/phases/phase-5/milestone-10-webp-input-overview.md)

## Configure Codex

Replace the Ollama profile with a Codex profile. Supply the path to a trusted Codex executable, a workspace directory, the absolute login home, and a model available to the CLI's own login. Set `home` to an existing absolute Codex configuration and state directory, or use `None` for `.codex` under `login_home`. Pass required executable directories explicitly in `search_path`. Codex must report remote control as `disabled`.

```rust
use alt_ai::{CliConfig, CliPolicy, CodexConfig, Limits, Profile, ConnectorConfig};
use std::path::PathBuf;

fn codex_profile(
    executable: PathBuf,
    search_path: Vec<PathBuf>,
    workspace: PathBuf,
    login_home: PathBuf,
    home: Option<PathBuf>,
    model: String,
) -> Profile {
    Profile {
        id: "codex-text".into(),
        revision: 1,
        model,
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable,
                search_path,
                workspace,
                login_home,
                environment: Default::default(),
                credential: None,
                policy: CliPolicy::default(),
            },
            home,
            filesystem: None,
        }),
        limits: Limits::default(),
    }
}
```

The example starts with tools off. For cached search, add `web_search` to `cli.policy.allowed_tools`. For read-only filesystem access, allow both `read_text_file` and `read_media_file`, then set `filesystem` to a `CodexFilesystem` with the absolute path to a trusted, pinned filesystem server executable and any required extra folders. See the [Codex filesystem requirements](phase-1/milestone-06-codex-app-server-architecture.md#public-api-and-profile-scope).

Keep a client alive across requests to benefit from Codex worker reuse. Each one-shot Codex turn gets a fresh ephemeral thread. Increment the profile revision after replacing a binary or changing provider configuration, login state, or the filesystem server in place.

## Configure Claude Code

Sign in with Claude Code on the same macOS account as your application. Set `Profile::config` to `ConnectorConfig::Claude(cli.into())`, where `cli` is a `CliConfig`. This builds a tools-off `ClaudeConfig`. Supply the trusted Claude executable, absolute search directories and login home, the workspace, and an available model such as `sonnet`. Set `CliConfig::environment["USER"]` to the short account name for that login home. The connector clears the child environment before applying its own values and the allowed caller entries. Leave `credential` unset and use `CliPolicy::default()` for tools-off text. Leave `CLAUDE_CONFIG_DIR` unset for the default login location.

Use the same `check()` and `run()` calls as in the Ollama example. Readiness checks the CLI version and login without sending a prompt. Each turn joins user-role text messages with a blank line and sends them on stdin. Empty or whitespace-only prompts return `InvalidRequest`. The default profile also rejects leading slash commands. The joined prompt must fit both the profile's request limit and the 10 MiB stdin cap.

Claude suppresses user and workspace customizations for this launch. Treat administrator-managed Claude policy as part of the trusted CLI configuration because it can still apply. [Claude Code hook settings](https://code.claude.com/docs/en/hooks#disable-or-remove-hooks).

The tools-off profile forwards `@` as literal text on Claude Code 2.1.334 and later 2.x versions. On other versions, the operation withholds the prompt and reports `ToolUnavailable`. With managed tools enabled, an `@` prompt requires the `prompt_commands` opt-in.

Review the [security warnings](#security-warnings) before enabling either opt-in.

- **`ClaudeConfig::managed_tools`** lets Claude's managed policy choose the tools and run its hooks. User, project, and MCP configuration stay suppressed. `allowed_tools` must stay empty, and the workspace must not contain or sit inside the Claude login directory. `Event::Tool` reports the tools Claude registered. `check()` reports `tools: Unknown`.
- **`ClaudeConfig::prompt_commands`** requires `managed_tools`. It forwards `@` file mentions and leading slash commands to Claude. Empty prompts are still rejected. If Claude reports that a command is unavailable in print mode, the operation returns `Rejected` with `PromptCommandUnavailable`.

`managed_tools` qualification covers the workspace `Read` tool, text delivery, and cancellation of a turn with no tool running on Claude Code 2.1.334 under the reference host's managed policy. Other registered tools and cancellation while a tool runs remain unqualified. A turn in which Claude delegates to a subagent ends with `ToolViolation`. The CLI determines how to interpret forwarded `@` mentions and slash input. [P1-M14 handoff](phase-1/milestone-14-claude-managed-tools-overview.md#release-handoff) · [Release qualification](phase-1/milestone-08-release-qualification-overview.md).

## Configure Qwen Code

Configure a model in Qwen Code using the same account that will run your application. Set `Profile::config` to `ConnectorConfig::Qwen(CliConfig { … })` with the trusted executable, absolute search directories and login home, and the working directory. Leave `credential` unset and use `CliPolicy::default()`. The connector uses `login_home/.qwen` by default. To use another existing configuration directory, set `CliConfig::environment["QWEN_HOME"]` to its absolute path.

Use `check()` to verify that ACP initializes. Authentication, model and inference readiness, and tool availability remain `Unknown`. On submission, the connector verifies the session's effective model and approval mode. It joins user-role text messages with a blank line and rejects a leading slash command. Read the [Qwen tool warning](#security-warnings) before submitting prompts.

The Qwen headless profile uses `ConnectorConfig::QwenHeadless` for isolated one-shot text or schema results. It uses Qwen's own login, requires an empty tool allowlist and disables recording. Build the separate `0.28.4-alt-ai-literal.2` executable from the reference macOS arm64 portable distribution and point `CliConfig::executable` at its `bin/qwen` launcher. The prior `0.28.4-alt-ai-literal.1` build supports requests that omit effort. The connector withholds prompts when the build check fails. Follow the [qualification record](phase-1/evidence/qwen-code.md#headless-fallback-evaluation) for acceptance evidence.

```sh
python3 scripts/build-qwen-literal.py /path/to/qwen-code-0.28.4 /path/to/new-qwen-literal
```

The builder refuses symbolic links in the paths it writes, including the launcher, the patched bundle, and `alt-ai-build.json`. Use a fresh extraction with ordinary files and directories at those paths.

The output directory must be new. Include `/usr/bin` and `/bin` in the captured search path so the launcher can find `sh` and standard utilities.

## Stream and cancel a request

Call `events()` once on the operation returned by `run()` and read it promptly. If you only need the full response, await `result()` directly.

```rust
use alt_ai::{Event, Operation, Outcome};

async fn stream(operation: &Operation) -> Result<Outcome, alt_ai::EventStreamTaken> {
    let mut events = operation.events()?;
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            print!("{delta}");
        }
    }
    Ok(operation.result().await)
}
```

Streamed text is provisional. Reconcile any displayed text with the final status and `Outcome::text`. If the event buffer fills, provisional delivery ends and `EventOverflow` appears in the final diagnostics. The operation continues within its other limits.

For a stop button, keep the operation handle and call `operation.cancel().await`. It waits for reconciliation. Completion may win the race. Claude Code reports `Cancelled` when it confirms the interrupt. A stop without a qualifying terminal can remain `Uncertain`, including after a local Ollama HTTP abort. Fetch the final outcome for diagnostics and provider status. Dropping the stream only detaches provisional delivery.

Claude Code requires a matching result, a complete stream, and a zero exit code to report `Completed`. An unexpected tool result triggers `ToolViolation` unless the CLI confirms that the tool was unavailable. A reported denial adds `ToolDenied`. Both the tools-off and managed-tools profiles reject a nonempty alt-ai `allowed_tools` set with `ToolUnavailable` before Claude receives the prompt. [Claude profile support](phase-1/evidence/README.md#built-in-connector-support).

## List and choose models

Call `client.list_models(&profile).await` to get the model IDs, optional display names, and reasoning choices reported by the connector. Listing sends no prompt and runs within `Limits::startup`.

Pass `ModelInfo::model` as returned in `Request::model` for a one-shot turn or in `SessionOptions::model` when opening a supported retained session. Model IDs must be nonblank and contain no NUL bytes. Use `Client::capabilities` to check optional features for a model before submitting a request.

For Claude Code, this example looks up the model ID selected by the user and sets low effort if the CLI reports it for that model. Leaving `reasoning_effort` unset lets Claude choose its default.

```rust
use alt_ai::{
    ClaudeOptions, ClaudeReasoningEffort, Client, Error, ModelReasoning, Profile,
    ProviderOptions, Request,
};

async fn claude_request(
    client: &Client,
    profile: &Profile,
    selected_model: &str,
) -> Result<Option<Request>, Error> {
    let models = client.list_models(profile).await?;
    let Some(choice) = models.into_iter().find(|entry| entry.model == selected_model) else {
        return Ok(None);
    };
    let mut settings = ClaudeOptions::default();
    if let ModelReasoning::Claude { supported } = &choice.reasoning {
        if supported.contains(&ClaudeReasoningEffort::Low) {
            settings.reasoning_effort = Some(ClaudeReasoningEffort::Low);
        }
    }
    Ok(Some(Request {
        model: Some(choice.model),
        options: ProviderOptions::Claude(settings),
        ..Request::text("Hello")
    }))
}
```

| Connector | Models | Reasoning levels | Live-tested |
|---|---|---|---|
| Codex | App Server `model/list` | `ModelReasoning::Codex`. The `display_only` field contains reported levels such as `ultra` that have no selectable variant. | Codex 0.172.0 and 0.178.0 |
| Claude Code | The CLI's `initialize` response supplies model IDs and aliases. alt-ai skips the `default` picker entry. | `ModelReasoning::Claude`. An empty `supported` list means the response supplied no effort choices that alt-ai can select. | [Claude Code 2.1.348](phase-1/evidence/claude-code.md#model-listing) |
| Qwen Code ACP | `availableModels` from a new ACP session, as bare model IDs. IDs with a provider suffix other than `(openai-responses)` are left out, because the connector can't select them. If the list is empty, check that the Qwen configuration defines its models under `openai-responses`. | `Unreported`. Set effort through `QwenOptions` on ACP builds that support it. | Qwen Code 0.29.4 |
| oMLX | `/v1/models` | `Unreported`. Use `OmlxOptions` to opt in or set a Qwen4 effort. | oMLX 0.8.5, and later `0.x` |
| Ollama | `/api/tags` | `Unreported`. See the selected model’s `/api/show` thinking metadata. | Ollama 0.40.3, and later `0.x` |

Qwen headless and local-only Ollama profiles return `Error::ModelListUnavailable`. A startup timeout, or a failed discovery call on a connector other than oMLX, can also return that error. A failed oMLX lookup returns `Error::ModelListFailed` with the `Diagnostic` that explains it. See [troubleshooting](troubleshooting-guide.md#readiness-and-configuration).

## Inspect before sending

Two calls tell an app what a profile can do. Neither sends user content.

- **`Profile::access`** describes configured file, command, search and hook access, who enforces each limit, when alt-ai can check it, and who holds the conversation history. It reads the filesystem to check the profile's paths and starts nothing.
- **`Client::capabilities`** inspects one model within the startup limit. It can start the CLI or contact the endpoint. `None` selects the profile default.

Describe the request with a `RequestShape` and ask the report about it. Omit message text, image bytes and the schema itself. Include any provider settings, such as oMLX stop strings.

```rust
use alt_ai::{
    Access, Client, Error, MessageShape, OperationShape, PartShape, Profile, RequestShape, Role,
    Support,
};

async fn can_read_image(client: &Client, profile: &Profile) -> Result<bool, Error> {
    // Skip profiles that could change files or leave access to the provider.
    if profile.access()?.files.access != Access::Off {
        return Ok(false);
    }
    let png = PartShape::Image {
        media_type: "image/png".into(),
    };
    let shape = RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(Role::User, vec![PartShape::Text, png])],
    );
    let report = client.capabilities(profile, None).await?;
    Ok(report.support(&shape)? == Support::Verified)
}
```

| `Support` | Meaning |
|---|---|
| `Baseline` | The shape uses no optional capability. Check the readiness stages in `report.check`. Inference can still fail. |
| `Verified` | One current qualification covers the whole shape. |
| `Unsupported(reason)` | The connector has no path for it, the profile forbids it, the observed provider version or model blocks it, or a test showed that it fails. |
| `Unknown(reason)` | The observation failed or expired, or nothing qualifies this combination. |

- **The report is advisory.** Submission makes its own decision. `report.conditions` lists rules that depend on content, such as byte limits and Claude's handling of `@`.
- **Observations last 60 seconds.** After that, optional shapes return `Unknown(Expired)`. Text and fixed restrictions keep their answer. `report.is_expired()` tells you when to inspect again.
- **A declaration is not a qualification.** `report.image_input` repeats what the model or agent says about itself. Qwen Code ACP can declare images while its connector has no image path.
- **Access is configuration, not proof.** `Access::ProviderDecides` means alt-ai can't limit it, as with Qwen ACP and Claude managed tools. A loopback Ollama address doesn't show that data stays on the machine.

The [private draft example](../tests/private_draft.rs) uses these calls to keep a public lookup separate from a private comparison and to apply only a reviewed edit. Search on Codex uses cached results, and the provider can rewrite queries. See the [web search limits](research/web-search-capabilities.md).

## Optional capabilities

Use `Client::check`, [`Client::capabilities`](#inspect-before-sending) and the [support matrix](phase-1/evidence/README.md#optional-capability-evidence) to select a qualified profile. Submission checks the selected model, session mode, and ordered request shape against scoped evidence. For Claude Code, Codex, Qwen Code, oMLX, and Ollama, a capability qualified on a version also applies to later versions with the same major version. A `0.x` qualification covers later `0.x` releases. `CapabilityCombinationUnavailable` identifies the requested features when their combination lacks proof. `Part::png` and `Part::jpeg` check their containers. The connector still applies its qualification and shape rules. `check()` reports cancellation support as `Unknown` because it runs no cancellation probe. See the [Cancellation column](phase-1/evidence/README.md#built-in-connector-support) for live evidence.

- **Schema output.** Set `Request::output` to `OutputMode::JsonSchema`. Read `Outcome::structured` after completion. A missing or invalid final value fails the output contract, even when the provider reports completion.
- **PNG input.** Add caller-owned bytes in `Part::Image` with `media_type` set to `image/png`. On the reference Ollama endpoint, supply one user message with text followed by one image. The selected model must report `vision` in `/api/show` at admission and again before dispatch. Codex carries an inline image part in message order. The connector checks the PNG container and encoded request size before dispatch. The same one-shot shapes accept a simple still WebP from `Part::webp` on both routes. WebP with schema output stays unqualified on Codex.
- **Image size.** No connector sets its own image cap. `Limits::request_bytes` bounds every image route, with a default of 4 MiB. Admission counts raw image bytes, media type, and text against it. Ollama, local Ollama, and oMLX then check the encoded JSON body, and Codex checks the `turn/start` frame. Base64 turns `n` bytes into `4 × ceil(n / 3)`, so the largest default image is just under 3 MiB after prompt and envelope. A raw overrun returns `InvalidRequest`, and an encoded overrun returns `RequestLimit` before dispatch. Raise `request_bytes` for larger images. Providers apply their own limits after that. Codex `0.178.0` resizes `gpt-5.6-luna` images to fit 6000 px and 10,000 patches before upload ([Codex image limits](phase-1/evidence/codex.md#image-size-limits)). oMLX applies its server settings ([oMLX settings](phase-1/evidence/README.md#omlx-reference-verification)). Claude Code and Qwen Code have no image path.
- **PNG with schema output on Codex.** Use App Server `0.172.0` or a later `0.x` version, `gpt-5.6-luna`, tools and filesystem MCP off, and `CodexOptions` with `Some(ReasoningEffort::Low)`. Send one user message with one text part followed by one PNG, and set `Request::output` to `OutputMode::JsonSchema`. Set the same options on `RequestShape` when checking support. The combined scope is one-shot only.
- **Retained Codex sessions.** Enable `CliPolicy::allow_persistence` and call `start_session` with `SessionOptions { persistent: true, model: None }`. The first `Session::run` request creates the provider thread. Later requests reload it in a new process. Use `Client::resume_session` with the same client or one of its clones. Use `SessionOptions::model` to pin a different model at creation. Handles are in memory and bound to the original profile default and to the pinned model. Turn requests inherit that pin and reject a conflicting choice before contacting the provider. Call `compact` on a session that has received a turn. `clear` returns a fresh conversation and the provider retains the previous conversation under its policy.
- **Retained Qwen ACP sessions.** Use stock Qwen Code `0.29.4` or a later `0.x` version with an unambiguous `qwen3.6:35b-a3b` model on the `openai-responses` route and both persistence opt-ins, as for Codex. This was verified against local Ollama. Qwen stores the conversation and reloads it in a fresh process with default approvals. Keep the same profile and client or clone to resume. One-shot calls keep recording off. `clear` starts a new conversation, and Qwen retains recordings in its configuration directory. The qualified Qwen mode supports text only.
- **Timing experiments.** The Codex retained-worker prototype and isolated Claude resume experiments are outside the qualified scope. Ollama local-only callers can set thinking explicitly for the workload. [Experiment findings](archive/phases/phase-2/milestone-04-capability-experiments-findings.md).

## Caveats

- For one-shot requests, include the context the turn needs. Ollama and oMLX accept ordered system, user and assistant messages. The CLI profiles take user-role input. Native session handles last for the lifetime of their client and its clones.
- Set the model through `Request::model` and generation settings through the matching `ProviderOptions` variant. Use the model ID expected by the connector. Options for a different provider return `InvalidRequest`. Profile `Limits` bound admission, time, and data sizes. The wall, stop, and cleanup budgets in `RequestLimits` must fit within the profile ceilings.
- The caller handles rate-limit retry scheduling. Check for provider work or side effects before retrying an `Uncertain` outcome. Inspect diagnostics even on `Completed`, since a denied tool can leave the answer missing information.

## API migration

### To 6.3.0

Existing Rust code remains source-compatible. `Client::transcribe_live` and `Error::AudioInputClosed` are new.

### To 6.2.0

Existing Rust code remains source-compatible. These oMLX results changed:

- A failed `Client::list_models` lookup returns `Error::ModelListFailed(Diagnostic)`. Code that matches `Error::ModelListUnavailable` to catch oMLX failures must match both.
- A refused connection reports `ConnectionFailed` instead of `TransportFailed`.
- A malformed health, version, or model-list reply reports `InvalidProtocol` instead of `InvalidTerminal` or `ToolUnavailable`.
- A failed version check reports its cause. `ToolUnavailable` now means that the server's version is unqualified.
- Those replies have a fixed 1 MiB limit instead of `Limits::wire_bytes`.

### To 6.0.0

oMLX requests now explicitly disable thinking by default. If your application relied on the server enabling thinking when the option was omitted, set `OmlxOptions::enable_thinking = Some(true)` and pass it in `ProviderOptions::Omlx`. Existing Rust code remains source-compatible. [oMLX example](#configure-omlx)

### To 5.4.0

Version 5.4.0 has no API changes from v5.3.0. `OutputMode::JsonSchema` is now admitted on oMLX for one-shot text requests with `Qwen4-35B-A3B-oQ6e-mtp`. oMLX and Ollama capabilities now also apply to later releases with the same major version, so a server that reported `ProviderVersion` or `ToolUnavailable` may now be accepted.

### To 5.3.0

Version 5.3.0 has no API changes from v5.2.0. Still WebP that `Part::webp` accepts is now admitted on Codex one-shot requests, the reference Ollama profile, and both local Ollama Qwen digests.

### To 5.2.0

Version 5.2.0 has no source-breaking API changes from v5.1.1. It adds `SubmissionCondition::MentionNeedsVersionFrom`, which Claude profiles report in place of `MentionNeedsOneOfVersions`. Match on the new variant if you inspect submission conditions.

### To 5.1.1

Version 5.1.1 has no API changes from v5.1.0. It updates dependencies.

### To 5.1.0

Version 5.1.0 has no source-breaking API changes from v5.0.0. It adds `Part::heif`.

### To 5.0.0

Version 5.0.0 has no source-breaking API changes from v2.0.0. The new oMLX variants are in `#[non_exhaustive]` enums, so existing code compiles unchanged.

### To 2.0.0

Version 2.0.0 changes model selection for callers upgrading from v1.2.1 or the 1.3.0 development API. To keep the 1.3.0 API, pin the Git dependency to commit `343a1ebe5dedb0630d59d947d1b8abd0bbbaab37` or use a path checkout of that revision.

| 1.x pattern | 2.0.0 pattern |
|---|---|
| `ProviderOptions::Codex { model, reasoning_effort }` | Put `model` on `Request`. Assign the effort to `CodexOptions` and wrap it in `ProviderOptions::Codex(settings)`. Claude follows the same pattern with its own effort type. |
| `ProviderOptions::Qwen { model: Some(id) }` | Set `Request::model = Some(id)` and use default options. |
| A request literal listing every field | Add `model: None` to preserve the old default, or build from `..Request::default()`. |
| `ProviderOptions::Ollama { model, think, prediction_limit }` | Move `model` to the request and put the generation fields on `OllamaOptions`. |
| `ProviderOptions::OllamaLocal { .. }` or `ProviderOptions::OllamaWarmup { .. }` | Construct `OllamaLocalOptions` or `OllamaWarmupOptions` and pass it to the corresponding tuple variant. |
| Match `ProviderOptions::Codex { reasoning_effort, .. }` | Match `ProviderOptions::Codex(settings)` and read `settings.reasoning_effort`. Include a wildcard arm for the non-exhaustive enum. |
| `SessionOptions { persistent: true }` | Set `model: None` or an explicit pin. Clone options when you need to reuse them. |

The public settings structs are non-exhaustive. Initialize the optional settings with `Default` and assign fields. Use the local-only constructors for generation and warm-up.

A retained session takes the model pin at creation. The profile must also allow persistence.

```rust
use alt_ai::{Client, Error, ModelInfo, Profile, Session, SessionOptions};

async fn open_session(client: &Client, profile: Profile, choice: &ModelInfo)
    -> Result<Session, Error>
{
    client.start_session(profile, SessionOptions {
        model: Some(choice.model.clone()),
        persistent: true,
    }).await
}
```

A GU schema request keeps its existing schema and uses the settings for the chosen connector. For Claude, for example:

```rust
use alt_ai::{ClaudeOptions, ClaudeReasoningEffort, OutputMode, ProviderOptions, Request};

fn schema_request(model: String, prompt: String, schema: serde_json::Value) -> Request {
    let mut settings = ClaudeOptions::default();
    settings.reasoning_effort = Some(ClaudeReasoningEffort::Low);
    Request {
        model: Some(model),
        output: OutputMode::JsonSchema(schema),
        options: ProviderOptions::Claude(settings),
        ..Request::text(prompt)
    }
}
```

A BU local-only request takes the model from the profile. Use the same profile for warm-up and generation.

```rust
use alt_ai::{Error, OllamaLocalOptions, OllamaWarmupOptions, Part, ProviderOptions, Request};

fn warmup() -> Request {
    Request {
        options: ProviderOptions::OllamaWarmup(OllamaWarmupOptions::new(8192, -1)),
        ..Request::default()
    }
}

fn caption(jpeg: Vec<u8>) -> Result<Request, Error> {
    let mut request = Request {
        options: ProviderOptions::OllamaLocal(OllamaLocalOptions::new(8192, -1, false, 300, 0.2)),
        ..Request::text("Describe the image.")
    };
    request.messages[0].parts.push(Part::jpeg(jpeg)?);
    Ok(request)
}
```

### Earlier migrations

| Earlier API | Current API |
|---|---|
| Public `Connector` | `Client` |
| `Connector::run_once` | `Client::run` |
| `Session::send` | `Session::run` |
| `Transport` | `ConnectorId` |
| `Outcome::transport` | `Outcome::connector` |
| `ProfileConfig` and `ProfileConfig::transport()` | `ConnectorConfig` and `ConnectorConfig::connector()` |
| `CodexProfileConfig`, `OllamaProfileConfig`, `TurnLimits` | `CodexConfig`, `OllamaConfig`, `RequestLimits` |
| `Error::AdapterUnavailable` | `Error::ConnectorUnavailable` |

`ConnectorId` retains the existing built-in variants. The `transport` field in `CheckReport` still reports transport compatibility. Outcome debug output and operation tracing use the `connector` label for connector provenance.

Use a wildcard arm when matching a non-exhaustive enum from an application. This applies to `Provider`, `ConnectorId`, `ConnectorConfig`, `ProviderOptions`, `ClaudeReasoningEffort`, `ReasoningEffort`, `ModelReasoning`, `Capability`, `Diagnostic`, `Error`, `Event`, `ToolStatus`, and `FinalStatus`.

```rust
use alt_ai::ConnectorId;

fn connector_label(id: ConnectorId) -> &'static str {
    match id {
        ConnectorId::ClaudePrint => "Claude Code print mode",
        ConnectorId::CodexAppServer => "Codex App Server",
        ConnectorId::OllamaChat => "Ollama native chat",
        ConnectorId::QwenAcp => "Qwen Code ACP",
        ConnectorId::QwenHeadless => "Qwen Code headless",
        _ => "Other connector",
    }
}
```

## Security warnings

- **Ollama traffic is plain HTTP.** Use loopback or another trusted deployment that you control. Prompts and responses to a non-loopback endpoint travel unencrypted. Bearer credentials go only to literal loopback IPs. The client disables redirects and environment proxies. A local endpoint can still forward or retain data, so verify where it sends requests before providing private content.
- **CLI configuration runs with access to the CLI's own login.** Keep executable paths, search directories, provider state, and environment additions under application control. Leave CLI `credential` unset and keep secrets out of environment additions and prompts. Avoid letting an untrusted user or model choose profiles, endpoints, workspaces, or tool permissions.
- **Keep CLI environment additions under application control.** alt-ai rejects variable names that are empty or contain `=` or a NUL byte, as well as known credential, policy, and code-loading names and `NODE_TLS_REJECT_UNAUTHORIZED`. The blocked names differ by connector. Environment values and search directories must be free of NUL bytes. Each search directory must also be free of the `:` path separator. Other variables can still change where a CLI connects or which servers it trusts, such as proxy settings (`HTTPS_PROXY`), CA bundles (`NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`), and provider base-URL variables. Depending on the CLI, these can route prompts, output, and its login credentials through another server. Add only the variables you need, with values your application controls.
- **Protect the CLI executables.** alt-ai rejects an executable that group or other users can write, judging a symlink by its target. This also applies to the Codex filesystem server. It doesn't check who owns the file or who can write to its directory. Anyone who can modify the executable, its directory, a directory in `search_path`, or the Codex filesystem server can run code with your application's account and the CLI's login. Keep these files and directories writable only by that account or an administrator. `scripts/build-qwen-literal.py` checks only the release manifest and the two files it patches, so download the Qwen Code distribution from a source you trust.
- **Qwen Code can use its own tools even when alt-ai’s `allowed_tools` is empty.** Qwen’s default approval policy governs these calls. Qwen can read files outside the workspace without asking your application and may modify files, run commands, or access the network with the launching account’s permissions. The workspace sets the starting directory. Safe mode limits customizations. Use a dedicated low-privilege account or an isolated environment for untrusted inputs.
- **Claude Code `managed_tools` opt-in.** When enabled, Claude Code's managed policy controls tools, permissions, and hooks. An empty alt-ai `allowed_tools` set in this mode places no additional limit on Claude's tools. The effective Claude policy may permit reads and writes outside the workspace, network access, and commands or hooks running with the launching account's access. Tool or hook activity can disclose data or change files before an operation completes. Cancellation cannot undo those effects. Enable this mode only with trusted Claude settings and hooks. Keep the default tools-off profile for untrusted inputs, or use an isolated, low-privilege account if the workload requires tools. `prompt_commands` additionally lets prompt text pull in files through `@` mentions and run slash commands. [P1-M14](phase-1/milestone-14-claude-managed-tools-overview.md).
- **Codex read-only access can disclose data.** The filesystem helper can read files in the workspace and explicitly listed folders and send their contents to the model service. Keep these roots narrow. Avoid exposing your home directory, `/`, login files, or secrets. Web queries can also reveal private content even in cached mode. Keep search off for profiles that can read private files. MCP resource reads may occur without corresponding tool events.
- **Prompts, file contents, tool results, and model output are untrusted.** Indirect prompt injection can steer a model toward reading or disclosing data it can access. Validate output before your application acts on it. Cancellation or a tool-policy violation can leave effects that already occurred.
- **WebSocket trace logs contain private speech.** During live transcription, the `tungstenite` log target writes audio and transcripts at trace level. Keep it at `info` or higher.
- **Keep private data out of support logs.** Log statuses, diagnostic names, and timings. Review any shared profile details, paths, output, and raw provider logs for secrets and user content. Use synthetic prompts and files to reproduce issues.

For setup failures, policy errors, and incomplete results, see the [troubleshooting guide](troubleshooting-guide.md).
