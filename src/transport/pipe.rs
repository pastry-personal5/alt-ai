use super::{
    process::{ChildPeer, ProcessLaunch},
    records::WireRecords,
};
use crate::{Diagnostic, Limits};
use std::{collections::VecDeque, ffi::OsString, io, process::ExitStatus, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    time::{Instant, sleep_until},
};

/// Queued protocol messages can use at most this many bytes.
pub(crate) const CONTROL_BYTES: usize = 64 * 1024;
/// The part of `CONTROL_BYTES` that only cancellation can use.
pub(crate) const CANCEL_BYTES: usize = 4 * 1024;

pub(super) const OBSERVE_INTERVAL: Duration = Duration::from_millis(50);

type Output = WireRecords<BufReader<Box<dyn AsyncRead + Send + Unpin>>>;

struct Frame {
    bytes: Vec<u8>,
    control: bool,
}

pub(super) enum Peer {
    Child(Box<ChildPeer>),
    #[cfg(test)]
    Scripted(ExitStatus),
}

/// Owns a CLI process, its output records, and its unsent input.
pub(crate) struct CliPipe {
    pub(super) peer: Peer,
    /// `None` after input is closed or broken.
    pub(super) input: Option<Box<dyn AsyncWrite + Send + Unpin>>,
    output: Option<Output>,
    queue: VecDeque<Frame>,
    /// Bytes of the first queued frame that were already written.
    written: usize,
    written_frames: usize,
    closing: bool,
    observe_at: Instant,
}

impl CliPipe {
    pub(crate) fn spawn(launch: ProcessLaunch<'_>, args: &[OsString]) -> io::Result<Self> {
        let limits = launch.limits;
        let mut child = ChildPeer::spawn(launch, args)?;
        let input = child.take_stdin().expect("piped stdin");
        let output = child.take_stdout().expect("piped stdout");
        Ok(Self::new(
            Peer::Child(Box::new(child)),
            input,
            output,
            limits,
        ))
    }

    #[cfg(test)]
    pub(crate) fn scripted(
        input: impl AsyncWrite + Send + Unpin + 'static,
        output: impl AsyncRead + Send + Unpin + 'static,
        limits: &Limits,
        exit: ExitStatus,
    ) -> Self {
        Self::new(Peer::Scripted(exit), input, output, limits)
    }

    fn new(
        peer: Peer,
        input: impl AsyncWrite + Send + Unpin + 'static,
        output: impl AsyncRead + Send + Unpin + 'static,
        limits: &Limits,
    ) -> Self {
        let output: Box<dyn AsyncRead + Send + Unpin> = Box::new(output);
        Self {
            peer,
            input: Some(Box::new(input)),
            output: Some(WireRecords::new(
                BufReader::new(output),
                limits.record_bytes,
                limits.wire_bytes,
            )),
            queue: VecDeque::new(),
            written: 0,
            written_frames: 0,
            closing: false,
            observe_at: Instant::now(),
        }
    }

    pub(crate) fn queue_prompt(&mut self, bytes: Vec<u8>) {
        self.queue(bytes, false);
    }

    /// Normal messages can't use the space reserved for cancellation.
    pub(crate) fn queue_control(
        &mut self,
        bytes: Vec<u8>,
        cancellation: bool,
    ) -> Result<(), Diagnostic> {
        let frames = self.queue.iter().filter(|frame| frame.control);
        let queued: usize = frames.map(|frame| frame.bytes.len()).sum();
        let reserved = if cancellation { 0 } else { CANCEL_BYTES };
        if queued.saturating_add(bytes.len()) > CONTROL_BYTES - reserved {
            return Err(Diagnostic::TransportFailed);
        }
        self.queue(bytes, true);
        Ok(())
    }

    fn queue(&mut self, bytes: Vec<u8>, control: bool) {
        if self.input.is_some() && !self.closing && !bytes.is_empty() {
            self.queue.push_back(Frame { bytes, control });
        }
    }

    /// Closes input after the queue is empty.
    pub(crate) fn close_input(&mut self) {
        self.closing = true;
    }

    fn drop_input(&mut self) {
        self.input = None;
        self.queue.clear();
        self.written = 0;
    }

