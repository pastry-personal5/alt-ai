# P4-M1 — App connector qualification architecture

Status: Done

Use the existing public connector interfaces and verify the exact installed versions and digest with synthetic inputs.

- Run the Codex one-shot qualification cases with the restricted catalog. Promote each version and feature combination only after its acceptance case passes.
- Keep the Claude schema and literal-mention checks independent. Verify mention isolation at the HTTP boundary with a synthetic local file. Require authenticated inference for schema qualification.
- Query Ollama for the complete manifest digest and check JPEG recognition and its text result on the isolated loopback endpoint. Preserve the existing digest's qualification.
- Keep JPEG-to-PNG conversion, command permissions, and dependency selection in the downstream app's integration scope.
