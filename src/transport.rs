//! Bounded primitives for provider adapters and their offline fixture peers.
#![allow(dead_code)] // The first production adapter is wired in P1-M4.

use crate::{Diagnostic, ProfileConfig, profile::ResolvedProfile};
use std::{
    collections::VecDeque,
    ffi::OsStr,
    io,
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt},
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};

pub(crate) struct Records<R> {
    input: R,
    consumed: usize,
    record_limit: usize,
    wire_limit: usize,
    record: Vec<u8>,
}

impl<R: AsyncBufRead + Unpin> Records<R> {
    pub(crate) fn new(input: R, record_limit: usize, wire_limit: usize) -> Self {
        Self {
            input,
            consumed: 0,
            record_limit,
            wire_limit,
            record: Vec::new(),
        }
    }

    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, Diagnostic> {
        loop {
            let current = self
                .input
                .fill_buf()
                .await
                .map_err(|_| Diagnostic::TransportFailed)?;
            if current.is_empty() {
                return if self.record.is_empty() {
                    Ok(None)
                } else {
                    Err(Diagnostic::InvalidTerminal)
                };
            }
            let delimiter = current.iter().position(|byte| *byte == b'\n');
            let payload = delimiter.unwrap_or(current.len());
            let used = payload + usize::from(delimiter.is_some());
            if self.record.len().saturating_add(payload) > self.record_limit {
                return Err(Diagnostic::RecordLimit);
            }
            if self.consumed.saturating_add(used) > self.wire_limit {
                return Err(Diagnostic::WireLimit);
            }
            self.record.extend_from_slice(&current[..payload]);
            self.input.consume(used);
            self.consumed += used;
            if delimiter.is_some() {
                if self.record.last() == Some(&b'\r') {
                    self.record.pop();
                }
                return Ok(Some(std::mem::take(&mut self.record)));
            }
        }
    }
}

pub(crate) async fn single_json<R: AsyncRead + Unpin>(
    input: R,
    byte_limit: usize,
) -> Result<serde_json::Value, Diagnostic> {
    let mut input = input.take((byte_limit as u64).saturating_add(1));
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| Diagnostic::TransportFailed)?;
    if bytes.len() > byte_limit {
        return Err(Diagnostic::WireLimit);
    }
    serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)
}

pub(crate) struct ChildPeer {
    child: Child,
    group: i32,
    stderr: JoinHandle<io::Result<VecDeque<u8>>>,
    cleaned: bool,
}

impl ChildPeer {
    pub(crate) fn spawn(
        profile: &ResolvedProfile,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    ) -> io::Result<Self> {
        let (cli, codex_home) = match &profile.profile.config {
            ProfileConfig::Qwen(cli) | ProfileConfig::Claude(cli) => (cli, None),
            ProfileConfig::Codex(codex) => (&codex.cli, codex.home.as_ref()),
            ProfileConfig::Ollama(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a CLI profile",
                ));
            }
        };
        let mut command = Command::new(&cli.executable);
        let path = std::env::join_paths(&cli.search_path)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        command
            .args(args)
            .current_dir(&cli.workspace)
            .env_clear()
            .envs(&cli.environment)
            .env("PATH", path)
            .env("HOME", &cli.login_home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .process_group(0);
        if matches!(profile.profile.config, ProfileConfig::Codex(_)) {
            command.env_remove("CODEX_HOME");
            if let Some(home) = codex_home {
                command.env("CODEX_HOME", home);
            }
        }
        let mut child = command.spawn()?;
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| io::Error::other("unavailable child process group"))?;
        let stderr = child.stderr.take().expect("piped stderr");
        Ok(Self {
            child,
            group,
            stderr: tokio::spawn(drain_tail(stderr, profile.profile.limits.stderr_bytes)),
            cleaned: false,
        })
    }

    pub(crate) fn take_stdout(&mut self) -> Option<tokio::process::ChildStdout> {
        self.child.stdout.take()
    }

    pub(crate) fn take_stdin(&mut self) -> Option<tokio::process::ChildStdin> {
        self.child.stdin.take()
    }

    pub(crate) async fn shutdown(&mut self, budget: Duration) -> io::Result<ChildReport> {
        drop(self.child.stdin.take());
        signal_group(self.group, libc::SIGTERM)?;
        let (exit, escalated) = match timeout(budget / 2, self.child.wait()).await {
            Ok(result) => (result?, group_exists(self.group)),
            Err(_) => {
                signal_group(self.group, libc::SIGKILL)?;
                let exit = timeout(budget / 2, self.child.wait()).await.map_err(|_| {
                    io::Error::new(io::ErrorKind::TimedOut, "child reap timed out")
                })??;
                (exit, true)
            }
        };
        if escalated {
            signal_group(self.group, libc::SIGKILL)?;
        }
        self.cleaned = true;
        Ok(ChildReport { exit, escalated })
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ChildReport> {
        let exit = self.child.wait().await?;
        let escalated = group_exists(self.group);
        if escalated {
            signal_group(self.group, libc::SIGKILL)?;
        }
        self.cleaned = true;
        Ok(ChildReport { exit, escalated })
    }

    pub(crate) async fn stderr_tail(&mut self) -> io::Result<VecDeque<u8>> {
        (&mut self.stderr).await.map_err(io::Error::other)?
    }
}

impl Drop for ChildPeer {
    fn drop(&mut self) {
        if !self.cleaned {
            let _ = signal_group(self.group, libc::SIGKILL);
        }
        self.stderr.abort();
    }
}

pub(crate) struct ChildReport {
    pub(crate) exit: ExitStatus,
    pub(crate) escalated: bool,
}

fn signal_group(group: i32, signal: i32) -> io::Result<()> {
    // The child was spawned as the leader of a new process group. Negating
    // its positive ID sends the signal to that group.
    if unsafe { libc::kill(-group, signal) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}

fn group_exists(group: i32) -> bool {
    // Signal zero only checks whether the group still has members.
    if unsafe { libc::kill(-group, 0) } == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

async fn drain_tail(
    mut input: impl AsyncRead + Unpin,
    capacity: usize,
) -> io::Result<VecDeque<u8>> {
    let mut tail = VecDeque::new();
    let mut buf = [0; 4096];
    loop {
        let length = input.read(&mut buf).await?;
        if length == 0 {
            return Ok(tail);
        }
        if length >= capacity {
            tail.clear();
            tail.extend(&buf[length - capacity..length]);
        } else {
            let excess = tail.len().saturating_add(length).saturating_sub(capacity);
            tail.drain(..excess);
            tail.extend(&buf[..length]);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
