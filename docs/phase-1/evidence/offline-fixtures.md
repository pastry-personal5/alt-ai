# Offline fixture and acceptance inventory

Status: Active

The implementation handoff must include deterministic fixtures for protocol decoding and runtime supervision. Fixtures must use synthetic content and omit credentials.

Required fixtures:

- split JSONL/JSON-RPC records across reads
- unknown additive events and fields
- missing terminal record
- contradictory request or session identifiers
- provider error after partial output
- schema-invalid final output
- bounded queue count overflow
- bounded queue byte overflow with adjacent delta coalescing
- cancellation acknowledgement followed by terminal cancellation
- local abort without provider confirmation, classified as uncertain
- profile and workspace mismatch
- cleanup timeout with process-group supervision

Acceptance tests must also verify that diagnostics omit prompt content and credential markers, final-result retrieval is idempotent, provisional readers cannot consume the final outcome, and another session progresses while one operation overflows or cancels.
