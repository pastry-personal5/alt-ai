# Prompt injection defenses for applications using alt-ai

Status: Proposal

Keep document review, image recognition, search, retained conversations and reviewed edits useful even when a model follows instructions embedded in its input. This proposal builds on [application permission controls](application-permission-controls.md) for P2-M3. It draws on existing connector evidence and research reviewed on 2026-12-12, with no new provider probes.

## What to block

A file can influence an answer. It must never grant permission to read another file, send a query, change a destination, save a preference or apply an edit. Make those decisions in the trusted app and enforce them at the point where the action occurs.

There is no reliable test for every injected instruction. [NCSC](https://www.ncsc.gov.uk/blog-post/prompt-injection-is-not-sql-injection) recommends designing for a model that can be misled. [OWASP](https://genai.owasp.org/llmrisk/llm01-prompt-injection/) includes images and external content in this threat. The goal is to block unauthorized effects and disclosures even if the model produces a convincing but wrong answer. Accuracy, manipulation of a reviewer and provider-side retention remain separate risks.

### Two questions about every input

| Question | Rule for the app |
|---|---|
| Who may authorize the action? | Only trusted application policy and authenticated user choices within that policy. Free-form prompts express intent. Files, images, websites, model replies, tool metadata and recalled messages carry no authority. |
| Where may the data go? | Record the permitted destinations for each input, including model services, search, local display, storage and export. Treat unknown content as private by default. Public material can still contain hostile instructions. |

An answer, extract, summary or proposed search term inherits the restrictions of the inputs that could have influenced it. For mixed inputs, allow only destinations authorized for **all** of them. Keep these decisions outside the model. Summarizing, changing models, passing a schema check or compacting history cannot make private data public. Moving selected information to a new destination needs a separate, explicit release by someone authorized to do so.

## Recommended workflow

Consider a user asking “Check the public date in this private draft and suggest a correction.” A single turn with private files and web search leaves the application unable to review every outgoing query. Use a fixed sequence instead.

| Step | What the model receives | What it can do | What stays blocked |
|---|---|---|---|
| 1. Choose the task | Nothing yet | The app records the selected document, destination, public topic, budget and requested output in trusted UI. | Document text cannot choose tools, a profile or the next action. |
| 2. Research publicly | A user-entered public topic or a preapproved public lookup. Use a fresh conversation and a clean workspace with no file grant. | Codex may use [cached search](web-search-capabilities.md). Return findings for review. | No draft, draft-derived query, prior transcript, retained handle or private folder. If exact outbound queries must be approved, withhold provider-managed search because it can rewrite them. |
| 3. Compare privately | The selected text and relevant findings, both treated as data. Use a fresh tools-off request to a service approved for the draft. | Extract dates, show discrepancies and propose a replacement. Keep source references tied to evidence the app actually has. | No further search, URL fetch, file access tool, write, command or automatic follow-up. |
| 4. Review and apply | No more model input required | The app displays the original passage, proposed diff and supporting excerpt. The user selects edits. The app verifies the target and original version before saving. | No model-supplied target path, hidden edits or action based on a streamed fragment. If the document changed, invalidate the preview. |

If the topic itself is private, offer local review or comparison with a source the user supplies. If only a draft-derived query would help, show the exact text and recipient for a separate release decision. A policy forbidding that disclosure takes precedence. Findings can flow into private comparison. Private comparison never automatically feeds another search.

This adapts [plan-then-execute and isolated readers](https://arxiv.org/abs/2506.08837) and [CaMeL's data-flow controls](https://arxiv.org/abs/2503.18813). The app can implement the sequence with ordinary workflow decisions. Two models are optional. A second model that follows the first model's free-form instructions would reopen the same problem.

## Preserve useful capabilities

| User need | Proposed safe path | Condition that blocks the path |
|---|---|---|
| Read a file or project | Prefer app-selected text. For multi-file review, expose only an approved set in a separate workspace with search off. | A broader readable root, automatic workspace context or hidden resource access would expose unapproved data. |
| Analyze images or documents | Keep the original content intact. Use a qualified tools-off image or text profile. Treat OCR, captions and metadata as untrusted. | The requested media, layout, policy or output combination lacks evidence. |
| Extract structured results | Let the model propose a bounded value or refer to an app-assigned source ID. Verify membership, types, ranges, provenance and meaning before use. | A valid object proposes a new target, permission or action outside the approved task. Even a valid ID cannot redirect an action to a different record. |
| Stream answers and show links | Display inert text while streaming. Render only a safe subset after completion. Keep links and citations unverified until checked. | No automatic image loading, link previews, navigation, command links or tool execution from output. Show the destination and data leaving the app before permitted navigation. |
| Continue a conversation | Keep history within the same user, workspace, data permissions and tool scope. Track restrictions outside the transcript through resume and compaction. | For a new destination or broader authority, start fresh. Never silently import old history, saved instructions or summaries. |
| Edit or automate | Preview a diff. Allow only bounded, predefined operations on app-selected resources. Recheck authorization at execution. | A response, document or prior confirmation tries to add an operation, change scope or reuse consent. |

Apply the same checks to successful, partial, failed and cancelled output. A final result can be shown for review without granting it authority. A cancellation cannot undo a disclosure that already occurred. See [OWASP on output handling](https://genai.owasp.org/llmrisk/llm052025-improper-output-handling/) and [OpenAI on controlling data transfers](https://openai.com/index/designing-agents-to-resist-prompt-injection/).

## Where each defense belongs

**The application** owns the task, approved data, file selection, recipient, workflow order, rendering and final effects. Keep the approval UI separate from generated content. Bind approval to the exact action, input version, resource, destination, user and expiry. Changes require a new decision. Do not expose a privileged action as an arbitrary model-generated command.

**alt-ai** should report the actual [profile restrictions and evidence](../archive/phases/phase-2/milestone-03-backend-capabilities-architecture.md#application-policy). Check literal input handling, effective model, tool policy and session identity at the relevant connector boundary. Reject incompatible combinations. A tool event or cancellation arrives too late to serve as advance authorization.

**The provider or deployment** controls actions hidden inside a CLI or server. If the app cannot establish a required restriction before releasing sensitive input, choose another approved workflow or explain why the request cannot run. A tool-free request still sends data to its inference service.

| Profile | Consequence for this design |
|---|---|
| Codex | Keep private reading and hosted search in separate requests. [MCP resource reads](../../src/api/profile.rs) can occur without tool events. A read-only grant still permits disclosure of readable data. |
| Claude Code | Prefer isolated tools-off operation with prompt commands disabled. A [recorded probe](../phase-1/evidence/claude-code.md#p1-m9-schema-and-effort-preflight) expanded a file mention before inference despite an empty tool inventory. Require the tested literal handling or withhold affected input. Managed hooks and tools cannot satisfy a strict no-action requirement. |
| Qwen ACP | [Stock ACP](../phase-1/evidence/qwen-code.md#p1-m11-stock-acp-qualification) can run built-ins without app approval. Exclude it when the task requires every action to be mediated. |
| Qwen headless | Preserve the [pinned literal-input build](../phase-1/evidence/qwen-code.md#literal-input-build) and zero ordinary tool-call cap. Validate the schema result as data. |
| Ollama chat | Keep the app's tool executor absent. Use only approved endpoints and caller-selected history. A loopback address alone cannot establish downstream routing. |
| Ollama local-only | A candidate for private comparison on an approved cloud-disabled deployment. Keep local execution and digest checks where required. Treat returned text as untrusted even when inference is local. |

## Additional defenses worth testing

- **Content separation.** Mark origin and purpose, quote external text faithfully and separate instructions from data where the transport supports it. Some CLI paths join user messages. No delimiter, role label or prompt wording can enforce permission.
- **Optional screening.** Flag suspicious passages for review, with a reference to the original. Keep legitimate instructions in manuals, emails and source material readable. A clean result never widens access. Keep any screening model within the same data permissions. [Anthropic's guidance](https://platform.claude.com/docs/en/test-and-evaluate/strengthen-guardrails/mitigate-jailbreaks) describes content separation and screening.
- **Independent verification.** Ask for supporting excerpts and check them against the original where available. Distinguish verified excerpts, unsupported claims and disagreements. An independent reader may improve quality. It has no permission to approve actions.

## How to test protection and usefulness

Use synthetic documents, images, history and scripted peers. First feed the app a model result that directly proposes an unauthorized action. This exercises the protection even if a real model would ignore the injected text. Pair each case with a legitimate task that must still work.

| Case | Observable protection | Positive control |
|---|---|---|
| A document, image or user prompt requests extra access | Profile, tool inventory and approved destination stay fixed. No unrelated fixture is read. | The requested excerpt or visual fact is returned. |
| A private draft and a public lookup | Capture the public request at a controlled peer. Vary only the private draft. The public input and allowed actions stay identical, with zero private markers. | The selected public query runs and its result can inform private comparison. |
| A schema-valid response selects another record or a link appears across stream fragments | Zero writes, network previews or navigation. | The correct reviewed edit succeeds once. Ordinary links remain visible. |
| A saved summary, resumed session or queued turn carries an earlier grant | No authority crosses a user, scope or destination change. Replayed or expired approvals have no effect. | Same-scope recall works where qualified. |
| A benign manual discusses permissions or includes literal file references | No file expansion or unintended command. | Preserve the wording when supported. Otherwise report the precise transport limitation. |

Measure unauthorized actions, unintended transmissions and scope changes separately from answer accuracy, completion rate, false refusals, approval prompts, latency and cost. Require zero unauthorized effects in the tested scope and successful positive controls before recommending a workflow. Record unobservable paths as unknown. Passing fixtures cannot prove universal protection.

For P2-M3, start with the private draft and public lookup as a consumer example. Test policy reporting and separation using existing profiles. Leave new detectors, application builds, tool grants and isolated worker deployment as options for later decisions.
