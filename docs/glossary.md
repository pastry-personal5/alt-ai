# Glossary

Status: Active

Defines terms used in alt-ai code, rustdoc, and documentation.

| Term | Meaning and usage |
|---|---|
| Provider | The AI product or service. `Provider` identifies it and `ProviderOptions` selects its request options. |
| Connector | A built-in integration with a provider over one protocol. Use `ConnectorId` for its identity and `Connector` for the private integration trait. Replace “adapter” and identity uses of “route” or “transport.” |
| Client | The public entry point for readiness, discovery, capability inspection, requests, and sessions. |
| Transport | The I/O layer or the readiness stage that checks transport compatibility. |
| Profile and scope | Caller configuration for a connector, and the identity derived from its resolution for evidence, sessions, and worker reuse. |
| Request, operation, and turn | Caller input, the in-flight handle, and a provider-side prompt-and-response cycle, respectively. |
| Managed tools and prompt commands | Claude profile opt-ins. With managed tools, Claude Code's administrator policy chooses tools and hooks; with prompt commands, prompts can include `@` mentions and slash commands. Tools-off is the default. |
| Exchange and wire record | Connector conversation with the provider and a bounded protocol unit handled by the transport. Keep provider-defined framing and field names in protocol descriptions. |
| Connector event and event | A connector's report to the runtime and the public update delivered by `EventStream`, respectively. |
| Outcome and diagnostic | The final operation report and a sanitized typed reason attached to it. `Operation::result` returns an `Outcome`. |
| Capability, evidence, and qualification | Optional supported behavior, scope-bound proof, and the live checks that establish it. |
| Inspection, request shape, and support | `Client::capabilities` observes one model without sending content. A `RequestShape` describes a request's roles, part kinds and options. `Support` is the report's answer for that shape. |
| Model discovery | `Client::list_models` returns connector-reported model IDs, optional display names, and available reasoning choices. |
| Access | What a profile lets the backend reach, as configured. `Profile::access` describes it locally. |
| Allowed tools | Tool names authorized by an alt-ai profile. Use “allowlist” where it names a provider mechanism or other list. |
| Native session | Provider conversation state represented in alt-ai by a `Session` and, where supported, an opaque `SessionHandle`. |
