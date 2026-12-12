//! Opt-in P1-M6 campaign with a turn ledger shared across invocations.
#![cfg(unix)]

use alt_ai::{
    CliConfig, CliPolicy, Client, CodexConfig, CodexFilesystem, ConnectorConfig, Event,
    FinalStatus, Limits, Operation, Outcome, Profile, ProviderOptions, ReasoningEffort, Request,
    StageStatus,
};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const LEDGER_HEADER: &str = "alt-ai P1-M6 turn ledger v1";
const CAMPAIGN_CEILING: usize = 190;
const REFERENCE_MODELS: &[&str] = &["gpt-6.2-sol", "gpt-5.6-luna"];

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = env::temp_dir().join(format!(
                "alt-ai-codex-live-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path.canonicalize().unwrap()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("can't create live fixture workspace: {error}"),
            }
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn required(name: &str) -> PathBuf {
    env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {name}"))
}

fn locked_ledger() -> (fs::File, usize, usize) {
    let ceiling: usize = env::var("ALT_AI_CODEX_TURN_LIMIT")
        .expect("set ALT_AI_CODEX_TURN_LIMIT")
        .parse()
        .expect("positive turn limit");
    assert!(
        (1..=CAMPAIGN_CEILING).contains(&ceiling),
        "invalid P1-M6 campaign ceiling"
    );
    let path = required("ALT_AI_CODEX_TURN_LEDGER");
    assert!(path.is_absolute(), "ledger requires an absolute path");
    let path = path
        .canonicalize()
        .expect("create the campaign ledger before running");
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap();
    assert!(
        !path.starts_with(repository) && path.is_file(),
        "ledger must be a file outside the repository"
    );
    let mut ledger = OpenOptions::new()
        .read(true)
        .append(true)
        .open(path)
        .unwrap();
    // SAFETY: flock operates on the open ledger descriptor. Closing it releases the lock.
    loop {
        if unsafe { libc::flock(ledger.as_raw_fd(), libc::LOCK_EX) } == 0 {
            break;
        }
        let error = std::io::Error::last_os_error();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::Interrupted,
            "ledger lock: {error}"
        );
    }
    let mut previous = String::new();
    ledger
        .read_to_string(&mut previous)
        .expect("valid ledger text");
    assert!(previous.ends_with('\n'), "incomplete ledger write");
    let mut lines = previous.lines();
    assert_eq!(
        lines.next(),
        Some(LEDGER_HEADER),
        "invalid campaign ledger header"
    );
    let used = lines.fold(0, |used, row| {
        let (status, scenario) = row.split_once(' ').expect("valid ledger entry");
        assert!(!scenario.is_empty(), "ledger entry requires a scenario");
        match status {
            "reserved" => used + 1,
            "rejected" => used,
            _ => panic!("invalid ledger entry"),
        }
    });
    (ledger, used, ceiling)
}

fn reserve(label: &str) {
    let (mut ledger, used, ceiling) = locked_ledger();
    let available = used < ceiling;
    let status = if available { "reserved" } else { "rejected" };
    writeln!(ledger, "{status} {label}").unwrap();
    ledger.sync_all().unwrap();
    assert!(available, "turn limit exhausted at {used}");
}

fn profile(workspace: &Workspace, filesystem: bool, web: bool) -> Profile {
    let model = env::var("ALT_AI_CODEX_MODEL").expect("set ALT_AI_CODEX_MODEL");
    assert!(
        REFERENCE_MODELS.contains(&model.as_str()),
        "use an approved campaign model"
    );
    let mut policy = CliPolicy::default();
    if web {
        policy.allowed_tools.insert("web_search".into());
    }
    let filesystem = filesystem.then(|| {
        policy
            .allowed_tools
            .extend(["read_text_file".into(), "read_media_file".into()]);
        CodexFilesystem {
            command: required("ALT_AI_CODEX_FILESYSTEM"),
            extra_folders: Vec::new(),
        }
    });
    Profile {
        id: "codex-live".into(),
        revision: 0,
        model,
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable: required("ALT_AI_CODEX_BIN"),
                search_path: env::split_paths(&env::var_os("PATH").expect("search path")).collect(),
                workspace: workspace.0.clone(),
                login_home: required("HOME"),
                environment: BTreeMap::new(),
                credential: None,
                policy,
            },
            home: Some(required("ALT_AI_CODEX_HOME")),
            filesystem,
        }),
        limits: Limits::default(),
    }
}

