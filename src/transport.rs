//! Bounded primitives for provider adapters and their offline fixture peers.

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

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Records<R> {
    input: R,
    decoder: RecordDecoder,
}

#[cfg_attr(not(test), allow(dead_code))]
impl<R: AsyncBufRead + Unpin> Records<R> {
    pub(crate) fn new(input: R, record_limit: usize, wire_limit: usize) -> Self {
        Self {
            input,
            decoder: RecordDecoder::new(record_limit, wire_limit),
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
                return self.decoder.end().map(|()| None);
            }
            let (used, record) = self.decoder.feed(current)?;
            self.input.consume(used);
            if record.is_some() {
                return Ok(record);
            }
        }
    }
}

pub(crate) struct RecordDecoder {
    consumed: usize,
    record_limit: usize,
    wire_limit: usize,
    partial: Vec<u8>,
}

impl RecordDecoder {
    pub(crate) fn new(record_limit: usize, wire_limit: usize) -> Self {
        Self {
            consumed: 0,
            record_limit,
            wire_limit,
            partial: Vec::new(),
        }
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Result<(usize, Option<Vec<u8>>), Diagnostic> {
        let record_remaining = self.record_limit - self.partial.len();
        let wire_remaining = self.wire_limit - self.consumed;
        // Look one byte past the tighter limit. A newline counts only on the wire.
        let probe_len = record_remaining.min(wire_remaining).saturating_add(1);
        let bytes = &bytes[..bytes.len().min(probe_len)];
        let delimiter = bytes.iter().position(|byte| *byte == b'\n');
        let payload = delimiter.unwrap_or(bytes.len());
        let used = payload + usize::from(delimiter.is_some());
        if payload > record_remaining {
            return Err(Diagnostic::RecordLimit);
        }
        if used > wire_remaining {
            return Err(Diagnostic::WireLimit);
        }
        self.partial.extend_from_slice(&bytes[..payload]);
        self.consumed += used;
        let record = delimiter.map(|_| {
            if self.partial.last() == Some(&b'\r') {
                self.partial.pop();
            }
            std::mem::take(&mut self.partial)
        });
        Ok((used, record))
    }

    pub(crate) fn end(&self) -> Result<(), Diagnostic> {
        if self.partial.is_empty() {
            Ok(())
        } else {
            Err(Diagnostic::InvalidTerminal)
        }
    }
}

pub(crate) async fn http_json(
    response: &mut reqwest::Response,
    byte_limit: usize,
) -> Result<serde_json::Value, Diagnostic> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| Diagnostic::TransportFailed)?
    {
        if bytes.len().saturating_add(chunk.len()) > byte_limit {
            return Err(Diagnostic::WireLimit);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct ChildPeer {
    child: Child,
    group: i32,
    stderr: JoinHandle<io::Result<VecDeque<u8>>>,
    cleaned: bool,
}

#[cfg_attr(not(test), allow(dead_code))]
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

    #[allow(dead_code)]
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

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct ChildReport {
    pub(crate) exit: ExitStatus,
    pub(crate) escalated: bool,
}

#[allow(dead_code)]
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

#[allow(dead_code)]
fn group_exists(group: i32) -> bool {
    // Signal zero only checks whether the group still has members.
    if unsafe { libc::kill(-group, 0) } == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[allow(dead_code)]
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
