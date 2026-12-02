//! Asynchronous connector contracts for application-managed AI requests.

mod api;
mod claude;
mod cli;
mod codex;
mod media;
mod ollama;
mod operation;
mod profile;
#[allow(dead_code)] // Registration awaits Qwen ACP qualification.
mod qwen;
mod runtime;
mod transport;

pub use api::*;
pub use operation::{EventStream, Operation};
pub use profile::*;
pub use runtime::{Connector, Session};
