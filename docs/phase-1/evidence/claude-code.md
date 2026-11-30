# Claude Code verification

Status: Active

Live verification of the selected print-mode stream JSON route. The evidence below is scoped to Claude Code `2.1.332` and the reported model `claude-opus-5-5`.

- Profile `claude-print-r1`: authenticated Claude.ai CLI configuration, normal print mode. An earlier `--bare` invocation bypassed the authentication route and returned `authentication_failed`.
- Command shape: `claude --print --verbose --output-format stream-json --tools ''`. The stream probe added `--include-partial-messages`, and the schema and resume probes added `--json-schema` and `--resume`, respectively. One-shot, streaming, and schema used `--no-session-persistence`. Session persistence was enabled for the explicit resume exercise.
- Workspace: reference Mac, disposable empty working directory. The one-shot init record reported zero tools.

| Probe | Sanitized observation | Result |
|---|---|---|
| One-shot | `system/init` reported the model, assistant text matched the fixture, and a terminal result reported `completed`. Exit code was `0`. | Verified |
| Streaming | 20 `text_delta` chunks reconstructed the synthetic marker before terminal `completed`. | Verified |
| Cancellation | An in-flight response received `SIGINT`. Claude emitted a terminal result with `stop_reason: aborted_streaming` and `is_error: true`. The timeout wrapper reported exit `124`. | Provider-confirmed interruption |
| Structured output | The schema probe received the native structured result and matched the required object. Terminal status was `completed`. | Verified |
| Native resume | Two CLI invocations shared the explicit native session ID. The second recovered the first turn's synthetic marker and completed. | Verified |
| Image input | The earlier `--file` path expected a remote file identifier and session credentials. | Unknown, disabled |
| Compaction | No qualifying print-mode completion trace was captured. | Unknown, disabled |
