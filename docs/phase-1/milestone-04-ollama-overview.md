# P1-M4 — Ollama and end-to-end connector operation overview

Status: Done

Connect the public API to a real Ollama server through the first production adapter. Callers get one-shot text, streaming, cancellation, and readiness checks, with outcomes that match the transport evidence. See the [architecture plan](milestone-04-ollama-architecture.md) for the design.

## Scope

In scope:

- Text requests over native `/api/chat`, with caller-owned history, model override, thinking flag, and prediction limit. All requests use NDJSON.
- Merging adjacent buffered `Progress` events for every provider.
- Readiness checks that run no inference.
- An async credential resolver, with bearer authentication for Ollama at literal loopback IPs.
- HTTP endpoints with explicit redirect, proxy, retry, and size policies.
- Offline tests against a local fake HTTP peer, and opt-in live tests against the reference endpoint and model.

Out of scope:

- HTTPS endpoints (deferred until after 1.0.0), and credentials for any host that isn't a literal loopback IP.
- Passing resolved secrets to CLI child processes. P1-M5 designs this.
- Structured output, image input, and other optional capabilities. P1-M7 covers verified capabilities. Native sessions and compaction are unsupported on this route.
- Model management, `keep_alive`, context-size options, provider-reported timings, and remote-execution provenance.
- Retries, LM Studio, and downstream migrations.

## Prerequisite

Make this fix as a separate change before implementation starts:

