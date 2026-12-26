use super::{
    pipe::{CANCEL_BYTES, CONTROL_BYTES, OBSERVE_INTERVAL, Peer},
    process::{ChildPeer, Inspector, Process, SystemInspector, group_signal_result, signal_group},
    records::WireRecordDecoder,
    *,
};
use crate::Diagnostic;
use crate::{CliConfig, CliPolicy, CodexConfig, ConnectorConfig, Limits, Profile};
use crate::{connector::test_launch, profile::ResolvedProfile, testing::FixtureDirs};
use std::{
    collections::BTreeMap,
    os::unix::process::ExitStatusExt,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use std::{ffi::OsString, io, process::ExitStatus, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::{
    io::AsyncBufRead,
    time::{sleep, timeout},
};

fn spawn_child(
    profile: &ResolvedProfile,
    args: &[OsString],
    overlay: &[(OsString, OsString)],
) -> io::Result<ChildPeer> {
    ChildPeer::spawn(test_launch(profile, overlay), args)
}

fn spawn_pipe(
    profile: &ResolvedProfile,
    args: &[OsString],
    overlay: &[(OsString, OsString)],
) -> io::Result<CliPipe> {
    CliPipe::spawn(test_launch(profile, overlay), args)
}

async fn run_probe(
    profile: &ResolvedProfile,
    args: &[OsString],
    overlay: &[(OsString, OsString)],
) -> Result<(ExitStatus, Vec<u8>), Diagnostic> {
    probe(test_launch(profile, overlay), args).await
}

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn codex_profile(dirs: &FixtureDirs, home: Option<PathBuf>) -> Profile {
    Profile {
        id: "fixture-profile".into(),
        revision: 0,
        model: "fixture-model".into(),
        config: ConnectorConfig::Codex(CodexConfig {
            cli: CliConfig {
                executable: "/bin/sh".into(),
                search_path: vec!["/bin".into(), "/usr/bin".into()],
                workspace: dirs.root.clone(),
                login_home: dirs.root.clone(),
                environment: BTreeMap::from([(
                    "CODEX_HOME".into(),
                    "forbidden inherited value".into(),
                )]),
                credential: None,
                policy: CliPolicy::default(),
            },
            home,
            filesystem: None,
        }),
        limits: Limits::default(),
    }
}

#[tokio::test]
async fn decodes_records_across_reads() {
    let fixtures = [
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"text":"한"}}"#,
        r#"{"type":"stream_event","event":{"delta":{"text":"한"}}}"#,
        r#"{"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"delta":"한"}}"#,
        r#"{"message":{"content":"한"},"done":false}"#,
    ];
    for fixture in fixtures {
        let (mut send, recv) = tokio::io::duplex(1);
        let mut lines = WireRecords::new(BufReader::new(recv), 100, 200);
        let expected: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let payload = format!("{fixture}\r\n");
        let ((), actual) = tokio::join!(
            async {
                send.write_all(payload.as_bytes()).await.unwrap();
                drop(send);
            },
            async {
                let actual = lines.next().await.unwrap().unwrap();
                assert_eq!(lines.next().await, Ok(None));
                serde_json::from_slice::<serde_json::Value>(&actual).unwrap()
            },
        );
        assert_eq!(actual, expected);
    }
}

#[tokio::test]
async fn bounds_records_and_rejects_partial_framing() {
    assert_eq!(
        WireRecords::new(&b"abc\n"[..], 2, 16).next().await,
        Err(Diagnostic::RecordLimit)
    );
    assert_eq!(
        WireRecords::new(&b"abc\n"[..], 3, 3).next().await,
        Err(Diagnostic::WireLimit)
    );
    assert_eq!(
        WireRecords::new(&b"abc"[..], 3, 3).next().await,
        Err(Diagnostic::InvalidTerminal)
    );
}

#[test]
fn reports_the_first_exceeded_limit_across_chunk_boundaries() {
    let input = b"ok\nabcdef\n";
    for (record_limit, wire_limit, expected) in [
        (4, 6, Diagnostic::WireLimit),
        (4, 7, Diagnostic::RecordLimit),
        (4, 8, Diagnostic::RecordLimit),
        (6, 9, Diagnostic::WireLimit),
    ] {
        for split in 0..=input.len() {
            let mut decoder = WireRecordDecoder::new(record_limit, wire_limit);
            let mut error = None;
            'chunks: for mut chunk in [&input[..split], &input[split..]] {
                while !chunk.is_empty() {
                    match decoder.feed(chunk) {
                        Ok((used, _)) => chunk = &chunk[used..],
                        Err(diagnostic) => {
                            error = Some(diagnostic);
                            break 'chunks;
                        }
                    }
                }
            }
            assert_eq!(error, Some(expected), "split at {split}");
        }
    }
}

