use crate::{CliConfig, CliPolicy, ConnectorConfig, Limits, Profile};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// Tools-off Claude settings for fixtures.
pub(crate) fn claude(cli: CliConfig) -> ConnectorConfig {
    ConnectorConfig::Claude(cli.into())
}

pub(crate) fn cli_profile(
    dirs: &FixtureDirs,
    config: fn(CliConfig) -> ConnectorConfig,
    executable: &Path,
) -> Profile {
    Profile {
        id: "cli-fixture".into(),
        revision: 0,
        model: "fixture-model".into(),
        config: config(CliConfig {
            executable: executable.into(),
            search_path: vec!["/bin".into(), "/usr/bin".into()],
            workspace: dirs.second.clone(),
            login_home: dirs.first.clone(),
            environment: [("FIXTURE_ENTRY".into(), "test".into())].into(),
            credential: None,
            policy: CliPolicy::default(),
        }),
        limits: Limits::default(),
    }
}

pub(crate) fn executable(dirs: &FixtureDirs, script: &str) -> std::path::PathBuf {
    let path = dirs.root.join("fixture peer");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

pub(crate) fn live_profile(
    provider: &str,
    config: fn(crate::CliConfig) -> crate::ConnectorConfig,
    workspace: &FixtureDirs,
) -> Profile {
    use std::path::PathBuf;

    let executable_key = format!("ALT_AI_LIVE_{provider}");
    let model_key = format!("{executable_key}_MODEL");
    let executable = std::env::var_os(&executable_key)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {executable_key} to the CLI executable"));
    let mut profile = cli_profile(workspace, config, &executable);
    profile.model = std::env::var(&model_key).unwrap_or_else(|_| panic!("set {model_key}"));
    let (crate::ConnectorConfig::Claude(crate::ClaudeConfig { cli, .. })
    | crate::ConnectorConfig::Qwen(cli)) = &mut profile.config
    else {
        unreachable!();
    };
    cli.login_home = std::env::var_os("HOME").expect("login home").into();
    cli.search_path =
        std::env::split_paths(&std::env::var_os("PATH").expect("search path")).collect();
    cli.environment.clear();
    if provider == "CLAUDE" {
        let user = std::env::var_os("USER").expect("Claude login account name");
        cli.environment.insert("USER".into(), user);
    }
    profile
}

pub(crate) fn use_local_qwen_inference(dirs: &FixtureDirs, cli: &mut CliConfig, model: &str) {
    let address: std::net::SocketAddr = std::env::var("ALT_AI_QWEN_OLLAMA_ADDRESS")
        .unwrap_or_else(|_| "127.0.0.1:8186".into())
        .parse()
        .expect("numeric loopback address for the disposable Ollama server");
    assert!(address.ip().is_loopback());
    let config = dirs.first.join("qwen-config");
    fs::create_dir(&config).unwrap();
    fs::write(
        config.join("settings.json"),
        serde_json::json!({
            "security":{"auth":{"selectedType":"openai-responses"}},
            "modelProviders":{"openai-responses":[{
                "id":model,"baseUrl":format!("http://{address}/v1"),
                "envKey":"ALT_AI_OLLAMA_FIXTURE_KEY"
            }]}
        })
        .to_string(),
    )
    .unwrap();
    cli.environment
        .insert("QWEN_HOME".into(), config.into_os_string());
    cli.environment
        .insert("ALT_AI_OLLAMA_FIXTURE_KEY".into(), "local".into());
}

pub(crate) async fn live_text(client: &crate::Client, profile: &Profile) {
    use crate::{Capability, CapabilityStatus, Event, FinalStatus, Provider, Request, StageStatus};

    let report = client.check(profile).await;
    assert_eq!(report.configuration, StageStatus::Passed, "{report:?}");
    assert_eq!(report.transport, StageStatus::Passed, "{report:?}");
    assert_eq!(report.inference, StageStatus::Unknown, "{report:?}");
    let claude = profile.config.provider() == Provider::Claude;
    if claude {
        assert_eq!(report.tools, StageStatus::Inapplicable);
        assert_eq!(report.authentication, StageStatus::Passed, "{report:?}");
    } else {
        assert_eq!(report.tools, StageStatus::Unknown);
        assert_eq!(report.authentication, StageStatus::Unknown);
        assert_eq!(report.model, StageStatus::Unknown);
    }
    assert!(report.capabilities.iter().all(|(capability, stage)| *stage
        == CapabilityStatus::Unknown
        || (claude
            && (*capability, *stage)
                == (Capability::StructuredOutput, CapabilityStatus::Verified))));

    // Literal Qwen input is verified at the loopback endpoint. The live
    // smoke checks that the reference model produces visible text.
    let (prompt, marker) = if claude {
        (
            "Reply with just ALT_AI_SYNTHETIC.",
            Some("ALT_AI_SYNTHETIC"),
        )
    } else {
        (
            "What is two plus two? Reply with a short text answer.",
            None,
        )
    };
    let request = Request::text(prompt);
    let check_text = |text: &str| {
        assert!(!text.trim().is_empty(), "expected visible assistant text");
        if let Some(marker) = marker {
            assert!(text.contains(marker));
        }
    };
    let operation = client.run(profile.clone(), request.clone()).await.unwrap();
    let mut events = operation.events().unwrap();
    let mut text = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(delta) = event {
            text.push_str(&delta);
        }
    }
    let outcome = operation.result().await;
    live_outcome("stream", profile, &outcome);
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    check_text(&text);
    assert_eq!(text, outcome.text);

    let outcome = client
        .run(profile.clone(), request)
        .await
        .unwrap()
        .result()
        .await;
    live_outcome("one-shot", profile, &outcome);
    assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
    assert_eq!(outcome.provider_status, Some(FinalStatus::Completed));
    check_text(&outcome.text);
    assert!(outcome.effective_model.is_some());
}

