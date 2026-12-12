# Application control of sandboxing, modes and permissions

Status: Proposal

A desktop app using alt-ai should let a user choose a task, see what the selected backend could access and refuse a run that needs broader permissions. This proposal compares the six profiles in [P2-M3](../archive/phases/phase-2/milestone-03-backend-capabilities-overview.md) using [connector evidence](../phase-1/evidence/README.md) and upstream documentation reviewed on 2026-12-12. No new provider probes were run.

## Start with a concrete task

A user wants to review a private draft, check a public fact and decide whether to save an edit. Give them three independent actions.

1. **Review selection.** The app previews the text and instructions it supplies. Use a tools-off profile with no workspace tool grant and a disposable workspace. Identify the configured model service and disclose any unknown routing or provider-added context. The user can ask for a plan or a proposed revision.
2. **Research a fact.** Open a fresh request with an independently chosen public topic. For Codex, offer cached search without file tools. Leave out the draft, previous replies, session handle and any automatically derived query. The provider can rewrite the query. If the user needs live sources, explain that the current profiles cannot guarantee them. Show any returned links as unverified.
3. **Apply changes.** The app shows a diff against the original document. It checks that the target and its contents have not changed before applying the user's selected edits. The model gets no write permission. If the document changed, regenerate the preview.

The app owns file selection, saving and undo. The [prompt injection proposal](prompt-injection-defenses.md#recommended-workflow) shows how to combine public findings with a private draft without letting either source authorize a new action. A later workspace agent could perform actions directly, but it would need additional permission and sandbox evidence.

## What the user sees

Put **Mode** and **Access** beside the model picker. Keep a short summary visible above Send. Open a detailed sheet for changes. For example, a user asks Codex to inspect a project and propose a plan.

| Access sheet | Current selection | What the app explains |
|---|---|---|
| Mode | Plan | Return proposed steps. The access settings enforce restrictions independently of the prompt. |
| Input | Read project folder | The workspace and any extra folders are readable through the filesystem server. Show their resolved locations to this user before confirmation. |
| Changes | App review only | The app can apply a reviewed diff. The backend gets no editing tool. |
| Commands and isolation | Commands unavailable | Codex uses a read-only command sandbox. The filesystem server runs separately. |
| Web search | Off | A separate search request can use a reviewed query. The model service still receives submitted content and any files the agent reads. |
| Approvals | Confirm access before sending | This grants the displayed scope for the run. Individual folder reads can occur without another prompt. |
| History | Fresh conversation | No retained handle. Do not promise deletion of provider logs. |
| Decision | Review folder access | Confirm the new scope or return to selected text. Never enable broader access automatically. |

Show the **requested setting**, **who enforces it**, **what was checked** and **when**. Mark fixed settings as fixed. Show unavailable options with a reason and a compatible alternative that the user must explicitly select. Clearing a restriction, switching provider or changing the destination invalidates the previous confirmation.

### Modes to consider

| User goal | How the app can deliver it | Boundary |
|---|---|---|
| Ask or plan | Request an answer or plan with only supplied content. | Treat this as an output preference. Use the connector's actual tool policy to limit actions. |
| Review files | Prefer selected text. Offer Codex folder reads separately for multi-file work. | Picking one file must never silently grant its parent directory. |
| Research | Start a fresh search-enabled request with an approved query. | Separate cached and live results. A provider may formulate its own searches using anything in that turn. |
| Edit with review | Return proposed edits. Let the app validate and apply a user-reviewed change. | Keep filesystem writes out of the provider profile. |
| Delegate to provider | Show who manages Claude or Qwen ACP tools and which permissions remain unknown. | Only offer this where the user and deployment permit provider-controlled actions. Never use it to satisfy strict tools-off or ask-every-time requirements. |
| Run commands or edit autonomously | Future isolated worker experiment. | No current app-controlled command or workspace-write grant. Do not advertise direct execution until qualified. |

## Four different controls

- **Task mode** describes the desired behavior, such as plan or review. A provider's native mode may also affect its approvals. Show that effect separately.
- **Sandbox** bounds what a process can actually reach. Name the covered component, such as shell commands, a tool server, the whole CLI or an isolated worker. A workspace path alone sets no general security boundary.
- **Permissions** describe the operations and resources available to each component. Track file reads, writes, commands, hooks, MCP tools and resources, prompt commands, search, page fetches and retained history separately.
- **Approvals** identify who can make a decision and when. Distinguish consent to a profile before a run, a provider request that can be answered before an action, and a notification after activity began.

Keep model traffic, hosted search, tool network access and the provider's own routing separate. For example, **Web search off** is compatible with remote inference. Reserve **Offline** for a deployment that can establish the full network boundary.

### Presets or custom controls?

Start with named presets backed by complete, tested profiles. A custom editor could later help users compare backends. Show only combinations that the selected connector can enforce. When the selection changes, show the difference in access before switching.

| Proposed control | Choices to explore | Example conflict |
|---|---|---|
| Sandbox | Provider restrictions, isolated worker, approved local server | A managed CLI with unsupervised hooks cannot meet a requirement to confine every process. |
| Files | Supplied content only, read selected roots, propose changes, write within selected roots | A request for one file cannot map to an MCP grant that also exposes its siblings. |
| Commands | Disabled, require a decision per action, allow inside a verified worker | A provider that can execute some commands without asking cannot offer the middle option. |
| Network | Approved model service, hosted search, selected tool destinations | A command network restriction cannot establish that hosted search is off. |
| Duration | Next run, bound session, saved preference | Remembering a preference must never revive an expired permission or carry it to a different provider. |

For example, switching from **Review files** on Codex to **Qwen ACP** should pause submission and explain “This backend can use tools outside the selected folder. Keep the current backend or send selected text through a compatible profile.” Do not silently carry over a read-only badge.

## Backend research

The middle column describes upstream options. The last column describes the current alt-ai path. The [web search comparison](web-search-capabilities.md) covers search modes and limits separately.

| Backend | Upstream controls | What an app can actually select or claim today |
|---|---|---|
| Codex App Server | [Sandbox and approval policy](https://learn.chatgpt.com/docs/agent-approvals-security) are independent. [App Server](https://learn.chatgpt.com/docs/app-server) also exposes collaboration modes and approval requests. | [The connector](../../src/connector/codex/policy.rs) requests and checks a read-only command sandbox and `never` approval policy. Unexpected [approval requests](../../src/connector/codex/mod.rs) are denied. Choose tools off, cached search, scoped read-only filesystem MCP or the qualified combination for one-shot text. No app-selected native plan mode or shell grant. |
| Claude Code print | [Permission modes](https://code.claude.com/docs/en/permission-modes) include manual, plan, accept edits, auto and don't ask. [Print mode](https://code.claude.com/docs/en/cli-reference) has separate tool inventory and prompt controls. | [The launch](../../src/connector/claude/mod.rs) fixes safe and restricted mode, `dontAsk` and permission prompts off. Choose tools off or delegate tools and hooks to managed policy. Prompt commands require a further opt-in. The app cannot select individual managed tools or intercept every action. |
| Qwen Code ACP | [Approval modes](https://qwenlm.github.io/qwen-code-docs/en/users/features/approval-mode/) include plan, default, auto-edit and auto. ACP can advertise [session configuration](https://agentclientprotocol.com/protocol/v1/session-config-options) and request decisions about [some actions](https://agentclientprotocol.com/protocol/v1/tool-calls). | [The connector](../../src/connector/qwen/mod.rs) requires safe mode, default approvals and no client MCP servers. It declines client requests. Qwen can still execute built-ins. A different effective mode blocks the turn. No app-enforced tool-free setting. |
| Qwen Code headless | [Headless budgets](https://qwenlm.github.io/qwen-code-docs/en/users/features/headless/) bound tool calls separately from mode and sandbox. | [The pinned literal build](../phase-1/evidence/qwen-code.md#headless-fallback-evaluation) limits ordinary tool calls to zero. Schema submission is exempt. Tool definitions can remain visible. This budget applies to headless only. |
| Ollama chat | With [function calling](https://docs.ollama.com/capabilities/tool-calling), an integrating application can decide whether to execute a proposed tool and return its result. | [The chat connector](../../src/connector/ollama/mod.rs) has no such executor. Select a trusted HTTP endpoint. The app controls what history it sends. Server routing, retention and OS isolation remain deployment concerns. |
| Ollama local-only | [Disabling cloud features](https://docs.ollama.com/faq) is a server setting. | Choose an approved cloud-disabled loopback deployment and fixed model. [Local checks](../../src/connector/ollama/local.rs) reject remote execution fields and check the digest for JPEG. They cannot attest to all server network activity. |

### Where similar labels mislead

- **Codex.** The [filesystem server](../../src/api/profile.rs) can expose the whole workspace and extra folders, including resource reads that emit no tool event. With search enabled, file data could enter a query. Default the proposed app to separate runs. The [0.172.0 protocol](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/app-server-protocol/src/protocol/v2/turn.rs#L226-L249) allows some turn overrides to persist. [Named permissions and legacy sandbox settings](https://learn.chatgpt.com/docs/permissions) have different precedence. Start a fresh conversation when access changes.
- **Claude.** [Bash sandboxing](https://code.claude.com/docs/en/sandboxing) covers shell commands. Built-in file tools, command hooks and local MCP servers have separate boundaries. Plan mode alone cannot guarantee that files stay unchanged. A [managed launch](../phase-1/evidence/claude-code.md#p1-m14-managed-tools-qualification) registered tools before their individual effects were known. Treat that delegation as a separate choice.
- **Qwen.** Safe mode limits customizations. Qwen documents [whole-CLI sandbox options](https://github.com/QwenLM/qwen-code/blob/v0.28.4/docs/users/features/sandbox.md), including macOS Seatbelt and containers. Their presence in documentation supplies no proof for the [current ACP launch](../phase-1/evidence/qwen-code.md#p1-m11-stock-acp-qualification). Probe advertised configuration before considering native mode selection. ACP is moving from [dedicated mode calls](https://agentclientprotocol.com/protocol/v1/session-modes) to session config options.
- **macOS host.** Apple's [App Sandbox file access](https://developer.apple.com/documentation/Security/accessing-files-from-the-macos-app-sandbox) distinguishes selecting documents from executing external programs. Before promising a sandboxed desktop distribution, test the signed app's access to installed CLIs, login state, user-selected files and helpers. Review [child sandbox inheritance](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/EnablingAppSandbox.html) separately. Keep an approved local HTTP endpoint as an alternative deployment option.

## How the app controls a run

### With the current library

1. **Curate profiles.** The trusted app owns [profile construction](../../src/api/profile.rs), approved executables, login and workspace locations, endpoints, environment, persistence permission and budgets. Offer named choices in the UI. Keep arbitrary paths, flags, environment values and provider configuration out of prompts and untrusted document settings.
2. **Choose the narrowest compatible profile.** Apply deployment restrictions first, then the user's required limits and the task's required features. Check the whole combination. A managed policy with unknown write access fails a hard no-write requirement. A tools-off schema request cannot silently become a managed text turn. If no profile qualifies, explain the conflict before sending content.
3. **Inspect and confirm.** Use local profile information before any provider contact. Make remote checks explicit. [Readiness and listing](../../src/client.rs) may launch processes or contact endpoints. A readiness summary cannot prove the complete effective policy. Show the recipient, attachments, roots, tool authority and retained history before asking for consent. Confirm the final selection again if it changes.
4. **Submit and observe.** Bind consent to one request or an explicitly chosen session and its profile revision, workspace, model, tool grants and destination. Validate that binding immediately before submission. Use [operation events](../../src/api/outcome.rs) for progress and the final outcome for completion. Report tool denial, violation and uncertain execution separately. Avoid logging prompts, raw paths, credentials, arguments or results.
5. **Change or revoke.** Stop new submissions under the old selection. Remove pending work from the app's queue. For submitted work request [cancellation](../../src/operation.rs) and wait for the outcome. Already submitted work can race cancellation and prior effects may remain. Retire the old profile revision and handles in the app. Recheck under a fresh scope before continuing. Never copy previous history into a new destination without explicit consent.

### What P2-M3 could add

Extend the [selected-model report](../archive/phases/phase-2/milestone-03-backend-capabilities-architecture.md#describe-what-the-selected-profile-can-do) with policy information. Keep permission to use a feature separate from proof that the feature works.

| Information the app needs | Example answer |
|---|---|
| Which choices are possible without contacting a provider? | This profile fixes the command sandbox. Cached search is selectable for a fresh text turn. |
| What did the user request and who controls it? | The user allows folder reads. A separate MCP server enforces the selected roots. The app controls which profile it launches. |
| What evidence exists and when can it be checked? | The profile requests read-only access. The connector checks the actual worker during startup. Some resource reads remain unobservable. |
| Why is a choice blocked? | “This model supports structured output with tools off. Start a separate search or remove the schema requirement.” |
| How long does this access last? | This approval covers the next request. Changing workspace, provider, model or policy requires review. |

Propose a local description of profile choices, a bounded provider observation and a final check at dispatch. A report is advisory. Recheck after queueing and on worker or session reuse. Where a new policy requires revocation up to dispatch, test a runtime check against the latest app authorization before releasing content. Today's immutable profile snapshots alone cannot provide that guarantee.

### Later option for interactive approval

Today's public API has no application approval callback. [Runtime approval decisions](../../src/runtime/supervisor.rs) happen inside alt-ai. A tool event can arrive after an action has started, be dropped on overflow or be absent for certain reads.

For a separately approved experiment, start with one provider operation that demonstrably waits for a reply. Give the app a dedicated decision channel independent of the progress stream. Show the operation, exact resource, destination and duration to the user in trusted UI. Bind the response to that request, session, policy revision and deadline. Offer **Allow once** and **Deny** only when the protocol can enforce that scope. Refuse broader grants. Deny on timeout, disconnection, mismatched or duplicate response, cancellation or policy change. A late reply cannot authorize a later action.

[Codex approvals](https://learn.chatgpt.com/docs/app-server) distinguish an action decision from turn or session permission grants. [ACP](https://agentclientprotocol.com/protocol/v1/tool-calls) leaves remembered decisions to the agent and permits actions without a client request. A backend that asks only sometimes can support “Review provider requests” but cannot promise “Ask before every action.”

## Delivery options and evidence

| Stage | Proposed work | Evidence before making the claim |
|---|---|---|
| 1. App-owned actions | Named profiles, input preview, separate research, reviewed edits. No new provider grants. | Seed a private marker outside the selection and another in the prior turn. Neither appears in the app's search request. A stale document blocks Apply. A changed destination invalidates consent. |
| 2. Policy reporting | Inspect the six profiles and explain fixed, selectable, delegated and unavailable controls. | Scripted peers cover mismatched policy, missing observations, tool inventory without execution, queueing, reuse, profile changes and cancellation. A required but unverified boundary blocks content. |
| 3. Native modes and approvals | Evaluate one scoped control at a time, starting with a disposable Codex thread or an explicitly advertised Qwen mode. | Capture the effective mode before input. With synthetic files, prove a permitted action succeeds and an unapproved action has no effect. Test stale responses, timeouts, disconnects and spillover into the next turn. |
| 4. Stronger isolation | Compare a dedicated low-privilege worker with a disposable VM for jobs requiring direct commands or writes. Keep the app's own login, documents and secrets outside the worker's granted resources. | Verify files, network destinations, child processes, tool servers, cleanup and restart on the target Mac. Test allowed and forbidden access independently. Document anything the deployment cannot establish. |

Stages 1 and 2 are the recommended starting point. Treat the app as a consumer example for P2-M3. Leave a separate app build, new native modes, tool grants, interactive approval and worker deployment as future decisions. Keep the [existing product decisions](../product-scope.md#decided--ask-before-changing) in force.