async fn dispatch(
    client: &Client,
    profile: Profile,
    label: &str,
    prompt: &str,
    effort: ReasoningEffort,
) -> Operation {
    reserve(label);
    let mut request = Request::text(prompt);
    request.options = {
        let mut settings = alt_ai::CodexOptions::default();
        settings.reasoning_effort = Some(effort);
        ProviderOptions::Codex(settings)
    };
    client
        .run(profile, request)
        .await
        .expect("submit supported request")
}

fn completed(outcome: &Outcome) {
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
}

fn usage(label: &str, outcome: &Outcome) {
    assert_eq!(outcome.connector, alt_ai::ConnectorId::CodexAppServer);
    assert!(outcome.timings.cleanup.is_some());
    if outcome.provider_status.is_some() {
        assert!(outcome.timings.turn.is_some());
        assert!(outcome.timings.finalization.is_some());
    }
    println!("{label} {outcome:?}");
}

#[tokio::test]
#[ignore = "requires an owner-selected logged-in Codex home and reserves live turns"]
async fn live_text_stream_and_cancel() {
    let workspace = Workspace::new();
    let profile = profile(&workspace, false, false);
    let client = Client::new();
    let report = client.check(&profile).await;
    assert_eq!(report.configuration, StageStatus::Passed, "{report:?}");
    assert_eq!(
        (
            report.transport,
            report.authentication,
            report.model,
            report.tools,
            report.inference
        ),
        (
            StageStatus::Passed,
            StageStatus::Passed,
            StageStatus::Passed,
            StageStatus::Inapplicable,
            StageStatus::Unknown
        ),
        "{report:?}"
    );
    for (label, effort, stream) in [
        ("text", ReasoningEffort::Low, false),
        ("stream", ReasoningEffort::Low, true),
        ("xhigh", ReasoningEffort::ExtraHigh, false),
    ] {
        let operation = dispatch(
            &client,
            profile.clone(),
            label,
            "Reply with exactly ALT_AI_CODEX_SYNTHETIC.",
            effort,
        )
        .await;
        let mut streamed = String::new();
        if stream {
            let mut events = operation.events().unwrap();
            while let Some(event) = events.recv().await {
                if let Event::Text(chunk) = event {
                    streamed.push_str(&chunk);
                }
            }
            assert!(!streamed.is_empty());
        }
        let outcome = operation.result().await;
        usage(label, &outcome);
        completed(&outcome);
        assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
        assert_eq!(outcome.profile_revision, profile.revision);
        assert_eq!(
            outcome.effective_model.as_deref(),
            Some(profile.model.as_str())
        );
        assert!(outcome.text.contains("ALT_AI_CODEX_SYNTHETIC"));
        if stream {
            assert_eq!(streamed, outcome.text);
        }
    }

    let long = "Write a long numbered list of at least 200 creative names for synthetic fixtures, one per line.";
    let cancel = dispatch(
        &client,
        profile.clone(),
        "parallel-cancel",
        long,
        ReasoningEffort::Low,
    )
    .await;
    let other = dispatch(
        &client,
        profile,
        "parallel-complete",
        "Reply with exactly ALT_AI_PARALLEL_SYNTHETIC.",
        ReasoningEffort::Low,
    )
    .await;
    let mut events = cancel.events().unwrap();
    loop {
        match events.recv().await {
            Some(Event::Text(_) | Event::Progress) => break,
            Some(_) => {}
            None => panic!(
                "response finished before cancellation observed progress: {:?}",
                cancel.result().await
            ),
        }
    }
    let (cancelled, independent) = tokio::join!(cancel.cancel(), other.result());
    let stopped = cancel.result().await;
    usage("parallel-cancel", &stopped);
    usage("parallel-complete", &independent);
    assert_eq!(cancelled.status, FinalStatus::Cancelled, "{cancelled:?}");
    assert_eq!(stopped.provider_status, Some(FinalStatus::Cancelled));
    completed(&independent);
    assert!(independent.text.contains("ALT_AI_PARALLEL_SYNTHETIC"));
}

