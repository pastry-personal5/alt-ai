use crate::{CliConfig, Limits};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::{OsStr, OsString},
    io,
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::{Child, Command},
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};

pub(crate) struct ProcessLaunch<'a> {
    pub(crate) cli: &'a CliConfig,
    pub(crate) limits: &'a Limits,
    pub(crate) overlay: &'a [(OsString, OsString)],
    pub(crate) final_variable: Option<(&'a str, Option<&'a OsStr>)>,
}

/// How long a dropped peer keeps killing processes that outlived the first signal.
const DROP_BUDGET: Duration = Duration::from_secs(2);

/// Owns a supervised CLI. It's empty only while being dropped.
pub(crate) struct ChildPeer(Option<Supervised>);

pub(crate) struct Supervised {
    child: Child,
    pub(super) group: i32,
    stderr: JoinHandle<io::Result<VecDeque<u8>>>,
    pub(super) inspector: Box<dyn Inspector>,
    /// Start times of observed processes, or `None` where one couldn't be read.
    known: BTreeMap<i32, Option<(u64, u64)>>,
    /// A failed listing could have missed a descendant.
    unverified: bool,
    exit: Option<ExitStatus>,
    /// Once the group is gone, its ID can be reused and must not be signaled.
    group_gone: bool,
    cleaned: bool,
}

impl ChildPeer {
    pub(crate) fn spawn(launch: ProcessLaunch<'_>, args: &[OsString]) -> io::Result<Self> {
        let cli = launch.cli;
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
            .envs(launch.overlay.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .process_group(0);
        if let Some((name, value)) = launch.final_variable {
            command.env_remove(name);
            if let Some(value) = value {
                command.env(name, value);
            }
        }
        let mut child = command.spawn()?;
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| io::Error::other("unavailable child process group"))?;
        let stderr = child.stderr.take().expect("piped stderr");
        Ok(Self(Some(Supervised {
            child,
            group,
            stderr: tokio::spawn(drain_tail(stderr, launch.limits.stderr_bytes)),
            inspector: Box::new(SystemInspector),
            known: BTreeMap::new(),
            unverified: false,
            exit: None,
            group_gone: false,
            cleaned: false,
        })))
    }
}

impl std::ops::Deref for ChildPeer {
    type Target = Supervised;

    fn deref(&self) -> &Supervised {
        self.0.as_ref().expect("peer is not being dropped")
    }
}

impl std::ops::DerefMut for ChildPeer {
    fn deref_mut(&mut self) -> &mut Supervised {
        self.0.as_mut().expect("peer is not being dropped")
    }
}

impl Supervised {
    pub(crate) fn take_stdout(&mut self) -> Option<tokio::process::ChildStdout> {
        self.child.stdout.take()
    }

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
        let mut groups = Vec::new();
        self.known.retain(|pid, start| {
            let current = inspector.inspect(*pid);
            // A helper killed mid-fork leaves its child in the group it led.
            if start.is_some()
                && match &current {
                    Ok(Some(process)) => Some(process.start) == *start && process.group == *pid,
                    Ok(None) => true,
                    Err(_) => false,
                }
            {
                groups.push(*pid);
            }
            match current {
                Ok(Some(process)) => start.is_none_or(|start| start == process.start),
                Ok(None) => false,
                Err(_) => true,
            }
        });
        for group in groups {
            match self.inspector.members(group) {
                Ok(members) => {
                    for pid in members {
                        self.learn(pid, |process| process.group == group);
                    }
                }
                Err(_) => self.unverified = true,
            }
        }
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

    #[cfg(test)]
    pub(crate) async fn stderr_tail(&mut self) -> io::Result<VecDeque<u8>> {
        (&mut self.stderr).await.map_err(io::Error::other)?
    }
}

impl Drop for ChildPeer {
    fn drop(&mut self) {
        let Some(mut peer) = self.0.take() else {
            return;
        };
        peer.stderr.abort();
        if peer.cleaned {
            return;
        }
        let _ = peer.signal_owned(libc::SIGKILL);
        // A process caught mid-fork can add a child after the signal, so keep
        // killing in the background. Drop can't wait.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let deadline = Instant::now() + DROP_BUDGET;
                while let Ok(false) = peer
                    .settle(Instant::now() + Duration::from_millis(50))
                    .await
                    && Instant::now() < deadline
                {
                    let _ = peer.signal_owned(libc::SIGKILL);
                }
            });
        }
    }
}

pub(crate) struct ChildReport {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) exit: ExitStatus,
    #[cfg_attr(not(test), allow(dead_code))]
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

pub(crate) struct SystemInspector;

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
pub(super) fn group_signal_result(
    error: io::Error,
    reaped: bool,
    group_exists: bool,
) -> io::Result<()> {
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(()),
        // macOS reports this for a group whose only member hasn't been reaped.
        Some(libc::EPERM) if reaped && !group_exists => Ok(()),
        _ => Err(error),
    }
}

pub(super) fn signal_group(group: i32, signal: i32) -> io::Result<()> {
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
