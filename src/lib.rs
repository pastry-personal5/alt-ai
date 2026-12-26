//! Asynchronous client and connector contracts for application-managed AI requests.

mod api;
mod client;
mod connector;
mod live;
mod media;
mod operation;
mod profile;
mod runtime;
mod session;
mod transport;

#[cfg(test)]
mod testing;

pub use api::*;
pub use client::Client;
pub use live::{AudioInput, FileTranscriptionOptions, LiveTranscriptionOptions};
pub use operation::{EventStream, Operation};
pub use session::{CompactOptions, CompactOutcome, Session, SessionHandle, SessionOptions};
