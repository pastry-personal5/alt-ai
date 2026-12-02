use crate::Diagnostic;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, BufReader};

pub(crate) struct WireRecords<R> {
    input: R,
    pub(super) decoder: WireRecordDecoder,
    buffered_bytes: usize,
    chunk_checkpoint: usize,
    pub(super) record_checkpoint: usize,
}

impl<R: AsyncBufRead + Unpin> WireRecords<R> {
    pub(crate) fn new(input: R, record_limit: usize, wire_limit: usize) -> Self {
        Self {
            input,
            decoder: WireRecordDecoder::new(record_limit, wire_limit),
            buffered_bytes: 0,
            chunk_checkpoint: 0,
            record_checkpoint: 0,
        }
    }

    #[cfg(test)]
    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, Diagnostic> {
        self.next_after(0).await
    }

    pub(super) async fn next_after(
        &mut self,
        written_frames: usize,
    ) -> Result<Option<Vec<u8>>, Diagnostic> {
        loop {
            let current = self
                .input
                .fill_buf()
                .await
                .map_err(|_| Diagnostic::TransportFailed)?;
            if current.is_empty() {
                return self.decoder.end().map(|()| None);
            }
            if self.buffered_bytes == 0 {
                self.chunk_checkpoint = written_frames;
            }
            if self.decoder.partial.is_empty() {
                self.record_checkpoint = self.chunk_checkpoint;
            }
            let (used, record) = self.decoder.feed(current)?;
            self.buffered_bytes = current.len() - used;
            self.input.consume(used);
            if record.is_some() {
                return Ok(record);
            }
        }
    }
}

impl<R: AsyncRead + Unpin> WireRecords<BufReader<R>> {
    /// Returns a complete record from bytes that were already read.
    pub(super) fn buffered(&mut self) -> Result<Option<Vec<u8>>, Diagnostic> {
        loop {
            let current = self.input.buffer();
            if current.is_empty() {
                return Ok(None);
            }
            if self.decoder.partial.is_empty() {
                self.record_checkpoint = self.chunk_checkpoint;
            }
            let (used, record) = self.decoder.feed(current)?;
            self.buffered_bytes = current.len() - used;
            self.input.consume(used);
            if record.is_some() {
                return Ok(record);
            }
        }
    }
}

pub(crate) struct WireRecordDecoder {
    consumed: usize,
    record_limit: usize,
    wire_limit: usize,
    partial: Vec<u8>,
    pub(super) last_record_bytes: usize,
}

impl WireRecordDecoder {
    pub(crate) fn new(record_limit: usize, wire_limit: usize) -> Self {
        Self {
            consumed: 0,
            record_limit,
            wire_limit,
            partial: Vec::new(),
            last_record_bytes: 0,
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
            self.last_record_bytes = self.partial.len() + 1;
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

    pub(super) fn reset_limits(&mut self, record: usize, wire: usize) -> Result<(), Diagnostic> {
        let prefix = self.partial.len();
        if prefix > record.min(wire) {
            return Err(if record <= wire {
                Diagnostic::RecordLimit
            } else {
                Diagnostic::WireLimit
            });
        }
        self.consumed = prefix;
        self.record_limit = record;
        self.wire_limit = wire;
        Ok(())
    }
}
