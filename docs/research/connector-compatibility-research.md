# Connector compatibility research

Status: Archived

Defines compatibility targets from the installed CLIs and examines how executable, wire, settings, session, and endpoint compatibility can drift independently. It proposes evidence for supporting the current major and later versions without pinning the package to the installed patch releases.

## Reference system and scope

The reference host reports macOS **27.2.1**, **arm64**. The resolved Claude Code and Codex binaries were arm64 Mach-O executables. Qwen Code resolved to a shell launcher and ran successfully on this host. Its wrapper and runtime are both part of the installation.

| Connector | Installed version observed | CLI compatibility target | Initial transport evidence |
|-----------|----------------------------|--------------------------|----------------------------|
| Qwen Code | `0.26.4` | Major 0 and later | Version and headless flags, plus isolated ACP v1 initialization with `loadSession`. Earlier GU recordings cover headless output at 0.26.4. |
| Claude Code | `2.1.332` | Major 2 and later | Version, help, and isolated JSON auth status. GU recordings cover print-mode output at 2.1.319. |
| Codex | `0.172.0` | Major 0 and later | Version, exec flags, stdio app-server initialization, generated schema, and ephemeral thread setup. GU recordings cover exec at 0.167.0. |

These versions were observed during P1-M1. For later versions and results, see the [connector support matrix](../phase-1/evidence/README.md). Versions elsewhere in the same major and future majors are in scope for compatibility work. Verification remains per release, transport, and operation. Major zero explicitly allows public API instability under SemVer, and a future major can introduce incompatible changes. Even a patch can change behavior if a CLI surface has no stability promise. Separate version eligibility from verified compatibility. This also avoids treating prerelease builds or wrappers that print a compatible-looking version as proven. [Semantic Versioning](https://semver.org/)

Ollama is the [first-version HTTP target](../product-scope.md). Its installed client reported **0.40.3** and could not connect to a server in the probe. For deferred LM Studio, the installed `lms` binary reported CLI commit **07b7252**. These client observations do not identify API server versions. Apply API-flavor and server capability checks to the selected URL. [Ollama API introduction](https://docs.ollama.com/api/introduction) · [LM Studio REST overview](https://lmstudio.ai/docs/developer/rest)

## Compatibility layers

| Layer | Compatibility evidence | What can change independently |
|-------|------------------------|-------------------------------|
| **Host and installation** | Resolved executable and wrapper, running architecture, bounded version probe, package origin where available, actual launch environment. | GUI and shell PATH, shell wrappers and interpreter dependencies, working-directory rules, symlink updates, or host sandbox permissions. |
| **Transport and protocol** | Versioned argument or route, successful handshake and supported protocol number where available, negotiated capabilities, and evidence for required startup settings. | One-shot versus long-lived protocol, flags, JSON field casing, method names, stream framing, authentication, and experimental features. |
| **Operation** | Accepted request, correlated terminal result, cleanup or interruption evidence, and model and policy observations. | Schema support, reasoning, output limits, model aliases, session modes, automatic or manual compaction, and precise cancellation semantics. |
| **Persisted state** | Explicit-ID resume tested under the same or upgraded engine, profile, and workspace. | Saved session format, directory layout, provider migration, recovery behavior, and restored permissions. |
| **Rust package surface** | Stable caller-facing request, lifecycle, and failure semantics with test fixtures across adapters. | New provider extensions and normalized metadata. Preserve unknown diagnostic values without forcing all callers to depend on provider-specific shapes. |

### CLI surfaces

- **Qwen Code.** Version and help identify headless features. ACP negotiates its own `protocolVersion`, capabilities, and auth methods. Advertised `loadSession` establishes capability discovery. Successful authorization and replay still require a session exercise. Treat native extension fields such as compression metadata as optional and versioned. The documented generic ACP compaction event and installed Qwen extension are different wire shapes. [ACP initialization](https://agentclientprotocol.com/protocol/v1/initialization) · [ACP prompt turn](https://agentclientprotocol.com/protocol/v1/prompt-turn) · [Qwen headless](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/)
- **Claude Code.** Treat print-mode result parsing, stream-JSON input, and SDK-style bidirectional control as separately tested surfaces. Validate required flags and typed output on the installed build. The SDK is useful evidence for mechanisms such as interruption and compaction. Pin SDK documentation or source evidence to an observed CLI round trip before claiming raw wire compatibility. GU's versioned errors show why a successful-looking subtype alone is insufficient. [CLI reference](https://code.claude.com/docs/en/cli-reference) · [SDK streaming](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode)
- **Codex.** Keep exec and app-server adapters distinct at the wire boundary. Exec and app-server differ in flags and event framing. In the installed build, exec documents `--ignore-user-config`, while app-server rejected it. Generate the installed app-server schema offline and record the stable and negotiated experimental methods separately. The upstream protocol documents removed and experimental methods, so method availability and terminal behavior need independent evidence. [CLI reference](https://learn.chatgpt.com/docs/cli/reference) · [App-server protocol](https://learn.chatgpt.com/docs/app-server)

### HTTP surfaces

- **Ollama.** Native chat uses NDJSON streaming, model-specific format and generation settings, and client-owned message history. Ollama documents partial OpenAI compatibility. For example, its Responses compatibility documents stateless operation, so the existence of that route does not imply native continuation. Keep native and OpenAI-style flavor explicit and verify the particular method, terminal frame, and settings. [Chat](https://docs.ollama.com/api/chat) · [OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility)
- **LM Studio.** Native v1 chat uses named SSE events and offers `previous_response_id`. OpenAI-compatible Chat Completions has a distinct schema and state model. LM Studio's REST v0 and native v1 are separate surfaces. Probe the configured flavor's model route and use a focused capability test for chat, schema, and continuation. [REST overview](https://lmstudio.ai/docs/developer/rest) · [REST v0](https://lmstudio.ai/docs/developer/rest/endpoints) · [Stateful chat](https://lmstudio.ai/docs/developer/rest/stateful-chats) · [Compatible chat](https://lmstudio.ai/docs/developer/openai-compat/chat-completions)

## Candidate release and runtime policy

1. **Resolve and identify.** Resolve an explicit override or a captured search path to the executable that will actually be spawned. Keep raw and parsed versions, transport, host, and a lightweight binary identity for invalidation. Record the selected server and flavor separately for HTTP.
2. **Assess eligibility.** Use the major-version target above. Avoid copying the GU crate's Qwen `0.26.x`, Claude `2.1.x`, and Codex `>=0.167.0` gates as a product policy. Those checks reflected narrower adapter evidence. Versions in scope that lack evidence can carry an unverified status.
3. **Negotiate capabilities.** Identify the minimum inputs and terminal evidence for each feature. A compatibility report can distinguish supported by recorded tests, observed locally, advertised by the provider, unsupported, and unknown. Version hints can select a parser or avoid a known bad path. Verify required settings and feature support before sending a turn with that policy or assumption.
4. **Check protocol invariants.** Accept additive fields and incidental unknown events. Keep strict validation around session and request IDs, server requests requiring an answer, terminal status, effective model when required, typed errors, and output schema. EOF without the required terminal is an incomplete operation. A success response that conflicts with a failure signal needs adapter-specific resolution.
5. **Handle changes.** Invalidate cached observations after executable replacement, profile revision, worker restart, server change, or a contradictory response. Report a missing capability with its name and detected version. Prefer a caller-chosen fallback when it changes capabilities, egress, sandbox, persistence, or model. Resume and state-changing retries require evidence about whether the previous request was applied.

An upgrade may change policy defaults without changing an event shape. Verify the effective operation profile when the API reports it. On a policy mismatch or an unknown critical field, fail the affected operation. Optional presentation metadata can still be omitted without disabling an otherwise verified request path. See [security research](connector-security-research.md) for what to verify.

## Verification matrix

| Dimension | Offline contract cases | Version-pinned verification |
|-----------|------------------------|-----------------------------|
| Version and startup | Version suffixes and stderr, missing wrappers or interpreter, executable replacement, unknown later major, optional flags absent | Exact installed versions first. Add representative older releases from the same major, later stable releases as available, and new majors. Test direct and app-launched environments where relevant. |
| Streams and schema | Additive fields and events, split Unicode, truncated records and EOF, duplicate or conflicting terminal status, explicit unsupported capability | Text with and without streaming, valid and failed schema responses, auth or quota errors, cancellation, and protocol-only readiness for each transport. |
| State and permission | Stale and mismatched handles, absent effective settings, downgrade rejected, post-acceptance disconnect and ambiguous retry | Resume a disposable transcript after supported upgrades and record whether settings or state drift. Validate security profile and session isolation per supported transport. |
| HTTP endpoints | Wrong flavor or successful but mismatched route, unavailable model, changed frame and auth behavior | Native and compatibility flavors on separately identified server versions. Verify JSON Schema, streaming terminators, effective model, and context settings with a synthetic local request. |

Use the [operational research](connector-operational-research.md#offline-test-fixtures) fixture layers. An automated upgrade run can compare a fresh version probe, sanitized schema or records, and the known contract. Real traces should remain pinned to the version, platform, transport, and options that produced them. A local compatibility probe should avoid sending prompts or starting optional plugins. Authenticated inference and persistence checks belong in a separate evidence tier.

## Evidence limits

The local CLI and host checks above used the installed versions. Earlier GU recordings and the [CLI runtime research](cli-connector-runtime-research.md) supply additional versioned examples. No alternate executables were installed. This study did not verify later majors, other historical releases, session migrations, or live HTTP servers.
