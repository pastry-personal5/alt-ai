# Documentation index

Status: Active

Find current support, architecture, and implementation plans here. See [AGENTS.md](../AGENTS.md#documentation) for documentation rules.

## Using alt-ai

| Doc | What it covers |
|---|---|
| [User guide](user-guide.md) | Connector setup, text and streaming examples, caveats, and security warnings. |
| [Canonical connector names](connector-names.md) | Built-in connector names, Rust IDs, and configuration variants. |
| [Troubleshooting guide](troubleshooting-guide.md) | Readiness, configuration errors, request failures, and streaming diagnostics. |
| [v1.0.0 release notes](releases/v1.0.0.md) | v1.0.0 release notes covering highlights, tested configurations, install, limitations, and verification. |
| [v1.2.0 release notes](releases/v1.2.0.md) | v1.2.0 release notes covering breaking change, new profiles, tested configurations, install, and verification. |
| [v1.2.1 release notes](releases/v1.2.1.md) | v1.2.1 release notes covering CLI profile behavior changes, dependency update, install, and verification. |
| [v2.0.0 release notes](releases/v2.0.0.md) | Model selection migration, capability inspection, qualified connector features, and installation. |
| [v5.0.0 release notes](releases/v5.0.0.md) | oMLX connector, local Ollama image formats, installed connector versions, and installation. |
| [v5.1.0 release notes](releases/v5.1.0.md) | oMLX image input, `Part::heif`, and installation. |
| [v5.1.1 release notes](releases/v5.1.1.md) | Dependency update and installation. |
| [v5.2.0 release notes](releases/v5.2.0.md) | Same-major version qualification, requalified connectors, and installation. |
| [v5.4.0 release notes](releases/v5.4.0.md) | oMLX structured output, same-major oMLX and Ollama versions, and installation. |
| [v6.0.0 release notes](releases/v6.0.0.md) | Opt-in oMLX thinking, migration, and installation. |
| [v6.1.0 release notes](releases/v6.1.0.md) | Per-request reasoning controls and installation. |
| [v6.2.0 release notes](releases/v6.2.0.md) | oMLX generation settings, warm-up, typed failures, and installation. |
| [v6.4.0 release notes](releases/v6.4.0.md) | Live and WAV transcription, connector fixes and installation. |
| [v6.5.0 release notes](releases/v6.5.0.md) | File transcription prompts and installation. |
| [v5.3.0 release notes](releases/v5.3.0.md) | Still WebP input on Codex and Ollama, and installation. |

## Project and contributing

| Doc | What it covers |
|---|---|
| [Glossary](glossary.md) | Terminology for alt-ai code and documentation. |
| [Product scope](product-scope.md) | Product decisions, reference platform, release scope, and tool policy. |
| [Architecture](architecture.md) | Public API, module boundaries, request lifecycle, and trust boundaries. |
| [Roadmap](roadmap.md) | Phase order and status. |
| [Phase 1 plan](phase-1/phase-1.md) | Milestone order, status, prerequisites, and exit gates. |
| [Phase 2 plan](archive/phases/phase-2/phase-2.md) | Model discovery, backend capabilities, exit criteria, and milestones. |
| [Phase 3 plan](archive/phases/phase-3/phase-3.md) | Qualification and publication of v2.0.0. |
| [Phase 3 changelog](archive/phases/phase-3/changelog.md) | Owner decisions for the release. |
| [P3-M1 release overview](archive/phases/phase-3/milestone-01-v2-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P3-M1 release architecture](archive/phases/phase-3/milestone-01-v2-release-architecture.md) | Candidate, package verification, and GitHub publication sequence. |
| [Phase 4 plan](archive/phases/phase-4/phase-4.md) | Installed connector and local model compatibility. |
| [Phase 4 changelog](archive/phases/phase-4/changelog.md) | Owner decision for the installed Qwen JPEG path. |
| [P4-M1 app connector qualification overview](archive/phases/phase-4/milestone-01-app-connector-qualification-overview.md) | Scope, owner decision, and completion checklist. |
| [P4-M1 app connector qualification architecture](archive/phases/phase-4/milestone-01-app-connector-qualification-architecture.md) | Proof required before enabling installed builds. |
| [Phase 5 plan](archive/phases/phase-5/phase-5.md) | Image file input goal, milestone order, and exit criteria. |
| [Phase 5 changelog](archive/phases/phase-5/changelog.md) | Owner decisions and plan changes for Phase 5. |
| [P5-M1 HEIF image input overview](archive/milestone-01-heif-image-input-overview.md) | Current JPEG support, HEIF and HEIC scope, and completion checklist. |
| [P5-M1 HEIF image input architecture](archive/milestone-01-heif-image-input-architecture.md) | Delivery options, runtime admission, capability inspection, and verification. |
| [P5-M1 image format findings](archive/phases/phase-5/milestone-01-heif-image-input-findings.md) | JPEG, HEIF, and HEIC disposition and qualification evidence by backend. |
| [oMLX features and connections](research/omlx-features-and-connections.md) | Versioned P5-M2 research snapshot and connector implications. |
| [oMLX speech transcription](research/omlx-speech-transcription.md) | Transcription routes in oMLX 0.8.9, streaming behavior, and alt-ai gaps. |
| [Transcription context and vocabulary](research/transcription-context.md) | File prompt support, the realtime protocol gap, and how to measure recognition of names. |
| [P5-M2 oMLX connector overview](archive/milestone-02-omlx-connector-overview.md) | Local endpoint, connector scope, and completion checklist. |
| [P5-M2 oMLX connector architecture](archive/milestone-02-omlx-connector-architecture.md) | Model discovery, chat protocol, admission, and qualification. |
| [P5-M4 oMLX image input overview](archive/phases/phase-5/milestone-04-omlx-image-input-overview.md) | Qualified oMLX image formats, layout, and completion checklist. |
| [P5-M14 oMLX thinking overview](archive/phases/phase-5/milestone-14-omlx-thinking-overview.md) | Opt-in scope and completion checklist. |
| [P5-M14 oMLX thinking architecture](archive/phases/phase-5/milestone-14-omlx-thinking-architecture.md) | Request encoding and verification. |
| [P5-M15 v6.0.0 release overview](archive/phases/phase-5/milestone-15-v6-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M16 relaxed one-shot qualification](archive/phases/phase-5/milestone-16-relaxed-one-shot-overview.md) | Opt-in admission of requests without exact qualification. |
| [P5-M13 v5.4.0 release overview](archive/phases/phase-5/milestone-13-v5-4-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M12 structured output overview](archive/phases/phase-5/milestone-12-structured-output-overview.md) | Structured output disposition by connector, oMLX admission, and completion checklist. |
| [P5-M11 v5.3.0 release overview](archive/phases/phase-5/milestone-11-v5-3-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M10 WebP input overview](archive/phases/phase-5/milestone-10-webp-input-overview.md) | WebP disposition by backend, admitted scopes, and completion checklist. |
| [P5-M9 Ollama PNG digest overview](archive/phases/phase-5/milestone-09-ollama-png-digest-overview.md) | PNG on the earlier Qwen digest, live checks, and completion checklist. |
| [P5-M8 v5.2.0 release overview](archive/phases/phase-5/milestone-08-v5-2-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M7 connector requalification overview](archive/phases/phase-5/milestone-07-connector-requalification-overview.md) | Same-major version qualification, live requalification, and completion checklist. |
| [P5-M6 v5.1.1 release overview](archive/phases/phase-5/milestone-06-v5-1-1-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M5 v5.1.0 release overview](archive/phases/phase-5/milestone-05-v5-1-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M3 v5.0.0 release overview](archive/phases/phase-5/milestone-03-v5-release-overview.md) | Release scope, completion checklist, and verification record. |
| [P5-M3 v5.0.0 release architecture](archive/phases/phase-5/milestone-03-v5-release-architecture.md) | Candidate, package verification, and GitHub publication sequence. |
| [Phase 6 plan](phase-6/phase-6.md) | Active phase, scope, and owner approval requirement. |
| [Phase 6 changelog](phase-6/changelog.md) | Owner decisions and plan changes for Phase 6. |
| [P6-M1 reasoning effort overview](phase-6/milestone-01-reasoning-effort-overview.md) | Scope and completion checklist for explicit thinking controls. |
| [P6-M1 reasoning effort architecture](phase-6/milestone-01-reasoning-effort-architecture.md) | Provider options, native controls, and verification. |
| [P6-M2 oMLX application readiness overview](phase-6/milestone-02-omlx-app-readiness-overview.md) | Findings, scope, owner decisions, and completion checklist. |
| [P6-M2 oMLX application readiness architecture](phase-6/milestone-02-omlx-app-readiness-architecture.md) | Control replies, diagnostics, generation settings, warm-up, and buddi handoff. |
| [P6-M2 oMLX application readiness execution plan](phase-6/milestone-02-omlx-app-readiness-execution-plan.md) | Ordered test-first tasks and stop conditions. |
| [P6-M3 oMLX live transcription overview](phase-6/milestone-03-omlx-live-transcription-overview.md) | Scope, owner decisions, and completion checklist. |
| [P6-M3 oMLX live transcription architecture](phase-6/milestone-03-omlx-live-transcription-architecture.md) | Public API, WebSocket exchange, long sessions, and outcomes. |
| [P6-M3 oMLX live transcription execution plan](phase-6/milestone-03-omlx-live-transcription-execution-plan.md) | Server probe, ordered test-first tasks, and live checks. |
| [P6-M4 oMLX file transcription overview](phase-6/milestone-04-omlx-file-transcription-overview.md) | Scope, proposed decisions, and completion checklist. |
| [P6-M4 oMLX file transcription architecture](phase-6/milestone-04-omlx-file-transcription-architecture.md) | File API, multipart upload, streamed outcomes, and execution sequence. |
| [P6-M5 transcription context overview](phase-6/milestone-05-transcription-context-overview.md) | File prompt scope, realtime prerequisite, and completion checklist. |
| [P6-M5 transcription context architecture](phase-6/milestone-05-transcription-context-architecture.md) | File options, multipart encoding, and proposed realtime prompt protocol. |
| [Development process](development-process.md) | Phase and milestone status, plan formats, and completion criteria. |
| [Contribution guide](contribution-guide.md) | Rust setup, Cargo validation, and commit conventions. |

## Connector evidence

| Doc | What it covers |
|---|---|
| [Connector support matrix](phase-1/evidence/README.md) | Baseline text, model discovery, and optional capability qualification. |
| [Ollama evidence](phase-1/evidence/ollama.md) | Native chat probes and relevant patterns from the existing local Ollama adapter. |
| [Ollama dependency evidence](phase-1/evidence/ollama-dependencies.md) | Exact lockfile versions, target features, and license expressions verified for P1-M4. |
| [Qwen Code evidence](phase-1/evidence/qwen-code.md) | Qwen Code transport probes and capability scope. |
| [Claude Code evidence](phase-1/evidence/claude-code.md) | Claude print-mode probes and capability scope. |
| [Codex evidence](phase-1/evidence/codex.md) | Codex App Server probes and capability scope. |
| [P1-M7 optional capability evidence](phase-1/evidence/optional-capabilities.md) | Qualified schema, PNG, and retained-session scopes and disabled candidates. |
| [Offline fixture inventory](phase-1/evidence/offline-fixtures.md) | Deterministic tests and sanitized fixtures for the runtime and connectors. |

## Phase 2 plans, findings, and proposals

| Doc | What it covers |
|---|---|
| [Phase 2 changelog](archive/phases/phase-2/changelog.md) | Owner decisions and changes to the Phase 2 plan. |
| [P2-M1 model discovery overview](archive/phases/phase-2/milestone-01-model-discovery-overview.md) | Scope and completion checklist for `Client::list_models`. |
| [P2-M1 model discovery architecture plan](archive/phases/phase-2/milestone-01-model-discovery-architecture.md) | Public types and how each connector lists models. |
| [P2-M2 model selection overview](archive/phases/phase-2/milestone-02-model-selection-overview.md) | Owner decisions, verification evidence, provider turn counts and completion checklist. |
| [P2-M2 model selection architecture plan](archive/phases/phase-2/milestone-02-model-selection-architecture.md) | API migration, selected-model evidence, request matching and session identity. |
| [P2-M3 capability inspection overview](archive/phases/phase-2/milestone-03-backend-capabilities-overview.md) | Owner decisions, scope, completion checklist and live inspection results. |
| [P2-M3 capability inspection architecture plan](archive/phases/phase-2/milestone-03-backend-capabilities-architecture.md) | Public contract, support rules, application policy, connector inspection and acceptance cases. |
| [P2-M4 capability experiments overview](archive/phases/phase-2/milestone-04-capability-experiments-overview.md) | Prerequisites, evidence dispositions and completion checklist for the live experiments. |
| [P2-M4 capability experiments architecture plan](archive/phases/phase-2/milestone-04-capability-experiments-architecture.md) | Combined Codex recognition, retention candidates and paired measurements. |
| [P2-M4 capability experiments findings](archive/phases/phase-2/milestone-04-capability-experiments-findings.md) | Live qualification results and paired performance measurements. |
| [P2-M3 application permission controls](research/application-permission-controls.md) | Desktop app workflows, sandbox boundaries, task modes, tool permissions and approval options across six profiles. |
| [P2-M3 prompt injection defenses](research/prompt-injection-defenses.md) | Separate private and public work, constrain actions and test both protection and task completion. |
| [P2-M4 sessions and inference performance](research/session-retention-and-inference-performance.md) | Retention experiments and paired benchmarks for latency, throughput and recall. |

## Phase 1 milestone records

| Doc | What it covers |
|---|---|
| [Phase 1 changelog](phase-1/changelog.md) | Owner decisions and changes to the Phase 1 plan. |
| [P1-M1 research overview](phase-1/milestone-01-research-overview.md) | Research scope, sequence, and completion checklist. |
| [P1-M2 architecture overview](phase-1/milestone-02-architecture-overview.md) | Architecture scope, sequence, live verification gate, and completion checklist. |
| [P1-M2 architecture plan](phase-1/milestone-02-architecture-architecture.md) | Selected transports, terminal evidence, dependency candidates, and the scaffolding handoff. |
| [P1-M3 scaffolding overview](phase-1/milestone-03-scaffolding-overview.md) | Scope, sequence, and completion checklist for the Rust scaffold. |
| [P1-M3 scaffolding architecture plan](phase-1/milestone-03-scaffolding-architecture.md) | Crate, runtime, offline verification, and the Ollama handoff. |
| [P1-M4 Ollama overview](phase-1/milestone-04-ollama-overview.md) | Scope, sequence, and completion checklist for the first production connector. |
| [P1-M4 Ollama architecture plan](phase-1/milestone-04-ollama-architecture.md) | Ollama exchange, HTTP and credential rules, outcome mapping, and verification. |
| [P1-M6 Codex overview](phase-1/milestone-06-codex-app-server-overview.md) | Scope, prerequisites, sequence, and completion checklist for the Codex connector. |
| [P1-M6 Codex architecture plan](phase-1/milestone-06-codex-app-server-architecture.md) | Codex connector, warm pool, tool policy, and implementation tasks. |
| [P1-M5 CLI connectors overview](phase-1/milestone-05-cli-connectors-overview.md) | Shared CLI supervision and independent Claude Code text qualification. |
| [P1-M5 CLI connectors architecture plan](phase-1/milestone-05-cli-connectors-architecture.md) | Shared CLI supervision, provider launch and outcomes, and tool-policy proof criteria. |
| [P1-M7 native sessions overview](phase-1/milestone-07-native-sessions-overview.md) | Scope, prerequisites, and completion checklist for native sessions and verified optional capabilities. |
| [P1-M7 native sessions architecture plan](phase-1/milestone-07-native-sessions-architecture.md) | Connector candidates, session lifecycle, structured output, image input, and live qualification. |
| [P1-M11 Qwen ACP text overview](phase-1/milestone-11-qwen-acp-text-overview.md) | Stock ACP text scope and independent qualification checklist. |
| [P1-M11 Qwen ACP text architecture](phase-1/milestone-11-qwen-acp-text-architecture.md) | Launch policy, client permission handling, ACP exchange, and text verification. |
| [P1-M12 Claude Code text-only disposition](phase-1/milestone-12-cli-tool-qualification-overview.md) | Tool deferral, completion checklist, and release handoff. |
| [P1-M13 refactoring overview](phase-1/milestone-13-refactoring-overview.md) | Scope, compatibility checks, documentation deliverables, and completion evidence. |
| [P1-M13 refactoring architecture](phase-1/milestone-13-refactoring-architecture.md) | Connector ownership, API migration, implementation tasks, and documentation handoffs. |
| [P1-M14 Claude tools and hooks overview](phase-1/milestone-14-claude-managed-tools-overview.md) | Opt-in scope, qualification, and handoff. |
| [P1-M14 Claude tools and hooks architecture](phase-1/milestone-14-claude-managed-tools-architecture.md) | Claude-managed policy, profile selection, and verification. |
| [P1-M8 release qualification overview](phase-1/milestone-08-release-qualification-overview.md) | 1.0.0 scope, prerequisites, release gates, and completion checklist. |
| [P1-M8 release qualification architecture plan](phase-1/milestone-08-release-qualification-architecture.md) | Candidate identity, compatibility matrix, timing checks, package verification, and GU handoff. |
| [P1-M9 GU parity and cutover overview](phase-1/milestone-09-gu-parity-cutover-overview.md) | Scope, owner decisions, and completion checklist for switching GU to alt-ai. |
| [P1-M9 GU parity and cutover architecture plan](phase-1/milestone-09-gu-parity-cutover-architecture.md) | GU baseline, parity matrix, sync bridge, mappings, conditional alt-ai changes, and cutover sequence. |
| [P1-M10 BU Ollama migration overview](phase-1/milestone-10-bu-ollama-migration-overview.md) | Scope, owner decisions, and acceptance checklist for BU’s migration. |
| [P1-M10 BU Ollama migration architecture plan](phase-1/milestone-10-bu-ollama-migration-architecture.md) | BU baseline, connector gaps, worker integration, verification, and rollback. |
| [P1-M15 security hardening overview](phase-1/milestone-15-security-hardening-overview.md) | Review findings, owner decisions, scope, and completion checklist for the 1.2.1 hardening. |
| [P1-M15 security hardening architecture plan](phase-1/milestone-15-security-hardening-architecture.md) | CLI profile checks, affected modules, and release sequencing. |

## Archived research and design

| Doc | What it covers |
|---|---|
| [JPEG, HEIF, and HEIC backend input](research/jpeg-heif-heic-backend-input.md) | Backend format support, connector gaps, and local conversion feasibility. |
| [P2-M2 backend comparison](research/backend-capabilities.md) | Snapshot of six profiles, recognition evidence, switches and improvement ideas. |
| [P2-M3 web search comparison](research/web-search-capabilities.md) | Search availability on six profiles, provider limits and evidence of tool execution. |
| [P1-M12 CLI tool qualification architecture](archive/milestone-12-cli-tool-qualification-architecture.md) | Superseded design for Claude tool admission, launch policy, wire handling, and live qualification. |
| [P1-M6 Codex findings](phase-1/milestone-06-codex-app-server-findings.md) | Pre-qualification startup, MCP, filesystem, web search, and process reuse results for Codex App Server. |
| [P1-M6 Codex design notes](archive/milestone-06-codex-app-server-design-notes.md) | Earlier design rationale and the CLI supervision handoff. |
| [Feature brainstorm](research/feature-brainstorm.md) | Candidate features, priorities, and open product questions for the Rust package. |
| [Additional connector feature research](research/additional-connector-feature-research.md) | Stream delivery, request preparation, result provenance, evaluation, residency, embeddings, and response reuse. |
| [CLI connector runtime research](research/cli-connector-runtime-research.md) | Token use, streaming, concurrent sessions, turn interruption, and cleanup. |
| [API-based connector research](research/api-connector-research.md) | HTTP interfaces, streaming, and history for first-version Ollama and deferred LM Studio. |
| [Connector operational research](research/connector-operational-research.md) | Profiles, readiness evidence, execution limits, and offline fixtures across CLI and HTTP connectors. |
| [Token savings and context management](research/token-and-context-research.md) | Context accounting, provider behavior, retention policies, and a savings and recall benchmark. |
| [Connector compatibility research](research/connector-compatibility-research.md) | Installed CLI targets, version and protocol drift, endpoint flavors, and verification matrix. |
| [Connector security research](research/connector-security-research.md) | Trust boundaries, provider permissions, credentials, HTTP data flow, and defensive tests. |
| [Connector error handling research](research/connector-error-handling-research.md) | Provider failure evidence, typed outcomes, cancellation, retry, and reconciliation for 1.0.0. |
| [Model discovery, attachments, and batching](research/model-discovery-attachments-and-batching.md) | Model and capability catalogs, media delivery, and client-scheduled and provider-hosted batch workflows. |
| [P1-M1 research findings](phase-1/milestone-01-research-findings.md) | Prior art, provider interfaces, context lifecycle, and evidence for P1-M2. |