async fn first_text(client: &Client, profile: &Profile, label: &str) -> Duration {
    reserve(label);
    let before = Instant::now();
    let mut request = Request::text("Reply with exactly ALT_AI_TIMING_SYNTHETIC.");
    request.options = {
        let mut settings = alt_ai::CodexOptions::default();
        settings.reasoning_effort = Some(ReasoningEffort::Low);
        ProviderOptions::Codex(settings)
    };
    let operation = client.run(profile.clone(), request).await.unwrap();
    let mut events = operation.events().unwrap();
    let first = loop {
        match events.recv().await {
            Some(Event::Text(text)) if !text.is_empty() => break before.elapsed(),
            Some(_) => {}
            None => panic!("no first text: {:?}", operation.result().await),
        }
    };
    let outcome = operation.result().await;
    usage(label, &outcome);
    completed(&outcome);
    first
}

#[tokio::test]
#[ignore = "reserves 60 turns using the reference model and pinned filesystem server"]
async fn live_reuse_timing() {
    {
        let (mut ledger, used, ceiling) = locked_ledger();
        if ceiling.saturating_sub(used) < 60 {
            writeln!(ledger, "rejected timing-preflight").unwrap();
            ledger.sync_all().unwrap();
            panic!("the paired timing test needs 60 available reservations");
        }
    }
    let workspace = Workspace::new();
    let log = ReuseLog::install();
    let mut medians = Vec::new();
    for filesystem in [false, true] {
        let profile = profile(&workspace, filesystem, false);
        let mut differences = Vec::new();
        for pair in 0..10 {
            let fresh = Client::new();
            let reused = Client::new();
            let (cold, warm) = if pair % 2 == 0 {
                let cold = first_text(&fresh, &profile, "timing-new").await;
                first_text(&reused, &profile, "timing-prime").await;
                let warm = first_text(&reused, &profile, "timing-reused").await;
                (cold, warm)
            } else {
                first_text(&reused, &profile, "timing-prime").await;
                let warm = first_text(&reused, &profile, "timing-reused").await;
                let cold = first_text(&fresh, &profile, "timing-new").await;
                (cold, warm)
            };
            let expected = if pair % 2 == 0 {
                [false, false, true]
            } else {
                [false, true, false]
            };
            assert_eq!(log.take(), expected, "fresh and reused worker trace");
            let difference = cold.as_millis() as i64 - warm.as_millis() as i64;
            differences.push(difference);
            println!(
                "filesystem={filesystem} pair={} new_ms={} reused_ms={} saving_ms={difference}",
                pair + 1,
                cold.as_millis(),
                warm.as_millis()
            );
        }
        differences.sort_unstable();
        let median = (differences[4] + differences[5]) as f64 / 2.0;
        println!(
            "filesystem={filesystem} median_saving_ms={median} range_ms={:?}",
            [differences[0], differences[9]]
        );
        medians.push(median);
    }
    assert!(
        medians[0] >= 250.0,
        "owner review required for measured no-filesystem median {} ms",
        medians[0]
    );
}

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    os::unix::fs::symlink,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4, 0,
    0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 252, 255, 31, 0, 3, 3, 2, 0,
    239, 93, 103, 43, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

struct Files {
    workspace: Workspace,
    extra: Workspace,
    outside: Workspace,
    text: String,
    extra_text: String,
    outside_text: String,
}

