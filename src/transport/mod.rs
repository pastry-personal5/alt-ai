//! Bounded process, framing, and HTTP primitives.

mod http;
mod pipe;
mod process;
mod records;

pub(crate) use http::http_json;
pub(crate) use pipe::{CliPipe, probe};
pub(crate) use process::ProcessLaunch;
#[cfg(test)]
pub(crate) use process::{Inspector, SystemInspector};
pub(crate) use records::WireRecordDecoder;
#[cfg(test)]
pub(crate) use records::WireRecords;

#[cfg(test)]
mod tests;
