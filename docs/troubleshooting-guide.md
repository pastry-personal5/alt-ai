# Troubleshooting guide

Status: Active

Use readiness stages, submission errors, and final outcomes to diagnose alt-ai requests. The [user guide](user-guide.md) shows how to configure each built-in connector and explains its security boundaries.

## Readiness and configuration

Start with `client.check(&profile).await`. Read the stages separately. `Unknown` means the check did not establish a result, and `Inapplicable` means the connector has no such stage. The check uses the profile's default model and leaves inference readiness unknown when it has no inference evidence.

| Symptom | What to check |
|---|---|
| `configuration: Failed` or `Error::InvalidProfile` | Confirm the profile ID and model are nonblank, the model contains no NUL byte, and the limits are valid. For CLI profiles, check the executable and absolute search directories. The executable, or the first executable match for a bare name, must not be writable by group or other users. Also check the readable workspace and login home, and permitted environment names. Remove NUL bytes from environment names, values, and search directories. Use nonempty names without `=` and directories without `:`. Leave CLI `credential` unset. For Claude, `prompt_commands` requires `managed_tools`, and `managed_tools` requires a workspace that doesn't contain or sit inside the Claude login directory. For Codex, use the typed `home` field. For Ollama, use a plain HTTP base URL without user information, a query, or a fragment. If credentials are configured, use a literal loopback IP. |
| `transport: Failed` or `Unknown` | For Ollama, confirm the base URL reaches the expected server and serves `/api/version` under the configured base path. For Claude, Codex, and Qwen, confirm the binary and its dependencies are available under the captured search path and compare the CLI version with the [support matrix](phase-1/evidence/README.md). |
| `authentication: Failed`, `AuthenticationFailed`, or `CredentialUnavailable` | For Claude or Codex, verify the CLI's login with the same configuration home. On macOS, confirm the Claude profile passes the short login name as `USER` and the process can access that account's Keychain. For credentialed Ollama, confirm the reference resolves through the client's resolver and the loopback endpoint accepts the bearer credential. |
| `model: Failed` or `ModelUnavailable` | Confirm the exact model name is available at the configured Ollama endpoint or to the selected CLI login. If the request overrides the model, check that model separately. A provider can also change models mid-turn. Compare `requested_model`, `effective_model` and `provider_status`. A model change invalidates a qualified result even if the provider reports completion. |
| `Error::ModelListUnavailable` | Check whether the profile's connector supports [model listing](user-guide.md#list-and-choose-models). For Claude Code, use the transport and authentication checks above, then compare the installed CLI with the [listing evidence](phase-1/evidence/claude-code.md#model-listing). Review `Limits::startup` if the CLI takes longer to initialize. |
| `Error::ModelListFailed` | The oMLX model list could not be read. Look up the enclosed diagnostic under [oMLX on loopback](#omlx-on-loopback). |
| `tools: Failed` or `Unknown` | Compare the exact tool names and CLI version with the [support matrix](phase-1/evidence/README.md#built-in-connector-support). The connector also checks the effective policy before dispatch. |
| `Error::CapabilityUnavailable` or `CapabilityUnverified` | Check the exact model, CLI or server version, tools, image layout, and session mode against the [optional capability matrix](phase-1/evidence/README.md#optional-capability-evidence). For Ollama images, verify that `/api/show` includes `vision` in `capabilities`. Local JPEG also requires a single matching model entry with the qualified digest in `/api/tags`. |
| `Error::SessionScopeMismatch` | Resume with the original client or one of its clones and the same resolved profile and model. |
| Qwen Code `tools: Unknown` or `Error::InvalidProfile` | Leave the Qwen profile’s `allowed_tools` empty. ACP initialization leaves tool availability unknown. Qwen Code applies its own permissions. See the [user guide warning](user-guide.md#security-warnings). |

### oMLX on loopback

- Check that the server is listening on the configured origin. The default is `http://127.0.0.1:8196`. A `loading` health reply establishes reachability while startup is in progress. Readiness checks can still report the catalog and serving version if the health route stalls.
- For rejected credentials, check that the configured reference resolves to an inference key accepted by `GET /v1/models`. Verify the selected ID using `Client::list_models`, especially after changing an alias.
- For `ToolUnavailable` or `Unsupported(ProviderVersion)`, check that the server advertises oMLX 0.8.5 or a later `0.x` version in `GET /openapi.json`. `ModelMismatch` means oMLX reported an unexpected serving model. [Reference verification](phase-1/evidence/README.md#omlx-reference-verification)
- `ConnectionFailed` means nothing accepted the connection, so check that the server is running. `InvalidProtocol` means the reply wasn't a valid oMLX reply, so check whether another program uses the port. `HttpStatus` gives the server's own error code.
- For `WireLimit` during startup or warm-up, check the fixed 1 MiB limit on version, model-list and load replies. For chat and both transcription modes, check `Limits::wire_bytes`. The stream can exceed it even before the first text arrives.
- If an image or schema request returns `Error::CapabilityUnavailable` before you get an operation, check the server connection, catalog and version with `Client::check` on the selected model.
- For a failed warm-up, `HttpStatus(404)` usually means that the ID is an alias. Use the model's own ID if `Client::list_models` shows it. If the list shows only the alias, the own ID returns `ModelUnavailable`, so remove the alias on the server or skip the warm-up. `HttpStatus(405)` means that the ID contains `/`. `HttpStatus(409)` means that the model is loading, busy, or unavailable, and `HttpStatus(507)` that the server lacks memory for it.
- For [WAV uploads](user-guide.md#transcribe-a-wav-with-omlx), allow space for multipart fields under `request_bytes`. Check RIFF lengths and odd chunk padding for `InvalidRequest`. For `NoProgressDeadline`, include model load and time to first token. A mismatched final transcript yields `InvalidTerminal` and preserves provisional text.
- For prompted WAV uploads, `CapabilityUnverified` means the selected speech model is outside the qualified prompt scope. `InvalidRequest` also covers a blank prompt or a WAV and prompt whose combined bytes exceed `request_bytes`. `RequestLimit` can occur when the multipart body exceeds that budget. [File prompt scope](phase-6/milestone-05-transcription-context-architecture.md#file-transcription)
- For [live transcription](user-guide.md#transcribe-live-audio-with-omlx), check these first:
  - `ModelUnavailable` means that `/v1/models` doesn't list the exact ID as `audio_stt`. `ToolUnavailable` means that the server is older than 0.8.9.
  - `Rejected` with `ProviderReplyError` usually means that the model already has a live session or couldn't be loaded. After a cancel, wait briefly and retry. The server log has the cause.
  - `HttpStatus(403)` means that the server has no live transcription route, for example because it runs without `mlx-audio`. It isn't about the key.
  - `NoProgressDeadline` means that the model took too long to load, the application stopped sending audio, or the last decode was too slow. `WallDeadline` means that the session reached its time limit, 5 minutes by default.
  - `Completed` with missing or empty text usually means that the input level is too low.
  - `Uncertain` without a diagnostic means that the operation was cancelled or the `AudioInput` was dropped without `finish`.
- If provisional text arrives and the final result is `Uncertain`, check whether the server sent a valid finish reason, `[DONE]`, and a clean end to the HTTP response.

### Inspection answers

`client.capabilities(&profile, model).await` returns a report for one model. See [how to use it](user-guide.md#inspect-before-sending).

| Answer | What to check |
|---|---|
| `Unknown(ObservationFailed)` | Read `report.check`. The version, login or model stage did not pass. |
| `Unknown(Expired)` | Inspect the profile again. |
| `Unknown(Unqualified(..))` | Nothing covers these capabilities together for this model, version and profile. Compare with the [optional capability matrix](phase-1/evidence/README.md#optional-capability-evidence). |
| `Unsupported(NoConnectorPath)` | Choose another connector. |
| `Unsupported(ProfilePolicy)` | Change the profile's tools, persistence or managed settings, and review its access again. |
| `Unsupported(ProviderVersion)` | Qwen headless needs the pinned literal build. Codex tools need a proven version. |
| `Unsupported(ModelUnavailable)` | Codex's restricted catalog has no entry for the model. |

## Submission fails

| Error | What to check |
|---|---|
| `InvalidRequest` | Check message roles, image format and order, matching `ProviderOptions`, byte limits, and the model choice. A blank or NUL-containing model ID, local-only Ollama override, or conflicting session model is rejected before provider I/O. Claude rejects empty or whitespace-only text and limits prompt size. Slash commands and file mentions follow the Claude profile policy. |
| `CapabilityCombinationUnavailable` | Check that the selected model, profile policy, session mode, and requested features are qualified together. Standalone image and schema support does not qualify a PNG-with-schema turn. |
| `CapabilityUnavailable` or `SessionUnavailable` | Check the [optional capability matrix](phase-1/evidence/README.md#optional-capability-evidence). For application-managed history, use one-shot text and supply prior messages in the form the connector accepts. |
| `ConnectorUnavailable` | Verify the profile selects a connector built into this checkout. |
| `QueueFull` | Bound concurrent submissions and let outstanding operations finish. Review the profile's `active` and `queued` settings against the backend's capacity. |

## An operation starts but fails or stalls

Once `run()` returns an operation, await `result()`. Start with `Outcome::status`, then inspect `provider_status`, `diagnostics`, and `timings`. Text alone can be partial. `Uncertain` means the provider outcome could not be established. Check whether the provider did work or consumed usage before submitting a replacement.

| Diagnostic or symptom | What to check |
|---|---|
| `RateLimited` | Check provider quota and request frequency. The caller schedules any retry. |
| `QueueDeadline` | Check queue timing and active work. Reduce concurrent submissions or review `Limits::queue_wait`. This request expired before dispatch. |
| `StartupDeadline` | Check endpoint reachability or CLI and helper startup. Review `Limits::startup` if an otherwise healthy connector needs longer to initialize. |
| `WallDeadline` or `NoProgressDeadline` | Inspect the first protocol and first text timings and the stage recorded in `longest_wait`. Compare the observed wait with the relevant budget. |
| `RequestLimit` | The encoded request exceeded `Limits::request_bytes`. Base64 images grow by a third, so a default 4 MiB limit fits an image just under 3 MiB. Resize the image or raise the limit. See [image size](user-guide.md#optional-capabilities). |
| `WireLimit`, `RecordLimit`, or `ResultLimit` | Check cumulative reply bytes for `WireLimit`, a single record for `RecordLimit`, and accumulated text or the serialized JSON value for `ResultLimit`. A local Ollama reply is one record. On Codex and Qwen ACP the final line feed counts only toward the wire limit. |
| `TransportFailed` or `InvalidTerminal` | Check for a disconnected HTTP stream, a CLI exit, or incompatible protocol output. Try a short synthetic prompt and compare the provider and CLI versions with known-good evidence. |
| `PromptCommandUnavailable` | Claude received a slash command that its print mode cannot run. Send ordinary prompt text or choose a command available in the installed CLI's print mode. |
| `ToolUnavailable` | The prompt was withheld because policy could not be verified. Use an empty `allowed_tools` set for Claude, including with `managed_tools`. For tools-off Claude prompts containing `@`, check the CLI version against the [literal-text rules](user-guide.md#configure-claude-code). For Codex, check allowed names, version, filesystem helper launch, and remote control status. Codex must report remote control as `disabled`, including on text-only profiles. |
| `ToolDenied` | An approval or tool call was denied. Review whether the task needs that tool and whether the returned answer has enough information. The turn can still complete. |
| `ToolViolation` on a Claude `managed_tools` turn | Claude probably delegated to a subagent (`Agent`/`Task`). The connector rejects subagent records, and that path isn't qualified. Ask for the work without delegation, or use the tools-off profile. [P1-M14 evidence](phase-1/evidence/claude-code.md#p1-m14-managed-tools-qualification). |
| `ToolViolation` on Ollama | The server returned a tool call. Both Ollama profiles send chat requests without tools. Check the model and its chat template. |
| `ToolViolation` or `CleanupFailed` | Inspect local CLI and helper state before retrying. For a violation, review the effective policy and any tool, hook, or MCP effects. For cleanup failures, verify whether owned processes remain. |
| Cancellation returns `Completed` or `Uncertain` | Completion can win the stop race. With Ollama, a local HTTP abort can leave provider execution unresolved. Read the final outcome and check provider state before retrying. |

### Timing diagnostics

`Outcome::timings` measures the library's work, including the longest observed interval without progress and the stage that began it. On a progress deadline, the trace also records the interval that expired. Missing observations are absent. A cancelled request that never dispatched has queue timing and no turn timing. For Ollama, compare `Outcome::provider_timings`, when reported, with the library's timings to see how much time the provider reported for loading and generation.

## Stream is missing or ends early

- Claim the stream once with `Operation::events()`. A second call returns `EventStreamTaken`.
- Read events while the request runs. If `EventOverflow` appears, consume events faster, review `event_count` and `event_bytes`, or use only the final outcome.
- Always await `result()` after the stream ends. An ended stream and any text already displayed are provisional.

## Collect details for a report

Reproduce with a short synthetic prompt and a tools-off profile where possible. Record the alt-ai revision, provider and `Outcome::connector`, CLI or server version, requested and effective model if observed, profile revision, relevant limits, readiness stages, final and provider statuses, diagnostic names, and timings. Remove private paths, account details, prompts, output, and credentials before sharing. See the [connector evidence](phase-1/evidence/README.md) for connector-specific probes and the [offline fixture inventory](phase-1/evidence/offline-fixtures.md) for tests that run without provider access.