    /// Reads and writes together. Safe to drop and call again.
    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, Diagnostic> {
        loop {
            if self.closing && self.queue.is_empty() {
                self.drop_input();
            }
            let Some(output) = &mut self.output else {
                return Ok(None);
            };
            let front = self.queue.front();
            let pending = front.map_or(&[][..], |frame| &frame.bytes[self.written..]);
            let write = async {
                match &mut self.input {
                    Some(input) if !pending.is_empty() => input.write(pending).await,
                    _ => std::future::pending().await,
                }
            };
            let observes = matches!(self.peer, Peer::Child(_));
            tokio::select! {
                // Constant output must not delay snapshots or writes.
                biased;
                () = sleep_until(self.observe_at), if observes => {
                    self.observe_at = Instant::now() + OBSERVE_INTERVAL;
                    match &mut self.peer {
                        Peer::Child(child) => child.observe(),
                        #[cfg(test)]
                        Peer::Scripted(_) => {}
                    }
                }
                result = write => match result {
                    Ok(count) if count > 0 => {
                        self.written += count;
                        if count == pending.len() {
                            self.queue.pop_front();
                            self.written = 0;
                            self.written_frames += 1;
                        }
                    }
                    // The CLI may have sent its result before closing input.
                    _ => self.drop_input(),
                },
                record = output.next_after(self.written_frames) => return record,
            }
        }
    }

    /// Checkpoint for the frame just queued. A dropped input does not advance it.
    pub(crate) fn write_checkpoint(&self) -> usize {
        self.written_frames + self.queue.len()
    }

    /// Complete writes at the time the first byte of the last record was read.
    /// Includes the original read when multiple records share a buffer.
    pub(crate) fn last_record_checkpoint(&self) -> usize {
        self.output
            .as_ref()
            .map_or(0, |output| output.record_checkpoint)
    }

    /// Returns a complete record that is already buffered, without reading more.
    pub(crate) fn buffered(&mut self) -> Result<Option<Vec<u8>>, Diagnostic> {
        self.output.as_mut().map_or(Ok(None), WireRecords::buffered)
    }

    pub(crate) fn reset_limits(&mut self, limits: &Limits) -> Result<(), Diagnostic> {
        self.output
            .as_mut()
            .ok_or(Diagnostic::TransportFailed)?
            .decoder
            .reset_limits(limits.record_bytes, limits.wire_bytes)
    }

    pub(crate) fn last_record_bytes(&self) -> usize {
        self.output
            .as_ref()
            .map_or(0, |output| output.decoder.last_record_bytes)
    }

    pub(crate) fn input_open(&self) -> bool {
        self.input.is_some()
    }

    pub(crate) fn interrupt(&self) -> io::Result<()> {
        match &self.peer {
            Peer::Child(child) => child.interrupt(),
            #[cfg(test)]
            Peer::Scripted(_) => Ok(()),
        }
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        match &mut self.peer {
            Peer::Child(child) => child.wait().await,
            #[cfg(test)]
            Peer::Scripted(exit) => Ok(*exit),
        }
    }

    /// Closes input, then returns true only if every owned process is gone.
    pub(crate) async fn shutdown(&mut self, budget: Duration) -> bool {
        self.drop_input();
        match &mut self.peer {
            Peer::Child(child) => child
                .shutdown(budget)
                .await
                .is_ok_and(|report| report.clean),
            #[cfg(test)]
            Peer::Scripted(_) => {
                self.output = None;
                true
            }
        }
    }
}

/// Runs a short command and returns its output, up to `record_bytes`. The
/// caller sets the deadline. Dropping the future stops the process.
pub(crate) async fn probe(
    launch: ProcessLaunch<'_>,
    args: &[OsString],
) -> Result<(ExitStatus, Vec<u8>), Diagnostic> {
    let limits = launch.limits;
    let mut child = ChildPeer::spawn(launch, args).map_err(|_| Diagnostic::TransportFailed)?;
    drop(child.take_stdin());
    let stdout = child.take_stdout().expect("piped stdout");
    let result = async {
        let mut output = Vec::new();
        {
            let mut bounded = stdout.take((limits.record_bytes as u64).saturating_add(1));
            let read = bounded.read_to_end(&mut output);
            tokio::pin!(read);
            let mut observe = tokio::time::interval(OBSERVE_INTERVAL);
            observe.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    _ = observe.tick() => child.observe(),
                    result = &mut read => {
                        result.map_err(|_| Diagnostic::TransportFailed)?;
                        break;
                    }
                }
            }
        }
        if output.len() > limits.record_bytes {
            return Err(Diagnostic::RecordLimit);
        }
        let exit = child.wait().await;
        Ok((exit.map_err(|_| Diagnostic::TransportFailed)?, output))
    }
    .await;
    match child.shutdown(limits.cleanup.default).await {
        Ok(report) if report.clean => result,
        _ => result.and(Err(Diagnostic::CleanupFailed)),
    }
}
