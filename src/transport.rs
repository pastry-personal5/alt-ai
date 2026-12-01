//! Bounded primitives for provider adapters and their offline fixture peers.

use crate::{Diagnostic, ProfileConfig, profile::ResolvedProfile};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::OsStr,
    io,
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt},
    process::{Child, Command},
    task::JoinHandle,
    time::{Instant, sleep, timeout},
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
    inspector: Box<dyn Inspector>,
    /// Start times of observed processes, or `None` where one couldn't be read.
    known: BTreeMap<i32, Option<(u64, u64)>>,
    /// A failed listing could have missed a descendant.
    unverified: bool,
    exit: Option<ExitStatus>,
    /// Once the group is gone, its ID can be reused and must not be signaled.
    group_gone: bool,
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
            inspector: Box::new(SystemInspector),
            known: BTreeMap::new(),
            unverified: false,
            exit: None,
            group_gone: false,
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

    /// Interrupts only the CLI process, not its group.
    pub(crate) fn interrupt(&self) -> io::Result<()> {
        let pid = self
            .child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .ok_or(io::ErrorKind::NotFound)?;
        self.inspector.signal(pid, libc::SIGINT)
    }

    /// Records visible descendants and forgets processes confirmed gone.
    pub(crate) fn observe(&mut self) {
        let mut parents = Vec::new();
        if self.exit.is_none() {
            parents.push(self.group);
        }
        if !self.group_gone {
            match self.inspector.members(self.group) {
                Ok(members) => {
                    let group = self.group;
                    for pid in members {
                        self.learn(pid, |process| process.group == group);
                    }
                }
                Err(_) => self.unverified = true,
            }
        }
        let inspector = &self.inspector;
        self.known
            .retain(|pid, start| match inspector.inspect(*pid) {
                Ok(Some(process)) => start.is_none_or(|start| start == process.start),
                Ok(None) => false,
                Err(_) => true,
            });
        parents.extend(self.known.keys().copied());
        let mut next = 0;
        while let Some(&parent) = parents.get(next) {
            next += 1;
            let Ok(children) = self.inspector.children(parent) else {
                self.unverified = true;
                continue;
            };
            // The parent's PID may have been reused since it was recorded.
            if parent != self.group && !self.is_current(parent) {
                continue;
            }
            for pid in children {
                if self.learn(pid, |process| process.parent == parent) && !parents.contains(&pid) {
                    parents.push(pid);
                }
            }
        }
    }

    /// Returns whether the process is owned and wasn't already known.
    fn learn(&mut self, pid: i32, owned: impl Fn(&Process) -> bool) -> bool {
        if pid == self.group {
            return false;
        }
        let start = match self.inspector.inspect(pid) {
            Ok(Some(process)) if owned(&process) => Some(process.start),
            Ok(_) => return false,
            // Keep it until its PID is free, but never signal it.
            Err(_) if self.known.contains_key(&pid) => return false,
            Err(_) => None,
        };
        self.known.insert(pid, start) != Some(start)
    }

    fn is_current(&self, pid: i32) -> bool {
        let Some(Some(start)) = self.known.get(&pid) else {
            return false;
        };
        matches!(self.inspector.inspect(pid), Ok(Some(process)) if process.start == *start)
    }

    /// Signals the owned group and each verified descendant outside it.
    fn signal_owned(&mut self, signal: i32) -> io::Result<()> {
        self.observe();
        if signal == libc::SIGKILL {
            // Stop processes first. A child forked after the snapshot can't be
            // found once its parent has been killed.
            for _ in 0..8 {
                let before = self.known.clone();
                let _ = self.send_owned(libc::SIGSTOP);
                self.observe();
                if self.known == before {
                    break;
                }
            }
        }
        self.send_owned(signal)
    }

    fn send_owned(&self, signal: i32) -> io::Result<()> {
        let result = if self.group_gone {
            Ok(())
        } else {
            signal_group(self.group, signal)
        };
        for (pid, start) in &self.known {
            let current = self.inspector.inspect(*pid);
            if let (Some(start), Ok(Some(process))) = (start, current)
                && process.start == *start
                && process.group != self.group
            {
                // A process that survives is reported by the final check.
                let _ = self.inspector.signal(*pid, signal);
            }
        }
        result
    }

    /// Reaps the child and returns true once all owned processes are gone.
    async fn settle(&mut self, deadline: Instant) -> io::Result<bool> {
        loop {
            self.observe();
            if self.exit.is_none() {
                self.exit = self.child.try_wait()?;
            }
            if self.exit.is_some() {
                self.group_gone = self.group_gone || !group_exists(self.group);
                if self.group_gone && self.known.is_empty() {
                    return Ok(true);
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(false);
            }
            sleep(Duration::from_millis(10).min(deadline - now)).await;
        }
    }

    /// Closes input, then escalates to `SIGTERM` and `SIGKILL` within `budget`.
    pub(crate) async fn shutdown(&mut self, budget: Duration) -> io::Result<ChildReport> {
        let start = Instant::now();
        let deadline = start + budget;
        drop(self.child.stdin.take());
        let mut gone = self.settle(start + budget / 4).await?;
        let mut failure = None;
        let mut escalated = false;
        for (signal, until) in [
            (libc::SIGTERM, start + budget / 2),
            (libc::SIGKILL, deadline),
        ] {
            // Repeat SIGKILL to catch helpers that started after the last snapshot.
            while !gone {
                let kill = signal == libc::SIGKILL;
                escalated |= kill;
                let sent = self.signal_owned(signal);
                let pause = if kill {
                    until.min(Instant::now() + Duration::from_millis(50))
                } else {
                    until
                };
                gone = self.settle(pause).await?;
                if let Err(error) = sent {
                    let exists = !self.group_gone && group_exists(self.group);
                    let result = group_signal_result(error, self.exit.is_some(), exists);
                    failure = failure.or(result.err());
                }
                if Instant::now() >= until {
                    break;
                }
            }
        }
        let exit = self
            .exit
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "child reap timed out"))?;
        self.cleaned = gone;
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(ChildReport {
            exit,
            escalated,
            clean: gone && !self.unverified,
        })
    }

    /// Waits for the CLI to exit. `shutdown` still has to check its helpers.
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            self.observe();
            if let Some(exit) = self.exit {
                return Ok(exit);
            }
            if let Ok(exit) = timeout(Duration::from_millis(50), self.child.wait()).await {
                self.exit = Some(exit?);
                self.group_gone = !group_exists(self.group);
            }
        }
    }

    pub(crate) async fn stderr_tail(&mut self) -> io::Result<VecDeque<u8>> {
        (&mut self.stderr).await.map_err(io::Error::other)?
    }
}