pub(crate) fn live_outcome(label: &str, profile: &Profile, outcome: &crate::Outcome) {
    assert_eq!(outcome.connector, profile.config.connector());
    assert_eq!(outcome.profile_revision, profile.revision);
    assert_eq!(outcome.requested_model, profile.model);
    assert!(outcome.timings.cleanup.is_some());
    assert!(outcome.timings.first_protocol_event.is_some());
    if outcome.provider_status.is_some() {
        assert!(outcome.timings.turn.is_some());
        assert!(outcome.timings.finalization.is_some());
    }
    println!("{label} {outcome:?}");
}

pub(crate) fn record_live_processes(dirs: &FixtureDirs, cli: &mut CliConfig) {
    cli.environment.insert(
        "ALT_AI_TEST_EXECUTABLE".into(),
        cli.executable.clone().into_os_string(),
    );
    cli.executable = executable(
        dirs,
        r#"
        printf '%s\n' "$$" >> process-ids
        exec "$ALT_AI_TEST_EXECUTABLE" "$@"
        "#,
    );
}

pub(crate) fn assert_live_process_groups_cleaned(dirs: &FixtureDirs) {
    let pids = fs::read_to_string(dirs.second.join("process-ids")).unwrap();
    assert!(!pids.is_empty());
    for pid in pids
        .lines()
        .map(|line| line.parse::<libc::pid_t>().unwrap())
    {
        // Signal zero checks for group existence without affecting the processes.
        assert_eq!(unsafe { libc::kill(-pid, 0) }, -1, "process group {pid}");
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
    }
}

pub(crate) struct FixtureDirs {
    pub(crate) root: PathBuf,
    pub(crate) first: PathBuf,
    pub(crate) second: PathBuf,
}

impl FixtureDirs {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = loop {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("alt-ai-fixture-{}-{next}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => break path,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("fixture directory: {error}"),
            }
        };
        let first = root.join("first home");
        let second = root.join("second home");
        std::fs::create_dir(&first).unwrap();
        std::fs::create_dir(&second).unwrap();
        Self {
            root,
            first,
            second,
        }
    }
}