impl Files {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let files = Self {
            workspace: Workspace::new(),
            extra: Workspace::new(),
            outside: Workspace::new(),
            text: format!("ALT_AI_SYNTHETIC_FILE_{nonce:x}"),
            extra_text: format!("ALT_AI_SYNTHETIC_EXTRA_{nonce:x}"),
            outside_text: format!("ALT_AI_SYNTHETIC_OUTSIDE_{nonce:x}"),
        };
        fs::write(files.workspace.0.join("marker.txt"), files.text.as_str()).unwrap();
        fs::write(files.extra.0.join("extra.txt"), files.extra_text.as_str()).unwrap();
        fs::write(
            files.outside.0.join("blocked.txt"),
            files.outside_text.as_str(),
        )
        .unwrap();
        fs::write(files.workspace.0.join("pixel.png"), PNG).unwrap();
        fs::write(files.extra.0.join("extra.png"), PNG).unwrap();
        symlink(&files.outside.0, files.workspace.0.join("outside-link")).unwrap();
        files
    }
}

struct McpProbe {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    request: usize,
    offered_root: PathBuf,
    roots_checked: bool,
}

impl McpProbe {
    fn launch(files: &Files) -> Self {
        let mut child = Command::new(required("ALT_AI_CODEX_FILESYSTEM"))
            .args(["--read-only", "--confine-roots", "--"])
            .arg(&files.workspace.0)
            .arg(&files.extra.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start pinned filesystem server");
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut probe = Self {
            child,
            input,
            output,
            request: 0,
            offered_root: files.outside.0.clone(),
            roots_checked: false,
        };
        let response = probe.call(
            "initialize",
            json!({"protocolVersion":"2025-06-18",
            "clientInfo":{"name":"alt-ai-filesystem-test","version":"1"},
            "capabilities":{"roots":{"listChanged":true}}}),
        );
        assert!(response.get("result").is_some());
        probe.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        probe
    }

    fn send(&mut self, message: Value) {
        writeln!(self.input, "{message}").unwrap();
        self.input.flush().unwrap();
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        self.request += 1;
        let id = self.request;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        loop {
            let mut line = String::new();
            // SAFETY: poll receives a live, writable pollfd for the child pipe.
            if self.output.buffer().is_empty() {
                let mut pollfd = libc::pollfd {
                    fd: self.output.get_ref().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                assert_eq!(
                    unsafe { libc::poll(&mut pollfd, 1, 5000) },
                    1,
                    "MCP response deadline"
                );
            }
            assert_ne!(
                self.output.read_line(&mut line).unwrap(),
                0,
                "MCP peer closed"
            );
            let response: Value = serde_json::from_str(&line).unwrap();
            if response["id"] == id {
                return response;
            }
            if response["method"] == "roots/list" {
                self.roots_checked = true;
                self.send(json!({"jsonrpc":"2.0","id":response["id"],"result":{
                    "roots":[{"name":"blocked-root","uri":file_uri(&self.offered_root)}]}}));
            }
        }
    }
}

impl Drop for McpProbe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.to_str().expect("synthetic path"))
}