- [x] The cause of the [intermittent log-capture test](milestone-04-ollama-architecture.md#risks-to-verify) is recorded, and 20 consecutive parallel runs of `cargo test --lib` pass after the fix.

## Sequence

Each step includes its tests and leaves the standard gate passing.

1. Add the HTTP dependency, endpoint parsing with the credential loopback rule, and shared record framing.
2. Run one text request from `run_once` to `result()` against the fake peer. Add the new diagnostics and register the adapter. Credentialed requests fail without being sent until step 4.
3. Add the first-poll rule, and complete frame, HTTP status, limit, deadline, and cancellation handling.
4. Add the credential resolver and authentication handling.
5. Add readiness checks.
6. Run the live tests, record the evidence, and update the docs.

## Completion checklist

### Review follow-up

- [x] A received chat 404 remains rejected if its body stalls, and the body obeys both response byte limits.
- [x] Framing reports the first exceeded limit regardless of how the input is split.
- [x] Reconciliation preserves the answer prefix after the result limit is exceeded and still records the provider terminal.
- [x] The standard Cargo gate passes for the review changes, with 64 tests passing and the three isolated helpers exercised through their parent tests.

### Implementation evidence

See the [offline test inventory](evidence/offline-fixtures.md#p1-m4-cases), [live connector results](evidence/ollama.md#p1-m4-connector-verification), and [resolved dependencies](evidence/ollama-dependencies.md). The original implementation's Cargo test run passed 60 tests. Three helper tests ran in subprocesses through their ordinary test entry points, and the opt-in live test passed separately.

Offline evidence:

- [x] `Connector::new()` completes an Ollama text request through the public API. Requests for CLI profiles still return `AdapterUnavailable`.
- [x] Every chat request sends `stream: true` with the expected roles, ordered text, model, and options. Unset options are omitted.
- [x] The same request works whether or not the caller takes the event stream. Thinking text appears in neither text events nor `Outcome::text`. Event overflow doesn't change the final status.
- [x] More than 128 consecutive thinking frames don't cause overflow, whether the stream is unclaimed or read late. `Progress` events merge only with adjacent ones, including when the buffer is full, and keep their order relative to text. Tests that need a count overflow alternate event types.
- [x] Tests cover every row in the [frame](milestone-04-ollama-architecture.md#frame-mapping), [after-a-terminal](milestone-04-ollama-architecture.md#after-a-terminal), and [HTTP response](milestone-04-ollama-architecture.md#http-response-mapping) tables. They also cover split UTF-8, `null` and wrongly typed fields, and disconnects before the terminal, with and without chunked encoding. A malformed frame emits no records.
- [x] An unreachable endpoint is `rejected` with no chat request sent. A connection lost after chat dispatch starts, with no terminal, is `uncertain`.
- [x] Delayed response headers don't trigger the startup deadline. The wall-clock and no-progress deadlines still apply to that wait.
- [x] Record, wire, and result limits hold with no event reader. Readiness and error bodies are also bounded.
- [x] If the runtime stops before it first polls the exchange, no chat request is sent and there is no provider status. The outcome is `cancelled` after a caller cancels, or `rejected` with the deadline's diagnostic after a deadline expires.
- [x] Cancelling before headers or mid-stream closes the connection and leaves the outcome `uncertain`. If a `Completed` terminal has already arrived, the outcome is `completed` only if the body also ends cleanly. Cancelling one stream doesn't interrupt another.
- [x] Endpoint tests cover base paths, trailing slashes, and malformed ports. Equivalent spellings share a scope, and different base paths on one origin share its limit. `https://`, `http:host`, `http:///host`, and URLs with user info (even if empty, as in `http://@host`), a query, or a fragment return `InvalidProfile`.
- [x] Dropping `next()` while it waits for headers or body data loses no data and sends no second chat request.
- [x] Redirects and environment proxies are never followed, and the server never receives a chat request twice. One test has the peer reuse the `/api/version` connection, read the chat request, and close it without replying.
- [x] Credential tests cover success, rotation between operations, and a missing, failing, or stalled resolver. They also cover cancellation during lookup, empty, whitespace-only, or invalid secrets, and HTTP 401 and 403.
- [x] With a credential set, `localhost`, other hostnames, non-loopback IPs, and IPv4-mapped IPv6 addresses return `InvalidProfile` before the resolver runs, and `check` reports a failed configuration stage. `127.0.0.1`, `[::1]`, and spellings that normalize to a loopback IP, such as `127.1`, are accepted. Profiles without a credential never call the resolver or send an authorization header.
- [x] Secrets, prompts, output, and raw error bodies appear in no formatted public value or captured log. Log-capture tests fail if they capture nothing.
- [x] Readiness tests cover every row in the [readiness table](milestone-04-ollama-architecture.md#readiness). Requests for structured output or images, and attempts to start a non-persistent session, return `CapabilityUnavailable`. Persistent sessions return `SessionUnavailable`. None of these sends a chat request.

Live evidence, using synthetic input at `http://127.0.0.1:8186` with `qwen3.6:35b-a3b`:

- [x] Through the public API, a readiness check, a one-shot request, and a streamed request pass. The streamed request delivers text before its final outcome.
- [x] A streamed request with `think` unset completes without event overflow. If the model sends thinking, it stays out of the answer text.
- [x] One of two concurrent streams is cancelled, and the other completes. The cancelled outcome and what is known about the server's state are recorded.
- [x] A reached prediction limit is `incomplete`, and a missing model is `rejected`.
- [x] Time to headers and time to first text are recorded, along with whether the model was already loaded. Cold-load behavior is recorded if observed, or listed as unverified. Tests don't unload models from the shared server.
- [x] The [Ollama record](evidence/ollama.md) lists the server version, model, profile, commands, and sanitized results. It states that bearer authentication has offline evidence only.

Documentation and gate:

- [x] Rustdoc covers the new public types, when the resolver is called, and the Tokio I/O and time drivers the caller must enable.
- [x] The [fixture inventory](evidence/offline-fixtures.md) links the P1-M4 tests. The README, [architecture](../architecture.md), and phase status describe what now works, and the plan hands off to P1-M5.
- [x] Exact dependency versions, features, and Apache-2.0-compatible licenses are recorded from the final lockfile, including transitive dependencies and any Unicode-3.0 packages.
- [x] `cargo build` passes.
- [x] `cargo fmt --all -- --check` passes.
- [x] `cargo clippy --all-targets -- -D warnings` passes.
- [x] `cargo test` passes without provider access. Live tests run only when requested.