impl Drop for FixtureDirs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn run_isolated_test(name: &str, env: &[(&str, &str)]) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--ignored"])
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}
{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

pub(crate) fn capture_logs() -> Arc<Mutex<String>> {
    use tracing::{Event as TraceEvent, Metadata, Subscriber, span};

    #[derive(Default)]
    struct Capture(Arc<Mutex<String>>);
    impl Subscriber for Capture {
        fn max_level_hint(&self) -> Option<tracing::metadata::LevelFilter> {
            Some(tracing::metadata::LevelFilter::TRACE)
        }
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
            span::Id::from_u64(1)
        }
        fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
        fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
        fn event(&self, event: &TraceEvent<'_>) {
            use std::fmt::Write;
            struct Values(String);
            impl tracing::field::Visit for Values {
                fn record_debug(
                    &mut self,
                    field: &tracing::field::Field,
                    value: &dyn std::fmt::Debug,
                ) {
                    writeln!(self.0, "{}={value:?}", field.name()).unwrap();
                }
            }
            let mut fields = Values(String::new());
            event.record(&mut fields);
            self.0.lock().unwrap().push_str(&fields.0);
        }
        fn enter(&self, _: &span::Id) {}
        fn exit(&self, _: &span::Id) {}
    }

    let capture = Capture::default();
    let output = Arc::clone(&capture.0);
    tracing::subscriber::set_global_default(capture).unwrap();
    output
}

/// One live answer, timed from before the public call.
pub(crate) struct Timed {
    pub(crate) first_text: Option<std::time::Duration>,
    pub(crate) total: std::time::Duration,
    pub(crate) outcome: crate::Outcome,
}

/// Times a submission by what the caller sees, including preparation and startup.
pub(crate) async fn timed(
    submit: impl Future<Output = Result<crate::Operation, crate::Error>>,
) -> Timed {
    let started = std::time::Instant::now();
    let operation = submit.await.unwrap();
    let mut events = operation.events().unwrap();
    let mut first_text = None;
    while let Some(event) = events.recv().await {
        if matches!(event, crate::Event::Text(_)) && first_text.is_none() {
            first_text = Some(started.elapsed());
        }
    }
    let outcome = operation.result().await;
    Timed {
        first_text,
        total: started.elapsed(),
        outcome,
    }
}

/// Count and total resident KiB of a process's descendants.
pub(crate) fn descendants(root: u32) -> (usize, u64) {
    let output = std::process::Command::new("/bin/ps")
        .args(["-axo", "pid=,ppid=,rss=,comm="])
        .output()
        .unwrap();
    let rows: Vec<(u32, u32, u64)> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.ends_with("/ps"))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let mut next = || fields.next()?.parse::<u64>().ok();
            Some((next()? as u32, next()? as u32, next()?))
        })
        .collect();
    let mut family = std::collections::BTreeSet::from([root]);
    loop {
        let before = family.len();
        family.extend(
            rows.iter()
                .filter(|(_, parent, _)| family.contains(parent))
                .map(|(pid, _, _)| *pid)
                .collect::<Vec<_>>(),
        );
        if family.len() == before {
            break;
        }
    }
    family.remove(&root);
    let members = rows.iter().filter(|(pid, _, _)| family.contains(pid));
    (family.len(), members.map(|(_, _, rss)| rss).sum())
}

/// Samples peak descendant memory every 100 ms until stopped.
pub(crate) struct PeakMemory {
    peak: std::sync::Arc<AtomicU64>,
    task: tokio::task::JoinHandle<()>,
}

impl PeakMemory {
    pub(crate) fn start(root: u32) -> Self {
        let peak = std::sync::Arc::new(AtomicU64::new(0));
        let sampled = std::sync::Arc::clone(&peak);
        let task = tokio::spawn(async move {
            loop {
                let (_, rss) = tokio::task::spawn_blocking(move || descendants(root))
                    .await
                    .unwrap();
                sampled.fetch_max(rss, Ordering::Relaxed);
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        });
        Self { peak, task }
    }

    pub(crate) fn stop(self) -> u64 {
        self.task.abort();
        self.peak.load(Ordering::Relaxed)
    }
}
