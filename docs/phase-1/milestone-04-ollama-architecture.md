# P1-M4 — Ollama and end-to-end connector operation architecture

Status: Active

Add a native Ollama adapter behind the existing `Adapter` and `Exchange` boundary. The runtime keeps control of admission, deadlines, limits, and final outcomes. The [overview](milestone-04-ollama-overview.md) has the scope and completion checklist.

Implementation steps record the source layout and API at the time of this milestone. For the current modules and public contract, see [Software architecture](../architecture.md). For renamed APIs and selector changes, see [P1-M13](milestone-13-refactoring-architecture.md).

## Approaches

The project owner chose the first option in each row.

| Decision | Chosen | Alternatives | Why |
|---|---|---|---|
| Wire mode | Always NDJSON | A public delivery flag with a second, single-JSON decoder | The adapter can't know whether a caller will take `events()`. NDJSON reports progress during generation and applies the record limit to each frame, not the whole result. |
| Credentials | Async resolver | Sync resolver, fixed secret map | Lookups don't block the runtime. They can be cancelled, are covered by the startup deadline, and pick up rotated secrets. Callers must return a boxed future. |
| Endpoint security | HTTP only, with credentials limited to literal loopback IPs | Credentials over any HTTP host, or adding HTTPS | There is no HTTPS endpoint to test against, and bearer tokens must not cross a network unencrypted. Authenticated remote servers must wait for HTTPS, which is deferred until after 1.0.0. |
| Progress events | Merge adjacent buffered `Progress` events | Keep every event, or hide thinking activity | A one-word reply sent 171 thinking frames, more than the default limit of 128 events. `Progress` carries no data, so merging loses only the count. |
| Loopback spellings | Accept spellings that normalize to a loopback IP, such as `127.1` | Require the exact standard form | The parsed address is the one the request uses, and an exact-form rule would need another check on the original URL. |
| First poll | Every adapter waits for the first poll of `next()` to send work | Apply the rule only to Ollama | If an operation stops earlier, the runtime knows nothing was sent, with no special cases. |
| Connection refused after the version check | `uncertain` | `rejected` | Every send error after the first poll gets the same result, without relying on `reqwest` error types. Callers can't tell that a retry is safe. |
| HTTP 400 | `failed` | `rejected`, or classify by error text | The status alone doesn't prove that no work ran, and error text can change. |

The owner approved the rest of this document as the implementation plan for those decisions.