#[tokio::test]
async fn uses_profile_codex_home_for_probe_and_worker() {
    use tokio::io::AsyncReadExt;

    async fn observe(profile: &ResolvedProfile, role: &str) -> String {
        let command = r#"printf '%s\n%s\n%s\n' "$1" "${CODEX_HOME-unset}" "$HOME""#;
        let mut child =
            spawn_child(profile, &args(&["-c", command, "fixture", role]), &[]).unwrap();
        let mut output = String::new();
        child
            .take_stdout()
            .unwrap()
            .read_to_string(&mut output)
            .await
            .unwrap();
        assert!(child.wait().await.unwrap().success());
        output
    }
    let dirs = FixtureDirs::new();
    let first = ResolvedProfile::resolve(&codex_profile(&dirs, Some(dirs.first.clone()))).unwrap();
    let second =
        ResolvedProfile::resolve(&codex_profile(&dirs, Some(dirs.second.clone()))).unwrap();
    let default = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let (probe, worker, default) = tokio::join!(
        observe(&first, "probe"),
        observe(&second, "worker"),
        observe(&default, "default"),
    );
    let root = dirs.root.canonicalize().unwrap();
    assert_eq!(
        probe,
        format!(
            "probe\n{}\n{}\n",
            root.join("first home").display(),
            root.display()
        )
    );
    assert_eq!(
        worker,
        format!(
            "worker\n{}\n{}\n",
            root.join("second home").display(),
            root.display()
        )
    );
    assert_eq!(default, format!("default\nunset\n{}\n", root.display()));
}

