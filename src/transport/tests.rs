use super::*;
use crate::{CliConfig, CliPolicy, CodexProfileConfig, Limits, Profile};
use std::{
    collections::BTreeMap,
    os::unix::process::ExitStatusExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub(crate) struct FixtureDirs {
    root: PathBuf,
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
        let _ = std::fs::remove_dir(&self.first);
        let _ = std::fs::remove_dir(&self.second);
        let _ = std::fs::remove_dir(&self.root);
    }
}

fn codex_profile(dirs: &FixtureDirs, home: Option<PathBuf>) -> Profile {
    Profile {
        id: "fixture-profile".into(),
        revision: 0,
        model: "fixture-model".into(),
        config: ProfileConfig::Codex(CodexProfileConfig {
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
        let mut lines = Records::new(BufReader::new(recv), 100, 200);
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
        Records::new(&b"abc\n"[..], 2, 16).next().await,
        Err(Diagnostic::RecordLimit)
    );
    assert_eq!(
        Records::new(&b"abc\n"[..], 3, 3).next().await,
        Err(Diagnostic::WireLimit)
    );
    assert_eq!(
        Records::new(&b"abc"[..], 3, 3).next().await,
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
            let mut decoder = RecordDecoder::new(record_limit, wire_limit);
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
        let mut child = ChildPeer::spawn(profile, ["-c", command, "fixture", role]).unwrap();
        let mut output = String::new();
        child
            .take_stdout()
            .unwrap()
            .read_to_string(&mut output)
            .await
            .unwrap();
        assert!(child.wait().await.unwrap().exit.success());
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
    let mut child = ChildPeer::spawn(&profile, ["-c", command]).unwrap();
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
    let mut child = ChildPeer::spawn(&profile, ["-c", command]).unwrap();
    let report = timeout(Duration::from_secs(5), child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(report.exit.success());
    assert_eq!(child.stderr_tail().await.unwrap(), b"tail".to_vec());
}