impl Drop for ChildPeer {
    fn drop(&mut self) {
        if !self.cleaned {
            let _ = self.signal_owned(libc::SIGKILL);
        }
        self.stderr.abort();
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct ChildReport {
    pub(crate) exit: ExitStatus,
    pub(crate) escalated: bool,
    /// True only when the group and every known descendant are gone.
    pub(crate) clean: bool,
}

/// A live process. The start time tells it apart from a later process with the same PID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Process {
    pub(crate) parent: i32,
    pub(crate) group: i32,
    pub(crate) start: (u64, u64),
}

pub(crate) trait Inspector: Send + Sync {
    fn children(&self, pid: i32) -> io::Result<Vec<i32>>;
    fn members(&self, group: i32) -> io::Result<Vec<i32>>;
    /// Returns `None` once the process has exited, even if it hasn't been reaped.
    fn inspect(&self, pid: i32) -> io::Result<Option<Process>>;
    fn signal(&self, pid: i32, signal: i32) -> io::Result<()>;
}

struct SystemInspector;

impl Inspector for SystemInspector {
    fn children(&self, pid: i32) -> io::Result<Vec<i32>> {
        // SAFETY: `list_pids` passes a writable buffer and its size in bytes.
        list_pids(|buffer, bytes| unsafe { libc::proc_listchildpids(pid, buffer, bytes) })
    }

    fn members(&self, group: i32) -> io::Result<Vec<i32>> {
        // SAFETY: `list_pids` passes a writable buffer and its size in bytes.
        list_pids(|buffer, bytes| unsafe { libc::proc_listpgrppids(group, buffer, bytes) })
    }

    fn inspect(&self, pid: i32) -> io::Result<Option<Process>> {
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: `info` is valid for `size` writable bytes. Argument zero skips zombies.
        let written = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast(),
                size,
            )
        };
        if written != size {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(libc::ESRCH) {
                Ok(None)
            } else {
                Err(error)
            };
        }
        // SAFETY: the call filled the whole struct, and it was zeroed beforehand.
        let info = unsafe { info.assume_init() };
        Ok(Some(Process {
            parent: info.pbi_ppid as i32,
            group: info.pbi_pgid as i32,
            start: (info.pbi_start_tvsec, info.pbi_start_tvusec),
        }))
    }

    fn signal(&self, pid: i32, signal: i32) -> io::Result<()> {
        // SAFETY: `kill` takes no pointers. Callers pass a positive, verified PID.
        if unsafe { libc::kill(pid, signal) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

fn list_pids(list: impl Fn(*mut libc::c_void, libc::c_int) -> libc::c_int) -> io::Result<Vec<i32>> {
    let mut pids = vec![0i32; 64];
    loop {
        // These calls return zero both for an empty list and for an error.
        // SAFETY: `__error` returns this thread's valid errno location.
        unsafe { *libc::__error() = 0 };
        let count = list(
            pids.as_mut_ptr().cast(),
            std::mem::size_of_val(pids.as_slice()) as libc::c_int,
        );
        if count <= 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(0) | Some(libc::ESRCH) => Ok(Vec::new()),
                _ => Err(error),
            };
        }
        let count = count as usize;
        if count < pids.len() {
            pids.truncate(count);
            pids.retain(|pid| *pid > 0);
            return Ok(pids);
        }
        // A full buffer may have cut the list short.
        pids.resize(pids.len() * 2, 0);
    }
}

/// Decides whether a failed group signal is harmless after reaping and rechecking.
fn group_signal_result(error: io::Error, reaped: bool, group_exists: bool) -> io::Result<()> {
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(()),
        // macOS reports this for a group whose only member hasn't been reaped.
        Some(libc::EPERM) if reaped && !group_exists => Ok(()),
        _ => Err(error),
    }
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