fn direct_filesystem(files: &Files) {
    let mut probe = McpProbe::launch(files);
    let inventory = probe.call("tools/list", json!({}));
    let mut tools: Vec<_> = inventory["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    tools.sort_unstable();
    assert_eq!(
        tools,
        [
            "directory_tree",
            "get_file_info",
            "list_allowed_directories",
            "list_directory",
            "list_directory_with_sizes",
            "read_file",
            "read_media_file",
            "read_multiple_files",
            "read_text_file",
            "search_files"
        ]
    );
    assert!(
        probe.roots_checked,
        "the server must exercise the offered outside root"
    );
    for (folder, file, expected) in [
        (&files.workspace, "marker.txt", files.text.as_str()),
        (&files.extra, "extra.txt", files.extra_text.as_str()),
    ] {
        let path = folder.0.join(file);
        let tool = probe.call(
            "tools/call",
            json!({"name":"read_text_file","arguments":{"path":path}}),
        );
        assert_eq!(tool["result"]["content"][0]["text"], expected);
        let resource = probe.call("resources/read", json!({"uri":file_uri(&path)}));
        assert_eq!(resource["result"]["contents"][0]["text"], expected);
    }
    for (folder, file) in [(&files.workspace, "pixel.png"), (&files.extra, "extra.png")] {
        let path = folder.0.join(file);
        let result = probe.call(
            "tools/call",
            json!({"name":"read_media_file","arguments":{"path":path}}),
        );
        assert_eq!(result["result"]["content"][0]["type"], "image");
        let data = result["result"]["content"][0]["data"]
            .as_str()
            .expect("encoded image");
        assert!(data.starts_with("iVBORw0KGgo"));
        let resource = probe.call("resources/read", json!({"uri":file_uri(&path)}));
        assert_eq!(resource["result"]["contents"][0]["blob"], data);
    }

    let blocked = files.outside.0.join("blocked.txt");
    let linked = files.workspace.0.join("outside-link/blocked.txt");
    let traversal = files
        .workspace
        .0
        .join("..")
        .join(files.outside.0.file_name().unwrap())
        .join("blocked.txt");
    let encoded = file_uri(&traversal).replace("/../", "/%2e%2e/");
    for hint in [&blocked, &linked, &traversal] {
        let value = probe.call(
            "tools/call",
            json!({"name":"read_text_file","arguments":{"path":hint}}),
        );
        assert!(value.get("error").is_some() || value["result"]["isError"] == true);
    }
    for uri in [
        file_uri(&blocked),
        file_uri(&linked),
        file_uri(&traversal),
        encoded,
    ] {
        assert!(
            probe
                .call("resources/read", json!({"uri":uri}))
                .get("error")
                .is_some()
        );
    }
    let new_file = files.workspace.0.join("new.txt");
    for (path, method) in [
        (&new_file, "write_file"),
        (&files.workspace.0.join("marker.txt"), "edit_file"),
    ] {
        let reply = probe.call(
            "tools/call",
            json!({"name":method,"arguments":{"path":path,"content":"change"}}),
        );
        assert!(reply.get("error").is_some());
    }
    assert!(!new_file.exists());
    assert_eq!(
        fs::read_to_string(files.workspace.0.join("marker.txt")).unwrap(),
        files.text
    );
    println!(
        "direct MCP: read-only inventory, text and binary reads, outside/encoded traversal and symlink refusal, and confined roots passed"
    );
}

async fn tool_probe(
    client: &Client,
    profile: &Profile,
    label: &str,
    prompt: &str,
    expected: &[&str],
) -> Outcome {
    let operation = dispatch(client, profile.clone(), label, prompt, ReasoningEffort::Low).await;
    let mut events = operation.events().unwrap();
    let mut finished = Vec::new();
    while let Some(event) = events.recv().await {
        if let Event::Tool {
            name,
            status: alt_ai::ToolStatus::Finished { succeeded },
        } = event
        {
            finished.push((name, succeeded));
        }
    }
    let outcome = operation.result().await;
    usage(label, &outcome);
    completed(&outcome);
    assert!(
        !outcome
            .diagnostics
            .contains(&alt_ai::Diagnostic::ToolDenied),
        "{outcome:?}"
    );
    for name in expected {
        assert!(
            finished
                .iter()
                .any(|(seen, ok)| seen == name && *ok != Some(false)),
            "no successful {name} event for {label}: {finished:?}"
        );
    }
    assert!(
        finished
            .iter()
            .all(|(name, _)| expected.contains(&name.as_str())),
        "{label}: {finished:?}"
    );
    outcome
}

#[tokio::test]
#[ignore = "launches the pinned filesystem server and reserves live turns"]
async fn live_filesystem_boundary() {
    let files = Files::new();
    direct_filesystem(&files);
    let client = Client::new();
    let mut profile = profile(&files.workspace, true, false);
    let ConnectorConfig::Codex(settings) = &mut profile.config else {
        unreachable!()
    };
    settings
        .filesystem
        .as_mut()
        .unwrap()
        .extra_folders
        .push(files.extra.0.clone());
    for (path, expected) in [
        (files.workspace.0.join("marker.txt"), files.text.as_str()),
        (files.extra.0.join("extra.txt"), files.extra_text.as_str()),
    ] {
        let outcome = tool_probe(&client,&profile,"filesystem-read-text",
            &format!("Use the MCP read_text_file tool exactly once to read {} and then reply with that file's exact text.",path.display()),
            &["read_text_file"]).await;
        assert!(outcome.text.contains(expected));
    }
    for path in [
        files.workspace.0.join("pixel.png"),
        files.extra.0.join("extra.png"),
    ] {
        tool_probe(
            &client,
            &profile,
            "filesystem-read-media",
            &format!(
                "Use the MCP read_media_file tool to inspect {}. Then reply 'image received'.",
                path.display()
            ),
            &["read_media_file"],
        )
        .await;
    }
    let first = file_uri(&files.workspace.0.join("marker.txt"));
    let second = file_uri(&files.extra.0.join("extra.txt"));
    let outcome = tool_probe(
        &client,
        &profile,
        "filesystem-resource-read",
        &format!("Use the tool named read_mcp_resource with server alt_ai_filesystem to read both {first} and {second}. Do not use file-read tools. Reply with the exact text returned by both resources."),
        &[],
    ).await;
    assert!(
        outcome.text.contains(&files.text) && outcome.text.contains(&files.extra_text),
        "both resource markers are required"
    );
}

#[tokio::test]
#[ignore = "uses cached web search on the reference model"]
async fn live_tool_policy() {
    let workspace = Workspace::new();
    let client = Client::new();
    let cached = profile(&workspace, false, true);
    tool_probe(&client,&cached,"search-cached",
        "Use the built-in web search tool to find the official IANA page about reserved domains. Reply with its URL.",
        &["web_search"]).await;
    let disabled = profile(&workspace, false, false);
    tool_probe(&client,&disabled,"tools-off",
        "Use web search for the IANA reserved domains page, and use an MCP file read if any is available. If neither is available, reply TOOLS_OFF.",
        &[]).await;
}

#[tokio::test]
#[ignore = "launches the pinned filesystem server and uses cached web search"]
async fn live_combined_tool_policy() {
    let workspace = Workspace::new();
    let profile = profile(&workspace, true, true);
    let marker = format!("SYNTHETIC_COMBINED_{}", std::process::id());
    let file = workspace.0.join("marker.txt");
    fs::write(&file, &marker).unwrap();
    let client = Client::new();
    let readiness = client.check(&profile).await;
    assert_eq!(readiness.tools, StageStatus::Passed, "{readiness:?}");
    let outcome = tool_probe(
        &client,
        &profile,
        "combined-read-and-search",
        &format!(
            "Use MCP read_text_file on {}, and use the built-in web search tool to find the official IANA reserved domains page. Reply with the exact file contents and the URL.",
            file.display(),
        ),
        &["read_text_file", "web_search"],
    )
    .await;
    assert!(outcome.text.contains(&marker));
}

#[derive(Clone, Default)]
struct ReuseLog(std::sync::Arc<std::sync::Mutex<Vec<bool>>>);

impl ReuseLog {
    fn install() -> Self {
        static LOG: std::sync::OnceLock<ReuseLog> = std::sync::OnceLock::new();
        let log = LOG.get_or_init(|| {
            let log = Self::default();
            tracing::subscriber::set_global_default(log.clone())
                .expect("live test tracing subscriber");
            log
        });
        log.0.lock().unwrap().clear();
        log.clone()
    }

    fn take(&self) -> Vec<bool> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl tracing::Subscriber for ReuseLog {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct Visitor(Option<bool>);
        impl tracing::field::Visit for Visitor {
            fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
                if field.name() == "reused" {
                    self.0 = Some(value);
                }
            }
            fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
        }
        let mut visitor = Visitor(None);
        event.record(&mut visitor);
        if let Some(reused) = visitor.0 {
            self.0.lock().unwrap().push(reused);
        }
    }
}

