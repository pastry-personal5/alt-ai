# P1-M1 — Research

Status: Done

Research the [1.0.0 connectors](../product-scope.md) for Qwen Code, Claude Code, Codex, and Ollama. The HTTP comparison also includes LM Studio, which is deferred. Identify the capabilities and tradeoffs that shape P1-M2.

## Scope

- Compare executable discovery, readiness and authentication probes, request settings, streaming, final output, cancellation, and error handling.
- Compare how each connector starts, continues, resumes, compacts, and clears a conversation.
- Review `~/work/gu/src-tauri/crates/agent-connectors/` for reusable design and fixtures.
- Brainstorm adjacent package capabilities, prioritize candidates, and surface open product questions.
- Compare token savings, streaming, concurrent sessions, lifecycle, turn interruption, and cleanup on the three CLI transports.
- Research Ollama as the first-version HTTP connector and retain the LM Studio comparison for later evaluation.
- Compare profile isolation, readiness evidence, execution limits, and offline test fixtures across the five connectors.
- Study token and cache accounting, context limits, history retention, and how to measure savings and recall.
- Research [CLI compatibility targets](../product-scope.md#decided--ask-before-changing), transport and version drift, and security boundaries across the five connectors.
- Compare model discovery, attachment delivery, and batch execution across the five connectors.
- Research error classification, terminal evidence, cancellation, retry, and state recovery for the 1.0.0 connectors.
- Extend the feature brainstorm and research additional capabilities for application integration and optional endpoint workloads.
- Specify the [performance timings and observed delays](../research/connector-operational-research.md#performance-metrics-and-delay-logging) to record in 1.0.0.

Connector implementation, dependency selection, and live account testing are outside this milestone.

## Research sequence

1. Inventory the prior crate's public API, process supervision, and provider adapters.
2. Cross-check provider documentation with installed CLI versions, help output, and offline protocol evidence.
3. Compare candidate Rust operations and record the tests needed before committing to a transport or public API.
4. Brainstorm features around the CLI connector baseline and assess which capabilities are worth pursuing.
5. Compare CLI runtime behavior and contrast the conversation and streaming contracts offered by local HTTP endpoints.
6. Compare operational controls and use GU's versioned recordings and fake CLI to identify offline coverage for each transport.
7. Compare context controls and usage counters by transport, then define a benchmark for cost, latency, and retained facts.
8. Probe the installed CLI versions and compare compatibility evidence, provider enforcement, and defensive verification for each transport.
9. Compare model catalogs, media capabilities, and client and provider batch workflows against installed CLI evidence.
10. Compare provider failure signals against local probes and GU fixtures, then define recovery and verification cases.
11. Gather primary-source evidence for the additional features and record candidate priorities, ownership, and verification cases.

## Completion checklist

- [x] Document [prior-art behavior and session limits](../phase-1/milestone-01-research-findings.md#prior-art).
- [x] Map [basic functions and machine-readable transports](../phase-1/milestone-01-research-findings.md#basic-functionality) for each provider.
- [x] Document [context lifecycle, compaction, clear, and provider-specific gaps](../phase-1/milestone-01-research-findings.md#context-management).
- [x] Describe a [candidate Rust interface](../phase-1/milestone-01-research-findings.md#candidate-rust-interface) and [P1-M2 verification cases](../phase-1/milestone-01-research-findings.md#evidence-and-p1-m2-verification) with evidence and limits.
- [x] Capture [feature candidates, suggested priorities, and tradeoffs](../research/feature-brainstorm.md).
- [x] Document [CLI token savings, streaming, concurrent sessions, lifecycle, turn interruption, and cleanup](../research/cli-connector-runtime-research.md).
- [x] Add [API-based connectors](../research/feature-brainstorm.md#ai-connector-feature-scope) to the feature scope and [compare Ollama and LM Studio](../research/api-connector-research.md).
- [x] Document [profiles, readiness checks, execution limits, and offline test fixtures](../research/connector-operational-research.md).
- [x] Document [token savings, context policies, and benchmark cases](../research/token-and-context-research.md).
- [x] Document [installed CLI targets and version compatibility](../research/connector-compatibility-research.md).
- [x] Document [connector trust boundaries, security controls, and defensive verification](../research/connector-security-research.md).
- [x] Document [model discovery, attachments, and batching](../research/model-discovery-attachments-and-batching.md).
- [x] Document [connector error handling and recovery](../research/connector-error-handling-research.md).
- [x] Record [additional feature candidates](../research/feature-brainstorm.md#additional-feature-candidates) and [source-backed tradeoffs and verification cases](../research/additional-connector-feature-research.md).
- [x] Review the shortlist with the project owner and record the [1.0.0 API decisions](../product-scope.md#decided--ask-before-changing) and [P1-M2 architecture plan](milestone-02-architecture-architecture.md).

The [Phase 1 plan](phase-1.md) exempts P1-M1 from milestone exit gates.
