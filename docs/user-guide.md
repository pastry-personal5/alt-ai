# User guide

Status: Active

Configure alt-ai in a Rust application, submit a text request, and handle streaming, completion, and cancellation. Review the security warnings before connecting a provider or enabling tools.

## Choose a connector

| Connector | Available in this checkout |
|---|---|
| Ollama | Native HTTP chat with one-shot text and streaming. Pass conversation history as ordered system, user, and assistant messages. |
| Codex | App Server with one-shot text and streaming. Use user-role text messages. Cached web search and read-only filesystem access are opt-in. |
| Claude Code and Qwen Code | Candidate routes. Valid one-shot submissions return `Error::AdapterUnavailable`. |

See the [support matrix](phase-1/evidence/README.md) for qualification and tested versions and the [product scope](product-scope.md) for the reference platform.

## Run an Ollama request

Have an Ollama endpoint running and make the selected model available on it. This example assumes a local endpoint on port 11434. Adjust the endpoint and model to match your installation.

Add the checkout to your application's `Cargo.toml` and adjust the relative path if needed. If your application already creates a Tokio runtime, use it with I/O and time enabled.

```toml
[dependencies]
alt-ai = { path = "../alt-ai" }
tokio = { version = "1", features = ["macros", "rt", "net", "time"] }
```

```rust
use alt_ai::{
    Connector, FinalStatus, Limits, OllamaProfileConfig, Profile, ProfileConfig, Request,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let connector = Connector::new();
    let profile = Profile {
        id: "local-ollama".into(),
        revision: 1,
        model: "qwen3.6:35b-a3b".into(),
        config: ProfileConfig::Ollama(OllamaProfileConfig {
            endpoint: "http://127.0.0.1:11434".into(),
            credential: None,
        }),
        limits: Limits::default(),
    };

    let readiness = connector.check(&profile).await;
    eprintln!("{readiness:?}");

    let operation = connector
        .run_once(profile, Request::text("Name one advantage of Rust."))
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

For a credentialed Ollama endpoint, set `credential` to a non-secret `CredentialRef` and create the connector with `Connector::with_credentials` and your application's `CredentialResolver`. The resolver is called once per credentialed check or admitted operation. Use a literal loopback IP in the endpoint, such as `127.0.0.1` or `[::1]`.

## Configure Codex

Replace the Ollama profile with a Codex profile. Supply the path to a trusted Codex executable, a workspace directory, the absolute login home, and a model available to the CLI's own login. Set `home` to an existing absolute Codex configuration and state directory, or use `None` for `.codex` under `login_home`. Pass required executable directories explicitly in `search_path`. Codex must report remote control as `disabled`.

```rust
use alt_ai::{CliConfig, CliPolicy, CodexProfileConfig, Limits, Profile, ProfileConfig};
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
        config: ProfileConfig::Codex(CodexProfileConfig {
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

Keep a connector alive across requests to benefit from Codex worker reuse. Each one-shot Codex turn gets a fresh ephemeral thread. Increment the profile revision after replacing a binary or changing provider configuration, login state, or the filesystem server in place.

## Stream and cancel a request

Call `events()` once on the operation returned by `run_once()` and read it promptly. If you only need the full response, await `result()` directly.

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

For a stop button, keep the operation handle and call `operation.cancel().await`. It waits for reconciliation. Completion may win the race. Ollama can abort the HTTP request locally while the provider outcome remains `Uncertain`. Fetch the final outcome for diagnostics and provider status. Dropping the stream only detaches provisional delivery.

## Caveats

- The application owns message history. Include prior messages in each Ollama request when needed. For Codex, provide any context the turn needs as user-role text.
- Structured output, image input, native session continuation, and compaction are unavailable through the current built-in routes. The public types exist for routes with qualifying evidence. Check the [support matrix](phase-1/evidence/README.md#optional-capability-evidence) before requiring one.
- Set model or generation overrides through the matching `ProviderOptions` variant. Profile `Limits` bound admission, time, and data sizes. Per-turn wall, stop, and cleanup budgets must fit within the profile ceilings.
- The caller handles rate-limit retry scheduling. Check for provider work or side effects before retrying an `Uncertain` outcome. Inspect diagnostics even on `Completed`, since a denied tool can leave the answer missing information.

## Security warnings

- **Ollama traffic is plain HTTP.** Use loopback or another trusted deployment that you control. Prompts and responses to a non-loopback endpoint travel unencrypted. Bearer credentials go only to literal loopback IPs. The client disables redirects and environment proxies. A local endpoint can still forward or retain data, so verify where it sends requests before providing private content.
- **CLI configuration runs with access to the CLI's own login.** Keep executable paths, search directories, provider state, and environment additions under application control. Leave CLI `credential` unset and keep secrets out of environment additions and prompts. Avoid letting an untrusted user or model choose profiles, endpoints, workspaces, or tool permissions.
- **Codex read-only access can disclose data.** The filesystem helper can read files in the workspace and explicitly listed folders and send their contents to the model service. Keep these roots narrow. Avoid exposing your home directory, `/`, login files, or secrets. Web queries can also reveal private content even in cached mode. Keep search off for profiles that can read private files. MCP resource reads may occur without corresponding tool events.
- **Prompts, file contents, tool results, and model output are untrusted.** Indirect prompt injection can steer a model toward reading or disclosing data it can access. Validate output before your application acts on it. Cancellation or a tool-policy violation can leave effects that already occurred.
- **Keep private data out of support logs.** Log statuses, diagnostic names, and timings. Review any shared profile details, paths, output, and raw provider logs for secrets and user content. Use synthetic prompts and files to reproduce issues.

For setup failures, policy errors, and incomplete results, see the [troubleshooting guide](troubleshooting-guide.md).