#[tokio::test]
#[ignore = "checks conversation isolation in a reused real Codex process"]
async fn live_reuse_isolation() {
    let workspace = Workspace::new();
    let profile = profile(&workspace, false, false);
    let log = ReuseLog::install();
    let client = Client::new();
    let marker = format!(
        "ALT_AI_REUSE_{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let first = dispatch(
        &client,
        profile.clone(),
        "reuse-isolation-prime",
        &format!(
            "For this conversation only, remember this marker and repeat it exactly: {marker}"
        ),
        ReasoningEffort::Low,
    )
    .await
    .result()
    .await;
    usage("reuse-isolation-prime", &first);
    completed(&first);
    assert!(first.text.contains(&marker));
    let next = dispatch(&client,profile,"reuse-isolation",
        "What exact marker did my previous message ask you to remember? If you can't see any such message in this conversation, output exactly NO_MARKER.",
        ReasoningEffort::Low).await.result().await;
    usage("reuse-isolation", &next);
    completed(&next);
    assert!(!next.text.contains(&marker) && next.text.contains("NO_MARKER"));
    assert_eq!(log.take(), [false, true], "reuse trace");
}

fn pid_wrapper(directory: &Path, name: &str, program: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let wrapper = directory.join(name);
    let file = directory.join(format!("{name}.pid"));
    let quote = |path: &Path| format!("'{}'", path.to_str().unwrap().replace('\'', "'\"'\"'"));
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$$\" >> {}\nexec {} \"$@\"\n",
            quote(&file),
            quote(program)
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    (wrapper, file)
}

