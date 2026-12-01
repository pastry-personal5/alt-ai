//! Asynchronous connector contracts for application-managed AI requests.

mod api;
mod ollama;
mod operation;
#[allow(dead_code)] // Temporary, until an adapter checks its tools.
mod profile;
mod runtime;
#[allow(dead_code)] // Temporary, until an adapter uses the CLI code.
mod transport;

pub use api::*;
pub use operation::{EventStream, Operation};
pub use profile::*;
pub use runtime::{Connector, Session};
