# Additional connector feature research

Status: Archived

This follow-up to the [feature brainstorm](feature-brainstorm.md#additional-feature-candidates) examines seven ways to make connectors easier to integrate or use for additional workloads. Each candidate includes provider or prior-art evidence, an ownership proposal, and a verification case.

## Priorities for owner review

| Priority | Candidates | Why |
|----------|------------|-----|
| Review in P1-M2 | Bounded stream delivery, request preview and strict requirements, result provenance | These affect the stream, request, and result contracts that the first applications would adopt. A preview can start as internal validation until a caller needs to inspect it. |
| Validate with a first consumer | Application evaluation runner, Ollama residency inspection and warmup, text embeddings | A small external evaluation experiment or an Ollama capability probe can show whether a public API earns its upkeep. |
| Keep application-owned initially | Exact response reuse | The caller can determine whether a previous result is still valid for a source document and whether it can be shared. |

## Bounded stream delivery

The operational research covers buffer limits. This proposal defines what the application sees at those limits. Reactive Streams treats bounded buffering as a design requirement for asynchronous delivery. A bounded Tokio channel illustrates a common mechanism and its tradeoff. Once full, a send waits for the receiver. With a shared CLI process, applying that wait at the transport reader could stall unrelated sessions and delay control or terminal messages. That risk follows from the multiplexing design and needs a fixture. [Execution limits](connector-operational-research.md#execution-limits) · [Reactive Streams](https://www.reactive-streams.org/) · [Tokio bounded channels](https://docs.rs/tokio/latest/tokio/sync/mpsc/)

Consider per-turn limits on queued event count and bytes, with terminal and control delivery independent of the provisional-event backlog. Adjacent text deltas could coalesce within the byte cap if the adapter preserves their concatenation and order. If the cap is still exceeded, expose a delivery gap and preserve the independently bounded final result when available. For lossless consumption, consider a per-turn failure and cleanup path on sustained overflow. Define the behavior when a receiver disappears and make cancellation observable even when the provisional queue is full.

**Verify.** Pause one subscriber while a shared fake CLI interleaves another session's deltas and a terminal event. Check bounded memory, delivery of the other session, explicit overflow, and terminal retrieval. Repeat with an HTTP reader and with cancellation during overflow.

## Request preview and strict requirements

Preflight establishes profile readiness. Request preparation would examine a specific request against that profile. Qwen Code can distinguish model routes by model ID, base URL, and protocol. Claude Code exposes both a model selector and an explicit fallback model flag. Codex App Server accepts per-turn overrides such as the model and working directory. Ollama exposes the model name in a chat response. These surfaces give adapters different evidence about the selected route and inherited settings. [Qwen model providers](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/model-providers/) · [Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference) · [Codex App Server](https://learn.chatgpt.com/docs/app-server) · [Ollama chat API](https://docs.ollama.com/api/chat)

Consider a preparation result that lists the selected profile revision, intended route, known session overrides, input sizes and types, output enforcement, and capabilities that remain unknown. Let a caller require a known property, such as native schema enforcement, and receive an early error if evidence is insufficient. Check observations after dispatch when the transport reports them. A reported model mismatch can invalidate the requested output contract after data has already been sent. A caller that requires a specific data destination needs sufficient pre-dispatch evidence and must authorize any fallback.

**Verify.** Prepare a synthetic schema request with a strict requirement against an unsupported adapter, and assert zero dispatches. Change the profile revision between preview and dispatch and check that validation runs again or rejects the stale preparation. In a separate fixture, return an unexpected reported model and keep the requested and observed values available.

## Result provenance

OpenTelemetry's GenAI conventions define distinct request and response model attributes, response identifiers, and finish reasons. They treat message content as opt-in. Codex documents thread and turn identifiers, while Ollama's chat response supplies a model name and finish reason. These fields support correlation at different scopes, and the evidence for the exact model revision can be missing. [OpenTelemetry GenAI spans](https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/gen-ai-spans.md) · [Codex App Server](https://learn.chatgpt.com/docs/app-server) · [Ollama chat API](https://docs.ollama.com/api/chat)

Consider returning a small record with a connector operation ID, profile revision, transport or CLI version where known, requested and reported model, output validation result, and native IDs when available. Record the scope of each native ID. Let the caller associate its own prompt and schema revisions. Use the existing timing logs for elapsed time and outcomes. Return detailed correlation references to the caller and keep high-cardinality IDs out of aggregate metric labels. Keep prompts, credentials, and provider-specific payloads out of default logs. [Timing logs](connector-operational-research.md#performance-metrics-and-delay-logging)

**Verify.** Feed fixtures with missing response model metadata, repeated native IDs across profiles, and a mismatched reported model. Check that the caller can still correlate the operation, missing fields remain unknown, and sentinel content and credentials are absent from logs.

## Application evaluation runner

HELM evaluates models across scenarios using multiple metrics. OpenAI's eval guide similarly defines datasets and testing criteria as independent inputs. Applied here, the pattern would help catch a provider upgrade that keeps the connector protocol working while reducing extraction accuracy or increasing latency. These sources describe evaluation designs and do not establish performance for the target connectors. [HELM paper](https://arxiv.org/abs/2211.09110) · [OpenAI evaluation guide](https://developers.openai.com/api/docs/guides/evals)

Start with a caller-owned dataset and exact checks for required fields, normalization, and ambiguous samples with explicit expected handling. Keep offline transport fixtures for wire behavior. Use fresh sessions for independent live cases and record the model and profile evidence that is available. Compare field accuracy among accepted outputs alongside the full run's rejection, incomplete, and failure rates, elapsed time, and reported usage. Keep the dataset, scoring, and baseline promotion policy in the caller or repository development tooling until several consumers need the same contract.

**Verify.** Use a synthetic invoice with a schema-valid but incorrect total, a malformed response, and a correct response. Check separate reporting for domain accuracy, output validation, and transport completion. Run the same dataset offline against fixed fixture responses before any authorized live comparison.

## Ollama residency inspection and warmup

Ollama documents preloading and unloading through a generation request and retention through `keep_alive`. Its running-model endpoint reports currently loaded models, expiry, and memory-related fields. Chat reports load duration separately. Because the daemon manages shared capacity, a residency snapshot can change before the next request. Preloading can also make competing requests wait when memory is limited. [Ollama local FAQ](https://docs.ollama.com/faq) · [Running models](https://docs.ollama.com/api/ps) · [Ollama chat API](https://docs.ollama.com/api/chat)

Consider a read-only residency query first, with explicit warmup as an optional operation if an application needs predictable first-turn latency. Keep the lifetime finite and caller-selected. Separate the observed load state from readiness and session state. Leave eviction and service-wide memory policy with the daemon operator.

**Verify.** Mock snapshots before and after an expiry. Compare repeated cold and warm first-text latency and reported load duration on the reference Mac, holding the prompt, model, and context configuration fixed. Include a competing model request to measure the memory tradeoff.

## Text embeddings

Ollama's `/api/embed` accepts text or a list of texts, supports requesting vector dimensions, and defaults to allowing truncation of overlong input. The response includes model identity and a nested vector list. The batching study covers multi-input requests generally. This proposal covers the additional contract needed by a vector consumer. [Batching study](model-discovery-attachments-and-batching.md#batching) · [Ollama embeddings API](https://docs.ollama.com/api/embed)

Consider a separate, stateless embedding capability on the Ollama adapter. Use explicit truncation policy and prefer rejection for indexing workflows that expect full input coverage. Check result count, finite values, and consistent dimensions. Confirm positional mapping on supported Ollama versions before relying on it for multi-input work. Let the caller namespace its index by model identity and dimensions, and handle reindexing on a model change. Keep document chunking, indexing, and similarity search with the application.

**Verify.** Feed short, distinct inputs individually and as a group and confirm positional correspondence within a numeric tolerance. Exercise oversized input, mismatched result count, mixed vector dimensions, and configured dimensions that the server cannot provide.

## Exact response reuse

Provider prompt caching reuses inference work on a matching input prefix and still generates a response. Reusing a previously generated application result is a different operation. HTTP caching offers analogous concepts for matching and freshness, while the application must define equivalence for inference requests and data that can change outside the request. [OpenAI prompt caching](https://developers.openai.com/api/docs/guides/prompt-caching) · [RFC 9111](https://www.rfc-editor.org/rfc/rfc9111.html)

Consider reuse for an opt-in, stateless, tool-free application workflow. The caller would match source revisions, prompt and schema revisions, model or profile revision, settings, and the caller's authorization scope. It would cache only complete, validated results within a defined freshness window and identify a reused result in downstream records. If any relevant dependency cannot be identified, dispatch normally. Leave retention, eviction, and invalidation with the owner of the application data.

**Verify.** Use a synthetic extraction cache and vary the source revision, profile revision, schema, and caller identity independently. Each variation should force a fresh request. Expired and partial entries should also miss, and a hit should report zero new provider calls.

## Evidence limits and decisions

Provider behavior here comes from documentation and the previous local findings. The proposed contracts and verification cases are design hypotheses. Installed-version behavior, memory and latency impact, model equality checks, and live evaluation results remain to be verified. The [product scope](../product-scope.md) records the resulting release decisions. [P1-M1 research overview](../phase-1/milestone-01-research-overview.md)