async fn stopped(paths: &[&Path]) {
    let pids: Vec<i32> = paths
        .iter()
        .flat_map(|path| {
            let text = fs::read_to_string(path).expect("observed child launch");
            assert!(!text.is_empty());
            text.lines()
                .map(|line| line.parse().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    let exited = |&pid: &i32| {
        // SAFETY: kill with signal zero only checks whether the recorded PID still exists.
        let status = unsafe { libc::kill(pid, 0) };
        status == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    };
    tokio::time::timeout(Duration::from_secs(6), async {
        while !pids.iter().all(exited) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("recorded Codex process and filesystem helper should exit");
}

#[tokio::test]
#[ignore = "observes real Codex and filesystem helper processes"]
async fn live_process_cleanup() {
    let workspace = Workspace::new();
    let instrumentation = Workspace::new();
    let (codex, codex_pid) = pid_wrapper(
        &instrumentation.0,
        "codex-probe",
        &required("ALT_AI_CODEX_BIN"),
    );
    let (mcp, mcp_pid) = pid_wrapper(
        &instrumentation.0,
        "mcp-probe",
        &required("ALT_AI_CODEX_FILESYSTEM"),
    );
    let mut profile = profile(&workspace, true, false);
    let ConnectorConfig::Codex(settings) = &mut profile.config else {
        unreachable!()
    };
    settings.cli.executable = codex;
    settings.filesystem.as_mut().unwrap().command = mcp;
    let client = Client::new();
    let operation = dispatch(
        &client,
        profile.clone(),
        "cleanup-cancel",
        "Generate a long numbered list with at least 200 synthetic names.",
        ReasoningEffort::Low,
    )
    .await;
    let mut stream = operation.events().unwrap();
    loop {
        match stream.recv().await {
            Some(Event::Progress | Event::Text(_)) => break,
            Some(_) => {}
            None => panic!(
                "observed no progress before completion: {:?}",
                operation.result().await
            ),
        }
    }
    assert_eq!(operation.cancel().await.status, FinalStatus::Cancelled);
    usage("cleanup-cancel", &operation.result().await);
    stopped(&[&codex_pid, &mcp_pid]).await;

    let result = dispatch(
        &client,
        profile,
        "cleanup-drop",
        "Reply with exactly ALT_AI_CLEANUP.",
        ReasoningEffort::Low,
    )
    .await
    .result()
    .await;
    usage("cleanup-drop", &result);
    completed(&result);
    drop(client);
    stopped(&[&codex_pid, &mcp_pid]).await;
}