## Affected code

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Add `reqwest` 0.13 with default features off and no optional features. `serde_json` handles request and response JSON. See [HTTP client evidence](#http-client-evidence) for the license check. Add Tokio's `net` feature to the dev-dependencies for the fake peer. |
| `src/ollama.rs` (new) | The adapter, request encoding, frame decoding, and readiness checks. |
| `src/ollama/tests.rs` (new) | The fake HTTP peer and adapter tests, which use the public API where possible. |
| `tests/ollama_live.rs` (new) | `#[ignore]` tests that exercise the connector only through the public API. Server metadata and time-to-headers probes call `reqwest` directly. |
| `src/transport.rs` | Share record framing between byte readers and HTTP chunks, and add a bounded HTTP JSON reader. Replace the module-wide `allow(dead_code)` with narrow ones on the unused CLI code. |
| `src/profile.rs` | Parse and normalize endpoints, and enforce the HTTP and credential rules. Derive `endpoint_scope()` from the parsed URL. Fix the `endpoint` rustdoc, which still allows HTTPS. |
| `src/api.rs` | Add the credential types and three diagnostics. |
| `src/operation.rs` | Merge adjacent `Progress` events in `Delivery::push`. |
| `src/runtime.rs` | Register the adapter, record whether `Exchange::next` was ever polled, document the [first-poll rule](#exchange-lifecycle) on `Adapter` and `Exchange`, accept a resolver, and let terminal records carry a diagnostic. Remove outdated rustdoc and unneeded `allow(dead_code)` attributes. |
| `src/runtime/tests.rs`, `src/transport/tests.rs` | Update the tests affected by these changes, including those listed below. |
| `src/lib.rs` | Declare the private Ollama module. |

`rejects_before_returning_operation` uses an Ollama profile to test `AdapterUnavailable`. Switch that assertion and its readiness check to a CLI profile. Tests that inject adapters should keep replacing the whole adapter list. The `terminal()` helper and its callers need the new `diagnostic` field. `preserves_final_result_after_overflow` needs no change: its `Progress` event follows text, so it still overflows.

## Public API additions

```rust,ignore
pub trait CredentialResolver: Send + Sync {
    fn resolve<'a>(
        &'a self,
        credential: &'a CredentialRef,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, CredentialError>> + Send + 'a>>;
}

pub struct Secret(/* private */);
pub struct CredentialError; // carries no details

impl Secret {
    pub fn new(value: impl Into<String>) -> Self;
}

impl Connector {
    pub fn with_credentials(resolver: Arc<dyn CredentialResolver>) -> Self;
}
```

- **Types.** `Secret` has no public getter, `Display`, or serialization, and its `Debug` output is redacted. `CredentialError` implements `Error` with a fixed message, so resolver error details can't reach diagnostics. Secrets aren't wiped from memory when dropped.
- **Construction.** `Connector::new()` and `Connector::default()` register Ollama without a resolver. `with_credentials` registers the same adapter with one. Clones share the resolver and runtime state.
- **Lookup.** The adapter resolves the credential once per credentialed operation, after admission, and once per credentialed check. The same secret covers every request in that operation or check. Nothing is cached between them. The runtime drops the lookup on timeout or when an operation is cancelled during startup, so resolver futures must be safe to drop.
- **Capability checks.** A request that needs an optional capability, or an attempt to start a non-persistent session, runs a readiness check before admission. The check can call the resolver, `/api/version`, and `/api/show`. The call then returns `CapabilityUnavailable`, because no Ollama capability is verified yet. Persistent sessions, including `resume_session`, fail before the check with the existing `SessionUnavailable` error, because Ollama profiles have no persistence policy. `resume_session` reports a scope mismatch first if there is one.
- **Use.** Ollama sends `Authorization: Bearer <secret>` and marks the header value as sensitive. A missing resolver, a failed lookup, or a secret that is empty, only whitespace, or rejected by `HeaderValue::from_str` produces `CredentialUnavailable`. No request is sent.
- **Diagnostics.** Add `CredentialUnavailable`, `AuthenticationFailed`, and `ModelUnavailable` to `Diagnostic`. The enum is exhaustive, so this breaks callers that match every variant. That's acceptable before 1.0.0.

## Endpoint and HTTP policy

Use `reqwest::Url` as the only endpoint parser. Profile validation, origin limits, and dispatch must all use its normalized result. Store that result in the resolved profile before building `Scope`, so equivalent spellings, including a trailing slash, also share a scope and its admission limits. This prevents validation and dispatch from reading a URL differently, and equivalent spellings of one origin from bypassing its limit.

- Check the raw string before parsing it. Require `http://` in any letter case, then a non-empty authority (the text up to the next `/`) with no `@`. Reject `?`, `#`, backslashes, whitespace, and control characters anywhere. These checks can't wait until after parsing: the parser turns `http:host`, `http:///host`, and `http://@host` into `http://host/`.
- Parse the URL, trim trailing slashes from its serialized form, and store that string in the resolved profile. Use `Url::origin().ascii_serialization()` on the stored endpoint as the key for origin limits.
- Keep the base path and append `/api/version`, `/api/show`, or `/api/chat`. For example, `/proxy` becomes `/proxy/api/chat`.
- If a credential is set, take `host_str()` from the parsed URL, remove any IPv6 brackets, parse it as `std::net::IpAddr`, and require `is_loopback()`. This needs no direct `url` dependency. It rejects all hostnames, including `localhost`, without a DNS lookup, and also rejects IPv4-mapped IPv6 addresses. The check applies after normalization, so `127.1`, `0x7f000001`, and `127.0.0.1.` are accepted as `127.0.0.1`, the address the request will use.
- Reuse one `reqwest` client per adapter. Build it with `no_proxy()`, `redirect::Policy::none()`, and `retry::never()`, and leave decompression features off. If the client can't be built, `Connector::new()` must not panic. Operations report `TransportFailed`, and checks report a failed transport stage.
- Don't set a total timeout on the client. The runtime's deadlines apply.
- `hyper-util` has a separate retry setting that `reqwest` doesn't expose. It resends only a request that it never started writing to a reused connection, so the server can't receive a chat request twice.

### Shared framing

Move the limit checks and partial-record state out of `Records` into a decoder that accepts byte slices. It returns the number of bytes used and any completed record, and has a separate end-of-input check. `Records` passes it buffered reads. The Ollama exchange passes it data from `Response::chunk()` and keeps any unused bytes. Both paths then enforce the same limits, with no need for `tokio-util` or a stream adapter.

The decoder reports the first exceeded limit in byte order. If the same payload byte exceeds both limits, it reports `RecordLimit`. A newline counts toward the wire limit only.

The HTTP JSON reader also uses `Response::chunk()`, and checks the size limit before adding each chunk. The wire limit applies separately to each version and `/api/show` body, and these bodies don't count toward the chat stream's wire budget. It replaces `single_json`, which has no production use. Move that function's tests to the new reader.

## Exchange lifecycle

1. **Open.** Resolve the credential if there is one, then send `GET /api/version`. Both run under the startup deadline. A valid version response is HTTP 200 with a JSON object containing a non-empty string `version`. If this step fails, the outcome is `rejected` because no chat request was sent. The extra request lets an unreachable server be reported as `rejected`, not `uncertain`. Encode the chat request, but don't send it yet.
2. **Dispatch.** The first poll of the future returned by `Exchange::next` starts `POST /api/chat`. Neither `open` nor an unpolled `next()` future may dispatch work. This first-poll rule applies to every adapter. Ollama may hold back its headers while the model loads, so sending this request in `open` could hit the 15-second startup deadline. It could also report `rejected` for work that had already started. Waiting for headers counts toward the wall-clock and no-progress deadlines.
3. **Resume safely.** The runtime can drop a `next()` future at any time. Keep the boxed send future, response, unused bytes, framing state, and queued records in the exchange. A dropped `Response::chunk()` future loses no data, so pending reads don't need to be stored. The queue must also be able to hold a final error. Each time, `next()` must continue from that state and never send the request again.
4. **Read.** HTTP 200 emits `Accepted`. One frame can produce several records, so queue them in order. Charge the frame's payload bytes to the first record and zero to the rest. The decoder counts every wire byte, including delimiters.
5. **Finish.** After any terminal from a 200 body, keep reading until the body ends, and return `Ok(None)` only if it ends cleanly. [After a terminal](#after-a-terminal) covers the other cases. On a framing or read error, close the exchange and return the diagnostic. Later calls return `Ok(None)`.
6. **Stop.** In the supervisor's `select!`, set a `polled` flag inside the async block that awaits `next()`. `select!` evaluates `exchange.next()` even when another branch wins, so setting the flag when `next()` is called would be wrong. If the flag was never set, no chat request was sent. Skip `stop()` and reconciliation, because reconciliation would call `next()` and send the request. Leave the provider status empty and go straight to cleanup. The outcome is `cancelled` if the caller cancelled. If a deadline expired, it's `rejected` with that deadline's diagnostic, matching a deadline that expires during `open`. The adapter must not create a provider terminal for either case.

   If `next()` was polled, `stop()` sets a flag. `next()` first returns queued records and decodes bytes it already has. If it then needs more data and hasn't seen a terminal, it drops the request or response and returns `Ok(None)`, which leaves the outcome `uncertain`. If it has seen a terminal, it reads to the end of the body within the stop deadline. A completion can therefore win the race without skipping the end-of-body check.
7. **Clean up.** Drop any remaining request or response state and return `true`. This releases local resources but doesn't prove that the server stopped generating.

### After a terminal

These results come from the runtime's existing `finish()` and `consume()` rules, which P1-M4 doesn't change. Only `Completed` needs a clean end. In every row, `provider_status` keeps the first terminal's status.

| What follows the terminal | After `Completed` | After `Incomplete` or `Failed` |
|---|---|---|
| Clean end | `Completed` | Unchanged |
| Read error, or record or wire limit exceeded | `Failed` with that diagnostic | Unchanged, plus the diagnostic |
| Malformed or unterminated record | `Uncertain` with `InvalidTerminal` | Unchanged, plus `InvalidTerminal` |
| The body is still open when the stop deadline expires | `Uncertain` with `InvalidTerminal`, plus the diagnostic for whatever started the stop, if any | Unchanged, plus the diagnostic for whatever started the stop, if any |
| Text, thinking, or a second terminal | `Uncertain` with `InvalidTerminal` | `Uncertain` with `InvalidTerminal` |

### Other exchange methods

`approval()` does nothing because this route sends no tools. `session()` returns `SessionUnavailable`, but the runtime rejects every session request before calling it (see [capability checks](#public-api-additions)).

### Request encoding

Serialize the body with `serde_json` and set `Content-Type: application/json`, because `reqwest`'s `json` feature is off. Send `model`, `messages`, and `stream: true`. Send `think` and `options.num_predict` only when the request sets them. Map system, user, and assistant roles directly. Join a message's text parts in order, with no separator. The capability check should already have rejected images and schemas. If one reaches the adapter, `open` must return an error, not drop the content.

### Frame mapping

Skip blank lines, ignore unknown fields, and treat `null` as absent.

- **Error frames.** Any non-null `error` takes priority, whatever its type. The frame emits only its terminal. Ignore every other field except a string `model`.
- **Other frames.** Check the type of every known field before queuing anything, so a malformed frame emits no records. `message` must be an object, and `done` a boolean. `model`, `done_reason`, `message.content`, and `message.thinking` must be strings. Both counts must be unsigned integers.
- **Order.** If a frame matches several rows, emit records in table order. If `done_reason` is missing or unknown, queue the frame's text and usage first, then the error.

| Frame content | Records or result |
|---|---|
| Non-null `error` | `Failed` terminal. Don't keep the error text. |
| Non-empty `message.thinking` | `Progress`. Don't keep the thinking text. |
| Non-empty `message.content` | `Text` |
| `prompt_eval_count` or `eval_count` | `Usage` with the reported counts |
| `done: true`, `done_reason: "stop"` | `Completed` terminal |
| `done: true`, `done_reason: "length"` | `Incomplete` terminal |
| `done: true`, missing or unknown `done_reason` | `InvalidTerminal`, so the outcome is `uncertain` |
| Valid object with none of the above | `Other` |
| Invalid JSON, not an object, or, without an `error`, a known field with the wrong type | `InvalidTerminal` |

Every terminal carries `Work::operation_id`, and the frame's `model` as the effective model if it has one. The HTTP exchange ties each response to its operation. The runtime already rejects text or a second terminal after the first one.

The live server sends default thinking in `message.thinking`, separate from the answer (see the [Ollama record](evidence/ollama.md)). Merge adjacent `Progress` events in the buffer, even when the buffer has reached its event limit. Keep their order relative to text. Text merging and the byte limit don't change.

### HTTP response mapping

This table covers `/api/chat`. Change the terminal record's `rate_limited: bool` to `diagnostic: Option<Diagnostic>`, and keep the rule that `RateLimited` forces `Failed`.

| Response | Outcome |
|---|---|
| 200 | Read the NDJSON body |
| 401 or 403 | `Rejected` with `AuthenticationFailed` |
| 404 with a JSON object containing a string `error` | `Rejected` with `ModelUnavailable` |
| Any other 404 | `Rejected`, with no model diagnostic |
| 429 | `Failed` with `RateLimited`. Ignore `Retry-After`. |
| Any other status, including 3xx, 400, and 503 | `Failed` |
| Send or read error with no terminal, including a refused connection after `/api/version` succeeded | `TransportFailed`, so the outcome is `uncertain` |
| 200 body ends cleanly with no terminal | `InvalidTerminal`, so the outcome is `uncertain` |

The last row includes a dropped connection when the body has neither chunked encoding nor a content length, because the client can't tell that from a normal end.

For non-200 responses, only a 404 body is read, up to the smaller of the record and wire limits. If it is too large, malformed, can't be read, or the supervisor stops while reading it, report the rejection from the headers without a model diagnostic. Never keep or log error text. After a non-200 terminal, drop the response, and return `Ok(None)` from the next call. A 503 can come from something other than Ollama's queue, so it doesn't prove that no work ran. Ollama returns 400 for a malformed model name (see the [Ollama record](evidence/ollama.md)), but the status alone doesn't prove that every 400 was rejected before any work ran. Classifying 400s by their error text would be fragile, so they all stay `Failed`.

During the `/api/version` request in `open`, 401 and 403 return `AuthenticationFailed`, and 429 returns `RateLimited`. Any other failure, including an invalid version response, returns `TransportFailed`. The outcome is `rejected` in each case.

## Readiness

`check` sends `GET /api/version`, then `POST /api/show` for the profile's default model. It never runs inference, and the wire limit applies to each response body. If the version request fails, skip the model request and leave the model stage `Unknown`.

| Stage or capability | Result |
|---|---|
| Configuration | The runtime sets this after validating the profile. |
| Transport | `Passed` for a valid version response. `Failed` if the client can't be built, or for a connection error, an unusable response, or an HTTP error other than 401, 403, or 429. `Unknown` for those three statuses or if the credential can't be resolved. |
| Authentication | `Failed` if the credential can't be resolved or either request returns 401 or 403. Otherwise `Inapplicable` without a credential and `Unknown` with one, because a successful response doesn't prove that the server checked it. |
| Model | `Passed` if `/api/show` returns a JSON object with HTTP 200. `Failed` for the model-specific 404 described above. Otherwise `Unknown`. |
| Inference | `Unknown` |
| Native session, compaction | `Unsupported` when the version is known. Otherwise `Unknown`, because capability evidence must match a server version. |
| Structured output, image input, cancellation | `Unknown`. No capability evidence is built into the code. |

Limit the unsupported-capability evidence to the checked scope, model, and version. Set it to expire 60 seconds after it is created. Every check creates new evidence and uses it immediately, so nothing depends on a longer lifetime. If the whole check hits the startup deadline, the runtime keeps its current behavior: configuration is `Passed` and the other stages are `Unknown`.

## Implementation and verification

Write each failing test before the code that makes it pass. Run the affected tests as you go, and the full gate once at the end.

1. **Foundation.** Add `reqwest` and check its resolved features and licenses. Test endpoint normalization, rejection, and the credential loopback rule, then replace the string parser. Extract the shared decoder while keeping the existing framing tests passing. Keep the `dead_code` allowances until step 2 uses the new code.
2. **First complete request.** Build the fake peer with Tokio's `TcpListener` on `127.0.0.1:0`. It needs scripted response chunks, pauses, disconnects, captured requests, and a connection-closed signal. Use chunked encoding by default so that a disconnect is a read error, and add one case without chunked encoding or a content length. Use the peer to complete one request through `run_once`. Add the three diagnostics and change the terminal record's field. Until step 4, `open` must return `CredentialUnavailable` for every credentialed profile, so no request goes out without its credential. `check` can return its default result until step 5, but must not send requests. Test and add `Progress` merging, then register the adapter and update the `AdapterUnavailable` test.
3. **Failures and cancellation.** Add the first-poll rule and work through the frame, HTTP, and after-a-terminal tables. Drop `next()` while it waits for headers and for body data, and confirm that only one chat request is sent. Cover each cancellation point, including a received terminal whose body never ends. For the retry test, have the peer reuse the `/api/version` connection, read the chat request, and close without replying. Expect one chat request and an `uncertain` outcome. Add limit, concurrency, redirect, and proxy tests. Run proxy tests in a child process with its own environment, so parallel tests don't share changes.
4. **Credentials.** Add the public types and resolver, replacing step 2's fixed `CredentialUnavailable` result. Use synthetic secrets to test each failure and check for leaks. Run each log-capture test in its own child process, and assert that an expected record was captured before checking that secrets are absent. An empty capture must fail the test. Include a stalled lookup for both operations and checks.
5. **Readiness.** Cover the readiness table and confirm that checks never call `/api/chat`.
6. **Live tests and docs.** Run the command below, complete the checklist, and update the affected docs.

Use short real deadlines in socket tests, because Tokio's paused clock can advance while socket I/O is pending. Use signals from the peer to control ordering, not sleeps. Keep the existing scripted tests for runtime behavior that needs a controlled clock.

Use the scripted adapter with a paused clock to test both outcomes of the first-poll rule, and assert that `next()` was never polled:

- **Cancelled:** clone the operation's `stop` sender into the adapter before its task first runs. Have `open` send the stop signal and return an exchange in the same poll.
- **Deadline:** set a wall budget shorter than the startup limit, and have `open` finish exactly when it expires. `timeout_at` polls `open` before its timer, so the exchange opens and the supervisor then sees the expired deadline.

```sh
cargo test --test ollama_live -- --ignored --test-threads=1
```

Live tests use the endpoint and model in the [product scope](../product-scope.md) and [Ollama record](evidence/ollama.md). Set explicit deadlines and bounded prediction limits. Use `think: false`, except in one streamed test that leaves `think` unset. The cancellation test needs a higher limit so generation is still running when it cancels. Before the tests, use `GET /api/ps` to record whether the model is loaded, but don't unload it. Measure time to headers with a separate synthetic `/api/chat` request. The connector's `first_protocol_event` covers the `Accepted` record, so it's close to this measurement but not a direct one.

## Risks to verify

- **Cold loads.** In one planning probe, no model was loaded beforehand. The first response byte took 2.18 seconds, and Ollama reported a 2.11-second load. That fits Ollama waiting for the load, but one run doesn't prove it or set an upper limit. If loading can take longer than the default 90-second no-progress limit, record that. Callers can raise the limit in their profile. Ask the owner before changing the default.
- **Long prompts.** Ollama may also send nothing while it processes a long prompt, even when the model is loaded. The same no-progress limit applies. Planning didn't measure this, and the owner chose to leave it out of the P1-M4 live tests. Callers can raise the limit in their profile.
- **Authentication.** The reference server needs no credential, so a successful live request can't prove that bearer authentication works. Only offline tests will cover it.
- **HTTP client.** A `reqwest` or `hyper` update could change the behavior this plan relies on. Keep a test for each item under [HTTP client evidence](#http-client-evidence) marked as needing one.
- **Intermittent log-capture test.** In tracing-core 0.1.36, creating the first dispatch enables the trace level before publishing the global default. A concurrent event can register the finalization callsite in that window, look up the no-op dispatch, and cache `Interest::never()`. Publishing the default leaves that cache in place. A controlled reproduction constructed the capture dispatch, finalized a warmup operation, and then published the dispatch. The capture was empty even in a single-test run. The capture now installs its subscriber in a dedicated child process, with no concurrent test using the callsite. Twenty consecutive parallel `cargo test --lib` runs passed with the fix.
- **Server state.** Closing a connection doesn't prove that Ollama stopped. Cancelled live requests stay `uncertain` unless a valid terminal arrived first.

### HTTP client evidence

A throwaway program outside the repository tested this plan's client settings against a local peer. It used `reqwest` 0.13.5, `hyper` 1.13.0, and `hyper-util` 0.1.21, with default features off. It didn't use any `alt-ai` code, so it doesn't count toward the completion checklist.

| Observation | Needs a regression test |
|---|---|
| A send future that is created but never polled doesn't connect. | Yes, as part of the first-poll rule |
| Dropping a send that is waiting for headers, or a response mid-body, closes the connection. | Yes |
| Data sent after a pending `Response::chunk()` is dropped is returned by the next call. | Yes |
| A cut-off chunked body is a read error. Without chunked encoding or a content length, the same disconnect looks like a clean end. | Yes |
| When the peer reads a request on a reused connection and closes without replying, the request fails and isn't sent again. | Yes |
| On the target platform, `reqwest` adds only packages available under MIT or Apache-2.0. The tree's Unicode-3.0 packages were already there. | No. Check the final lockfile. |

The final dependency graph and license review are recorded in the [dependency evidence](evidence/ollama-dependencies.md). URL normalization reuses Unicode-3.0 ICU-related packages already present for JSON Schema validation.

The limit on `hyper-util` resends comes from reading the `hyper-util` 0.1.21 and `hyper` 1.12.0 source, not from this program.

## Handoff to P1-M5

The CLI adapters share the [first-poll rule](#exchange-lifecycle), record decoder, and terminal diagnostics. The [CLI credential policy](../product-scope.md#decided--ask-before-changing) uses provider-owned login or configuration.