#[test]
fn rejects_invalid_codex_home_before_spawn() {
    let dirs = FixtureDirs::new();
    let file = dirs.root.join("not-a-directory");
    std::fs::File::create_new(&file).unwrap();
    for invalid in [
        PathBuf::from("relative"),
        dirs.root.join("missing"),
        file.clone(),
    ] {
        assert!(matches!(
            ResolvedProfile::resolve(&codex_profile(&dirs, Some(invalid))),
            Err(crate::Error::InvalidProfile)
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dirs.second, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Privileged test users may retain read access despite mode bits.
        if dirs.second.read_dir().is_err() {
            assert!(matches!(
                ResolvedProfile::resolve(&codex_profile(&dirs, Some(dirs.second.clone()))),
                Err(crate::Error::InvalidProfile)
            ));
        }
        std::fs::set_permissions(&dirs.second, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn bounds_supervised_cleanup() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let command = "trap '' TERM; printf 'ready\\n'; while :; do sleep 30; done";
    let mut child = spawn_child(&profile, &args(&["-c", command]), &[]).unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let mut ready = String::new();
    timeout(Duration::from_secs(2), stdout.read_line(&mut ready))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ready, "ready\n");
    let report = timeout(
        Duration::from_secs(2),
        child.shutdown(Duration::from_millis(200)),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(report.escalated);
    assert_eq!(report.exit.signal(), Some(libc::SIGKILL));
    assert_eq!(
        timeout(Duration::from_secs(2), stdout.read_line(&mut String::new()))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn drains_stderr_with_a_bounded_tail() {
    let dirs = FixtureDirs::new();
    let mut profile = codex_profile(&dirs, None);
    profile.limits.stderr_bytes = 4;
    let profile = ResolvedProfile::resolve(&profile).unwrap();
    let command = "head -c 2097152 /dev/zero >&2 && printf private-tail >&2";
    let mut child = spawn_child(&profile, &args(&["-c", command]), &[]).unwrap();
    let exit = timeout(Duration::from_secs(5), child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(exit.success());
    assert_eq!(child.stderr_tail().await.unwrap(), b"tail".to_vec());
}

/// Waits until the child has exited, without reaping it.
async fn await_unreaped_exit(pid: i32) {
    timeout(Duration::from_secs(5), async {
        loop {
            // SAFETY: Zeroed siginfo is valid. WNOWAIT leaves the child waitable.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: info is live, aligned, and writable for the duration of waitid.
            let result = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT | libc::WNOHANG,
                )
            };
            assert_eq!(result, 0, "{}", io::Error::last_os_error());
            // SAFETY: waitid initialized the child status, or left si_pid zero.
            if unsafe { info.si_pid() } == pid {
                return;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("fixture CLI did not exit");
}

#[tokio::test]
async fn shutdown_reaps_an_exited_child() {
    use tokio::io::AsyncReadExt;

    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let mut child = spawn_child(&profile, &args(&["-c", "printf done"]), &[]).unwrap();
    let mut output = String::new();
    child
        .take_stdout()
        .unwrap()
        .read_to_string(&mut output)
        .await
        .unwrap();
    assert_eq!(output, "done");
    await_unreaped_exit(child.group).await;
    #[cfg(target_os = "macos")]
    assert_eq!(
        signal_group(child.group, libc::SIGTERM)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EPERM)
    );
    let report = child.shutdown(Duration::from_millis(400)).await.unwrap();
    assert!(report.exit.success() && report.clean && !report.escalated);
}

#[test]
fn preserves_group_permission_errors() {
    for reaped in [false, true] {
        for exists in [false, true] {
            let check = |code| {
                group_signal_result(io::Error::from_raw_os_error(code), reaped, exists)
                    .map_err(|error| error.raw_os_error())
            };
            let expected = if reaped && !exists {
                Ok(())
            } else {
                Err(Some(libc::EPERM))
            };
            assert_eq!(check(libc::EPERM), expected, "{reaped} {exists}");
            assert_eq!(check(libc::ESRCH), Ok(()));
            assert_eq!(check(libc::EINVAL), Err(Some(libc::EINVAL)));
        }
    }
}

async fn line(stdout: &mut (impl AsyncBufRead + Unpin)) -> String {
    let mut line = String::new();
    timeout(Duration::from_secs(5), stdout.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    line.trim_end().to_owned()
}

#[tokio::test]
async fn interrupt_signals_only_the_cli() {
    // Perl can handle SIGINT even where a shell starts background jobs ignoring it.
    // SIGUSR1 can be handled before a pending SIGINT, so the helper reports
    // only after another pass through its loop.
    let script = r#"
        $| = 1;
        my $helper = fork;
        if ($helper == 0) {
            $SIG{INT} = sub { print "helper int\n" };
            my $passes = 0;
            $SIG{USR1} = sub { $passes = 1 };
            print "ready\n";
            while (1) {
                select undef, undef, undef, 0.05;
                if ($passes && $passes++ > 2) {
                    print "helper done\n";
                    $passes = 0;
                }
            }
        }
        $SIG{INT} = sub { print "cli int\n"; kill "USR1", $helper };
        print "ready\n";
        select undef, undef, undef, 0.05 while 1;
    "#;
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let mut child = spawn_child(
        &profile,
        &args(&["-c", r#"exec /usr/bin/perl -e "$1""#, "fixture", script]),
        &[],
    )
    .unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    assert_eq!(line(&mut stdout).await, "ready");
    assert_eq!(line(&mut stdout).await, "ready");
    child.interrupt().unwrap();
    assert_eq!(line(&mut stdout).await, "cli int");
    assert_eq!(line(&mut stdout).await, "helper done");

    // Control: the helper does report a SIGINT sent to the whole group.
    signal_group(child.group, libc::SIGINT).unwrap();
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(line(&mut stdout).await);
    }
    assert!(seen.contains(&"helper int".to_owned()), "{seen:?}");

    child.shutdown(Duration::from_secs(2)).await.unwrap();
    child.wait().await.unwrap();
    assert_eq!(
        child.interrupt().unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
}

/// Starts one helper in the CLI's group and one in its own group. Both print
/// their PID and ignore stdin EOF and SIGTERM. The CLI then waits for input.
const HELPERS: &str = r#"
    [ "$1" = forced ] && trap '' TERM
    helper='trap "" TERM HUP; echo $$; while :; do sleep 30; done'
    /bin/sh -c "$helper" </dev/null &
    set -m
    /bin/sh -c "$helper" </dev/null &
    set +m
    read go
    case "$1" in
        exit) exit 0 ;;
        crash) kill -KILL $$ ;;
        forced) while :; do sleep 30; done ;;
    esac
"#;

async fn spawn_helpers(profile: &ResolvedProfile, mode: &str) -> (CliPipe, Vec<(i32, Process)>) {
    let mut pipe = spawn_pipe(profile, &args(&["-c", HELPERS, "fixture", mode]), &[]).unwrap();
    let mut helpers = Vec::new();
    for _ in 0..2 {
        let record = timeout(Duration::from_secs(5), pipe.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let pid = std::str::from_utf8(&record).unwrap().parse().unwrap();
        helpers.push((pid, SystemInspector.inspect(pid).unwrap().unwrap()));
    }
    let Peer::Child(child) = &mut pipe.peer else {
        unreachable!()
    };
    let in_group = |(_, process): &&(i32, Process)| process.group == child.group;
    assert_eq!(helpers.iter().filter(in_group).count(), 1);
    child.observe();
    (pipe, helpers)
}

/// Also checks the rest of a group led by the process, such as a helper's children.
fn exited((pid, process): &(i32, Process)) -> bool {
    let gone = SystemInspector
        .inspect(*pid)
        .unwrap()
        .is_none_or(|current| current.start != process.start);
    gone && (process.group != *pid
        || SystemInspector
            .members(*pid)
            .unwrap()
            .iter()
            .all(|member| SystemInspector.inspect(*member).unwrap().is_none()))
}

/// Kills any fixture helper that a failing test leaves behind.
struct KillOnDrop(Vec<(i32, Process)>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        for helper in &self.0 {
            if matches!(SystemInspector.inspect(helper.0), Ok(Some(now)) if now.start == helper.1.start)
            {
                let _ = SystemInspector.signal(helper.0, libc::SIGKILL);
            }
        }
    }
}

#[tokio::test]
async fn cleanup_stops_helpers() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    for mode in ["exit", "crash", "forced"] {
        let (mut pipe, helpers) = spawn_helpers(&profile, mode).await;
        let guard = KillOnDrop(helpers);
        let Peer::Child(child) = &pipe.peer else {
            unreachable!()
        };
        if mode != "forced" {
            pipe.input
                .as_mut()
                .unwrap()
                .write_all(b"go\n")
                .await
                .unwrap();
            await_unreaped_exit(child.group).await;
        }
        assert!(pipe.shutdown(Duration::from_secs(2)).await, "{mode}");
        assert_eq!(
            pipe.wait().await.unwrap().success(),
            mode == "exit",
            "{mode}"
        );
        assert!(guard.0.iter().all(exited), "{mode}");
    }
}

const HELPER: i32 = 999_999;

struct FakeInspector {
    leader: i32,
    fail: bool,
    replaced: Arc<AtomicBool>,
    signals: Arc<Mutex<Vec<(i32, i32)>>>,
}

impl Inspector for FakeInspector {
    fn children(&self, pid: i32) -> io::Result<Vec<i32>> {
        if self.fail {
            return Err(io::Error::other("inspection failed"));
        }
        let visible = pid == self.leader && !self.replaced.load(Ordering::SeqCst);
        Ok(if visible { vec![HELPER] } else { Vec::new() })
    }

    fn members(&self, _: i32) -> io::Result<Vec<i32>> {
        Ok(Vec::new())
    }

    fn inspect(&self, pid: i32) -> io::Result<Option<Process>> {
        Ok((pid == HELPER).then(|| Process {
            parent: self.leader,
            group: HELPER,
            start: (1, u64::from(self.replaced.load(Ordering::SeqCst))),
        }))
    }

    fn signal(&self, pid: i32, signal: i32) -> io::Result<()> {
        self.signals.lock().unwrap().push((pid, signal));
        Ok(())
    }
}

#[tokio::test]
async fn reports_unstoppable_helpers() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    for (case, clean) in [("present", false), ("failed", false), ("stale", true)] {
        let mut child = spawn_child(&profile, &args(&["-c", "read line"]), &[]).unwrap();
        let replaced = Arc::new(AtomicBool::new(false));
        let signals = Arc::new(Mutex::new(Vec::new()));
        child.inspector = Box::new(FakeInspector {
            leader: child.group,
            fail: case == "failed",
            replaced: Arc::clone(&replaced),
            signals: Arc::clone(&signals),
        });
        child.observe();
        replaced.store(case == "stale", Ordering::SeqCst);
        let report = child.shutdown(Duration::from_millis(400)).await.unwrap();
        assert_eq!(report.clean, clean, "{case}");
        let signals = signals.lock().unwrap();
        if case == "present" {
            assert!(signals.contains(&(HELPER, libc::SIGTERM)));
            assert!(signals.contains(&(HELPER, libc::SIGKILL)));
        } else {
            assert!(signals.is_empty(), "{case}: {signals:?}");
        }
    }
}

#[tokio::test]
async fn drop_stops_known_helpers() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let (pipe, mut processes) = spawn_helpers(&profile, "forced").await;
    let Peer::Child(child) = &pipe.peer else {
        unreachable!()
    };
    let leader = SystemInspector.inspect(child.group).unwrap().unwrap();
    processes.push((child.group, leader));
    let guard = KillOnDrop(processes);
    drop(pipe);
    timeout(Duration::from_secs(2), async {
        while !guard.0.iter().all(exited) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropped_wait_can_resume() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    let mut child =
        spawn_child(&profile, &args(&["-c", "while :; do sleep 30; done"]), &[]).unwrap();
    tokio::select! {
        biased;
        exit = child.wait() => panic!("unexpected exit: {exit:?}"),
        () = std::future::ready(()) => {}
    }
    let report = child.shutdown(Duration::from_secs(2)).await.unwrap();
    assert!(report.clean);
    assert_eq!(child.wait().await.unwrap(), report.exit);
}

const FORKED: i32 = 999_998;

/// A helper that forks just after the first snapshot. Once the helper is
/// killed, its child is reparented and can't be found through it.
#[derive(Clone, Default)]
struct ForkingInspector {
    leader: i32,
    /// The fork appears only after the helper's SIGKILL, orphaned in its group.
    late: bool,
    signals: Arc<Mutex<Vec<(i32, i32)>>>,
}

impl ForkingInspector {
    fn sent(&self, pid: i32, signal: i32) -> bool {
        self.signals.lock().unwrap().contains(&(pid, signal))
    }

    fn signaled(&self) -> bool {
        !self.signals.lock().unwrap().is_empty()
    }
}

impl Inspector for ForkingInspector {
    fn children(&self, pid: i32) -> io::Result<Vec<i32>> {
        let helper_alive = !self.sent(HELPER, libc::SIGKILL);
        Ok(if pid == self.leader && helper_alive {
            vec![HELPER]
        } else if pid == HELPER
            && helper_alive
            && !self.late
            && self.signaled()
            && !self.sent(FORKED, libc::SIGKILL)
        {
            vec![FORKED]
        } else {
            Vec::new()
        })
    }

    fn members(&self, group: i32) -> io::Result<Vec<i32>> {
        let orphaned = self.late && group == HELPER && self.sent(HELPER, libc::SIGKILL);
        Ok(if orphaned { vec![FORKED] } else { Vec::new() })
    }

    fn inspect(&self, pid: i32) -> io::Result<Option<Process>> {
        let alive = !self.sent(pid, libc::SIGKILL);
        let process = |parent| Process {
            parent,
            group: HELPER,
            start: (1, 0),
        };
        Ok(match pid {
            HELPER if alive => Some(process(self.leader)),
            FORKED if self.late => (alive && self.sent(HELPER, libc::SIGKILL)).then(|| process(1)),
            FORKED if alive && self.signaled() => {
                let orphan = self.sent(HELPER, libc::SIGKILL);
                Some(process(if orphan { 1 } else { HELPER }))
            }
            _ => None,
        })
    }

    fn signal(&self, pid: i32, signal: i32) -> io::Result<()> {
        // Model a helper that ignores SIGTERM and forks only under SIGKILL handling.
        if signal != libc::SIGTERM {
            self.signals.lock().unwrap().push((pid, signal));
        }
        Ok(())
    }
}

#[tokio::test]
async fn kill_includes_children_forked_after_the_snapshot() {
    let dirs = FixtureDirs::new();
    let profile = ResolvedProfile::resolve(&codex_profile(&dirs, None)).unwrap();
    for (dropped, late) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut child = spawn_child(&profile, &args(&["-c", "read line"]), &[]).unwrap();
        let inspector = ForkingInspector {
            leader: child.group,
            late,
            ..Default::default()
        };
        child.inspector = Box::new(inspector.clone());
        child.observe();
        if dropped {
            drop(child);
            // The first signal can't reach a late fork, so a background task must.
            let _ = timeout(Duration::from_secs(2), async {
                while late && !inspector.sent(FORKED, libc::SIGKILL) {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await;
        } else {
            let report = child.shutdown(Duration::from_millis(400)).await.unwrap();
            assert!(report.clean && report.escalated);
        }
        for pid in [HELPER, FORKED] {
            assert!(inspector.sent(pid, libc::SIGKILL), "{dropped} {late} {pid}");
        }
    }
}

fn pipe(
    input: tokio::io::DuplexStream,
    output: tokio::io::DuplexStream,
    limits: &Limits,
) -> CliPipe {
    CliPipe::scripted(input, output, limits, ExitStatus::from_raw(0))
}

#[tokio::test]
async fn pipe_reads_while_writing() {
    use tokio::io::AsyncReadExt;

    let (input, mut peer_input) = tokio::io::duplex(64);
    let (mut peer_output, output) = tokio::io::duplex(64);
    let mut pipe = pipe(input, output, &Limits::default());
    let prompt: Vec<u8> = (0..4096).map(|index| b'a' + (index % 26) as u8).collect();
    let records: Vec<Vec<u8>> = (0..64)
        .map(|index| format!("{index:063}").into_bytes())
        .collect();
    pipe.queue_prompt(prompt.clone());
    pipe.close_input();
    let peer = async {
        for record in &records {
            peer_output.write_all(record).await.unwrap();
            peer_output.write_all(b"\n").await.unwrap();
        }
        let mut received = Vec::new();
        peer_input.read_to_end(&mut received).await.unwrap();
        drop(peer_output);
        received
    };
    let client = async {
        let mut seen = Vec::new();
        while let Some(record) = pipe.next().await.unwrap() {
            seen.push(record);
        }
        seen
    };
    let (received, seen) = timeout(Duration::from_secs(2), async { tokio::join!(peer, client) })
        .await
        .unwrap();
    assert_eq!(received, prompt);
    assert_eq!(seen, records);
}

/// Polls `next()` until it's pending, then drops it.
async fn poll_and_drop(pipe: &mut CliPipe) {
    tokio::select! {
        biased;
        result = pipe.next() => panic!("unexpected result: {result:?}"),
        () = std::future::ready(()) => {}
    }
}

#[tokio::test]
async fn dropped_pipe_poll_keeps_its_place() {
    use tokio::io::AsyncReadExt;

    let (input, mut peer_input) = tokio::io::duplex(4);
    let (mut peer_output, output) = tokio::io::duplex(64);
    let mut pipe = pipe(input, output, &Limits::default());
    pipe.queue_prompt(b"exact prompt".to_vec());
    pipe.close_input();
    peer_output.write_all(b"par").await.unwrap();
    poll_and_drop(&mut pipe).await;

    let mut first = [0; 4];
    peer_input.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"exac");
    let peer = async {
        let mut rest = Vec::new();
        peer_input.read_to_end(&mut rest).await.unwrap();
        peer_output.write_all(b"tial\n").await.unwrap();
        rest
    };
    let (rest, record) = timeout(Duration::from_secs(2), async {
        tokio::join!(peer, pipe.next())
    })
    .await
    .unwrap();
    assert_eq!(rest, b"t prompt");
    assert_eq!(record, Ok(Some(b"partial".to_vec())));
}

#[tokio::test]
async fn broken_input_keeps_buffered_result() {
    let (input, peer_input) = tokio::io::duplex(4);
    let (mut peer_output, output) = tokio::io::duplex(64);
    let mut pipe = pipe(input, output, &Limits::default());
    pipe.queue_prompt(b"longer than the pipe".to_vec());
    poll_and_drop(&mut pipe).await;
    peer_output.write_all(b"{\"result\":1}\n").await.unwrap();
    drop((peer_input, peer_output));
    assert_eq!(pipe.next().await, Ok(Some(b"{\"result\":1}".to_vec())));
    assert_eq!(pipe.next().await, Ok(None));
}

#[tokio::test]
async fn buffered_returns_only_records_already_read() {
    let (input, _peer_input) = tokio::io::duplex(4);
    let (mut peer_output, output) = tokio::io::duplex(64);
    let mut pipe = pipe(input, output, &Limits::default());
    peer_output.write_all(b"one\ntwo\nthr").await.unwrap();
    assert_eq!(pipe.next().await, Ok(Some(b"one".to_vec())));
    peer_output.write_all(b"ee\n").await.unwrap();
    assert_eq!(pipe.buffered(), Ok(Some(b"two".to_vec())));
    assert_eq!(pipe.buffered(), Ok(None));
    assert_eq!(pipe.next().await, Ok(Some(b"three".to_vec())));
}

#[tokio::test]
async fn control_queue_reserves_cancellation() {
    let (input, _peer_input) = tokio::io::duplex(4);
    let (_peer_output, output) = tokio::io::duplex(4);
    let mut pipe = pipe(input, output, &Limits::default());
    // The prompt has its own limit and doesn't use this budget.
    pipe.queue_prompt(vec![b'p'; 2 * CONTROL_BYTES]);
    let normal = vec![b'n'; CONTROL_BYTES - CANCEL_BYTES];
    assert_eq!(pipe.queue_control(normal, false), Ok(()));
    assert_eq!(
        pipe.queue_control(vec![b'x'], false),
        Err(Diagnostic::TransportFailed)
    );
    assert_eq!(pipe.queue_control(vec![b'c'; CANCEL_BYTES], true), Ok(()));
    assert_eq!(
        pipe.queue_control(vec![b'c'], true),
        Err(Diagnostic::TransportFailed)
    );
}

fn claude_profile(dirs: &FixtureDirs, environment: &[(&str, &str)]) -> ResolvedProfile {
    let mut profile = codex_profile(dirs, None);
    let ConnectorConfig::Codex(codex) = profile.config else {
        unreachable!()
    };
    let mut cli = codex.cli;
    cli.environment = environment
        .iter()
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
    profile.config = ConnectorConfig::Claude(cli.into());
    ResolvedProfile::resolve(&profile).unwrap()
}

#[tokio::test]
async fn child_environment_is_exact() {
    let dirs = FixtureDirs::new();
    let profile = claude_profile(&dirs, &[("LANG", "C"), ("SHARED", "profile")]);
    let env = [("SHARED", "connector"), ("ADAPTER", "1")]
        .map(|(name, value)| (OsString::from(name), OsString::from(value)));
    let script = args(&["-c", "pwd -P; /usr/bin/env; true"]);
    let mut pipe = spawn_pipe(&profile, &script, &env).unwrap();
    pipe.close_input();
    let mut lines = Vec::new();
    while let Some(record) = pipe.next().await.unwrap() {
        lines.push(String::from_utf8(record).unwrap());
    }
    assert!(pipe.wait().await.unwrap().success());
    assert!(pipe.shutdown(Duration::from_secs(2)).await);

    let root = dirs.root.canonicalize().unwrap().display().to_string();
    assert_eq!(lines.remove(0), root);
    // `/bin/sh` sets these itself.
    lines.retain(|line| {
        !["PWD=", "SHLVL=", "_="]
            .iter()
            .any(|name| line.starts_with(name))
    });
    lines.sort();
    let mut expected = vec![
        "ADAPTER=1".to_owned(),
        format!("HOME={root}"),
        "LANG=C".to_owned(),
        "PATH=/bin:/usr/bin".to_owned(),
        "SHARED=connector".to_owned(),
    ];
    expected.sort();
    assert_eq!(lines, expected);
}

#[tokio::test]
async fn codex_home_overrides_launch_environment_for_pipe_and_probe() {
    let dirs = FixtureDirs::new();
    let args = args(&["-c", r#"printf '%s\n' "${CODEX_HOME-unset}""#]);
    let env = [("CODEX_HOME".into(), "overlay".into())];
    for (home, expected) in [
        (None, "unset".to_owned()),
        (
            Some(dirs.first.clone()),
            dirs.first.canonicalize().unwrap().display().to_string(),
        ),
    ] {
        let profile = ResolvedProfile::resolve(&codex_profile(&dirs, home)).unwrap();
        let mut pipe = spawn_pipe(&profile, &args, &env).unwrap();
        pipe.close_input();
        assert_eq!(
            pipe.next().await.unwrap().as_deref(),
            Some(expected.as_bytes())
        );
        assert!(pipe.wait().await.unwrap().success());
        assert!(pipe.shutdown(Duration::from_secs(2)).await);
        let (exit, output) = run_probe(&profile, &args, &env).await.unwrap();
        assert!(exit.success());
        assert_eq!(output, format!("{expected}\n").as_bytes());
    }
}

#[tokio::test]
async fn probe_is_bounded_and_cleaned_up() {
    let dirs = FixtureDirs::new();
    let mut profile = claude_profile(&dirs, &[]);
    profile.profile.limits.record_bytes = 8;
    let run = async |script: &str| run_probe(&profile, &args(&["-c", script]), &[]).await;

    let (exit, output) = run("printf 12345678; exit 3").await.unwrap();
    assert_eq!((exit.code(), output), (Some(3), b"12345678".to_vec()));
    assert!(matches!(
        run("printf 123456789").await,
        Err(Diagnostic::RecordLimit)
    ));

    let pid_file = dirs.first.join("pid");
    let script = format!(
        "echo $$ > '{}'; while :; do sleep 30; done",
        pid_file.display()
    );
    let stalled = args(&["-c", &script]);
    let mut stalled = Box::pin(run_probe(&profile, &stalled, &[]));
    let pid = timeout(Duration::from_secs(5), async {
        loop {
            tokio::select! {
                result = &mut stalled => panic!("unexpected result: {result:?}"),
                () = tokio::time::sleep(Duration::from_millis(10)) => {}
            }
            let text = std::fs::read_to_string(&pid_file).unwrap_or_default();
            if let Ok(pid) = text.trim().parse::<i32>() {
                break pid;
            }
        }
    })
    .await
    .unwrap();
    let process = SystemInspector.inspect(pid).unwrap().unwrap();
    let guard = KillOnDrop(vec![(pid, process)]);
    drop(stalled);
    std::fs::remove_file(&pid_file).unwrap();
    timeout(Duration::from_secs(2), async {
        while !guard.0.iter().all(exited) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropping_a_probe_stops_an_observed_helper_after_its_parent_exits() {
    let dirs = FixtureDirs::new();
    let profile = claude_profile(&dirs, &[]);
    let script = r#"
        $| = 1;
        my $helper = fork;
        die "fork failed" unless defined $helper;
        if ($helper == 0) {
            setpgrp(0, 0) or die "setpgrp failed";
            open my $pid, ">", "helper.pid" or die $!;
            print $pid "$$\n";
            close $pid;
            select undef, undef, undef, 1 while 1;
        }
        while (!-e "release") { select undef, undef, undef, 0.01; }
        exit 0;
    "#;
    let args = args(&["-c", r#"exec /usr/bin/perl -e "$1""#, "fixture", script]);
    let mut probe = Box::pin(run_probe(&profile, &args, &[]));
    let root = &dirs.root;
    let (pid, process) = timeout(Duration::from_secs(5), async {
        loop {
            tokio::select! {
                result = &mut probe => panic!("probe exited before its helper: {result:?}"),
                () = sleep(Duration::from_millis(10)) => {}
            }
            if let Ok(pid) = std::fs::read_to_string(root.join("helper.pid"))
                && let Ok(pid) = pid.trim().parse()
            {
                let process = SystemInspector.inspect(pid).unwrap().unwrap();
                break (pid, process);
            }
        }
    })
    .await
    .unwrap();
    let guard = KillOnDrop(vec![(pid, process)]);
    assert_eq!(process.group, pid);
    // Keep the parent available for a full observation interval.
    tokio::select! {
        result = &mut probe => panic!("probe exited before its helper: {result:?}"),
        () = sleep(OBSERVE_INTERVAL * 2) => {}
    }
    std::fs::write(root.join("release"), []).unwrap();
    await_unreaped_exit(process.parent).await;
    drop(probe);
    timeout(Duration::from_secs(2), async {
        while !guard.0.iter().all(exited) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[test]
fn record_limits_restart_without_losing_input() {
    let mut decoder = WireRecordDecoder::new(12, 15);
    assert_eq!(
        decoder.feed(b"one\r\nrest").unwrap(),
        (5, Some(b"one".to_vec()))
    );
    assert_eq!(decoder.last_record_bytes, 5);
    decoder.reset_limits(6, 8).unwrap();
    assert_eq!(decoder.feed(b"prefix").unwrap(), (6, None));
    assert_eq!(decoder.reset_limits(5, 8), Err(Diagnostic::RecordLimit));
    assert_eq!(decoder.reset_limits(8, 5), Err(Diagnostic::WireLimit));
    decoder.reset_limits(6, 7).unwrap();
    assert_eq!(decoder.feed(b"\n").unwrap(), (1, Some(b"prefix".to_vec())));
    assert_eq!(decoder.last_record_bytes, 7);
    assert_eq!(decoder.feed(b"x"), Err(Diagnostic::WireLimit));
}
