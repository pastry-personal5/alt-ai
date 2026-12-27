use crate::{Error, RequestLimits};
use std::fmt;
use tokio::sync::{mpsc, watch};

/// Sample rate of live audio, which is also the longest chunk of one second.
const SAMPLE_RATE: usize = 16_000;
/// Chunks accepted before `AudioInput::send` waits.
pub(crate) const BUFFERED_CHUNKS: usize = 16;

/// Settings for one live transcription.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LiveTranscriptionOptions {
    /// Exact speech model ID from oMLX's `/v1/models`. Omission uses the
    /// profile's model.
    pub model: Option<String>,
    /// ISO code or English name of the spoken language, in ASCII letters and
    /// hyphens. Omission lets the model detect it. The server doesn't reject an
    /// unknown language, which can spoil the transcript.
    pub language: Option<String>,
    /// Per-session limits. Raise `wall_time` for a recording longer than the
    /// profile's default.
    pub limits: RequestLimits,
}

/// Settings for one WAV upload. See [`crate::Client::transcribe_file`].
#[derive(Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct FileTranscriptionOptions {
    /// Speech model ID. Defaults to the profile model.
    pub model: Option<String>,
    /// Language code or English name using ASCII letters and hyphens.
    /// Omit for automatic detection.
    pub language: Option<String>,
    /// Optional recording context and expected spellings, such as player names.
    /// Qualified for `Qwen3-ASR-1.7B-bf16` on oMLX 0.8.9 and later `0.x`
    /// releases. The model uses this text as a hint during recognition.
    pub prompt: Option<String>,
    /// Per-operation limits after admission. The profile sets the queue wait.
    pub limits: RequestLimits,
}

impl fmt::Debug for FileTranscriptionOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileTranscriptionOptions")
            .field("model", &self.model)
            .field("language", &self.language)
            .field("prompt", &self.prompt.as_ref().map(|_| "[redacted]"))
            .field("limits", &self.limits)
            .finish()
    }
}

pub(crate) enum Audio {
    Live(LiveAudio),
    File {
        wav: Box<[u8]>,
        language: Option<String>,
        prompt: Option<Box<str>>,
    },
}

impl Audio {
    pub(crate) fn file(wav: Vec<u8>, language: Option<String>, prompt: Option<String>) -> Self {
        // Release spare file and prompt capacity before the operation queues.
        Self::File {
            wav: wav.into_boxed_slice(),
            language,
            prompt: prompt.map(String::into_boxed_str),
        }
    }
}

pub(crate) fn validate_wav(wav: &[u8]) -> Result<(), Error> {
    let invalid = Error::InvalidRequest;
    if wav.len() < 12
        || &wav[..4] != b"RIFF"
        || &wav[8..12] != b"WAVE"
        || u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize != wav.len() - 8
    {
        return Err(invalid);
    }
    let mut chunks = &wav[12..];
    let mut format = false;
    let mut data = false;
    while !chunks.is_empty() {
        let Some((header, rest)) = chunks.split_at_checked(8) else {
            return Err(invalid);
        };
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        match &header[..4] {
            b"fmt " if size < 16 => return Err(invalid),
            b"fmt " => format = true,
            b"data" => data = true,
            _ => {}
        }
        let Some(next) = size.checked_add(size % 2).and_then(|end| rest.get(end..)) else {
            return Err(invalid);
        };
        chunks = next;
    }
    if format && data { Ok(()) } else { Err(invalid) }
}

impl LiveTranscriptionOptions {
    pub(crate) fn valid(&self, request_bytes: usize) -> bool {
        valid_language(self.language.as_deref(), request_bytes)
    }
}

pub(crate) fn valid_language(language: Option<&str>, request_bytes: usize) -> bool {
    language.is_none_or(|language| {
        language.len() <= request_bytes
            && language.starts_with(|first: char| first.is_ascii_alphabetic())
            && language
                .bytes()
                .all(|byte| byte.is_ascii_alphabetic() || byte == b'-')
            && !language.eq_ignore_ascii_case("auto")
    })
}

/// Audio side of a live transcription.
///
/// Dropping it without [`finish`](Self::finish) cancels the operation, so an
/// interrupted recording never looks like a complete one.
pub struct AudioInput {
    pub(crate) samples: mpsc::Sender<Vec<i16>>,
    pub(crate) stop: watch::Sender<bool>,
    pub(crate) finished: bool,
}

impl AudioInput {
    /// Sends 1 to 16,000 samples of 16 kHz mono audio, up to one second.
    ///
    /// Waits while 16 chunks are buffered. Keep sending silence while nobody
    /// speaks: the server ends a phrase only after it hears a pause, and the
    /// operation stops after `Limits::no_progress` without audio. Returns
    /// [`Error::AudioInputClosed`] once the operation has ended.
    pub async fn send(&self, samples: Vec<i16>) -> Result<(), Error> {
        if samples.is_empty() || samples.len() > SAMPLE_RATE {
            return Err(Error::InvalidRequest);
        }
        // A recorder may truncate a much larger allocation before sending it.
        let samples = if samples.capacity() > SAMPLE_RATE {
            samples.into_boxed_slice().into_vec()
        } else {
            samples
        };
        self.samples
            .send(samples)
            .await
            .map_err(|_| Error::AudioInputClosed)
    }

    /// Ends the recording. The operation completes after the remaining audio is
    /// transcribed.
    pub fn finish(mut self) {
        self.finished = true;
    }
}

impl Drop for AudioInput {
    fn drop(&mut self) {
        // Closing the channel means a finished recording, so cancel first.
        if !self.finished {
            self.stop.send_replace(true);
        }
    }
}

impl fmt::Debug for AudioInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioInput").finish_non_exhaustive()
    }
}

/// Audio delivered to a connector. A closed channel ends the recording.
pub(crate) struct LiveAudio {
    pub(crate) samples: mpsc::Receiver<Vec<i16>>,
    pub(crate) language: Option<String>,
}
