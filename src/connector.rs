use crate::{
    api::*,
    profile::{ResolvedProfile, Scope},
    runtime::{CapabilityEvidence, RequestShape},
    session::SessionIdentity,
};
use serde_json::Value;
use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc};

mod claude;
pub(crate) mod cli;
mod codex;
#[cfg(test)]
mod echo;
mod ollama;
mod qwen;

pub(crate) fn built_ins(resolver: Option<Arc<dyn CredentialResolver>>) -> Vec<Arc<dyn Connector>> {
    let built_ins: Vec<Arc<dyn Connector>> = vec![
        Arc::new(ollama::Ollama::new(resolver)),
        Arc::new(codex::Codex::default()),
        Arc::new(claude::Claude),
        Arc::new(qwen::Qwen),
        Arc::new(qwen::Headless),
        #[cfg(test)]
        Arc::new(echo::Echo),
    ];
    built_ins
}

pub(crate) type Task<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub(crate) trait Connector: Send + Sync {
    fn id(&self) -> ConnectorId;
    fn check<'a>(&'a self, profile: &'a ResolvedProfile) -> Task<'a, ConnectorCheck>;
    // Startup is cancellation-safe. Dispatch starts on or after the
    // first poll of the returned exchange's next() future.
    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>>;
    fn binds_session_on_first_send(&self) -> bool {
        false
    }
    fn session(&self, setup: SessionSetup) -> Task<'_, Result<String, Error>>;
    fn models<'a>(&'a self, _: &'a ResolvedProfile) -> Task<'a, Result<Vec<ModelInfo>, Error>> {
        Box::pin(async { Err(Error::ModelListUnavailable) })
    }
}

pub(crate) trait Exchange: Send {
    // Dispatch may start on the first poll. Dropping the future must preserve
    // exchange state. Clean EOF follows the connector's terminal and exit
    // checks. Report framing, I/O, and exit failures as diagnostics.
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>>;
    fn stop(&mut self) -> Task<'_, ()>;
    /// Queues a reply to the current approval request without blocking.
    fn approval(&mut self, allow: bool);
    fn cleanup(&mut self) -> Task<'_, bool>;
}

#[derive(Default)]
pub(crate) struct ConnectorCheck {
    pub(crate) report: CheckReport,
    pub(crate) evidence: Vec<CapabilityEvidence>,
}

pub(crate) struct Turn {
    pub(crate) profile: ResolvedProfile,
    pub(crate) request: Request,
    pub(crate) shape: RequestShape,
    pub(crate) model: String,
    pub(crate) operation_id: u64,
    pub(crate) native_session: Option<SessionIdentity>,
    pub(crate) compact: bool,
}

/// Reuse identity for connector-owned workers.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct WorkerKey {
    scope: Scope,
    model: String,
    stderr_bytes: usize,
}

impl Turn {
    pub(crate) fn worker_key(&self) -> WorkerKey {
        WorkerKey {
            scope: self.profile.scope.clone(),
            model: self.model.clone(),
            stderr_bytes: self.profile.profile.limits.stderr_bytes,
        }
    }
}

pub(crate) struct SessionSetup {
    pub(crate) profile: ResolvedProfile,
    pub(crate) reference: Option<String>,
    pub(crate) persistent: bool,
}

pub(crate) struct ConnectorEvent {
    pub(crate) bytes: usize,
    pub(crate) kind: ConnectorEventKind,
}

pub(crate) enum ConnectorEventKind {
    Accepted,
    /// Model reported for the current turn before its terminal.
    Model(String),
    Progress,
    Text(String),
    Structured(Value),
    Usage(Usage),
    ProviderTimings(ProviderTimings),
    /// Replaces the cumulative snapshot from a single provider turn.
    UsageSnapshot(Usage),
    Terminal {
        operation_id: u64,
        status: FinalStatus,
        effective_model: Option<String>,
        diagnostic: Option<Diagnostic>,
    },
    Approval {
        /// The connector recognizes the method and confirmed the call's limits.
        eligible: bool,
        tool: String,
    },
    Tool {
        name: String,
        status: ToolStatus,
    },
    /// A call the CLI denied itself. `None` hides an unlisted name.
    Denied {
        tool: Option<String>,
    },
    Violation,
    Other,
}

pub(crate) fn resolve_config(config: &mut ConnectorConfig) -> Result<Option<PathBuf>, Error> {
    match config {
        ConnectorConfig::Claude(config) => claude::resolve_config(config)?,
        ConnectorConfig::Qwen(config) => qwen::resolve_config(config)?,
        ConnectorConfig::QwenHeadless(config) => qwen::resolve_headless_config(config)?,
        ConnectorConfig::Codex(config) => return codex::resolve_config(config),
        ConnectorConfig::Ollama(config) => ollama::resolve_endpoint(config)?,
        ConnectorConfig::OllamaLocal { endpoint } => ollama::resolve_local_endpoint(endpoint)?,
        #[cfg(test)]
        ConnectorConfig::Echo => {}
    }
    Ok(None)
}

pub(crate) fn policy(config: &ConnectorConfig) -> Option<&CliPolicy> {
    match config {
        ConnectorConfig::Claude(claude) => Some(&claude.cli.policy),
        ConnectorConfig::Qwen(cli) | ConnectorConfig::QwenHeadless(cli) => Some(&cli.policy),
        ConnectorConfig::Codex(codex) => Some(&codex.cli.policy),
        ConnectorConfig::Ollama(_) | ConnectorConfig::OllamaLocal { .. } => None,
        #[cfg(test)]
        ConnectorConfig::Echo => None,
    }
}

pub(crate) fn endpoint_scope(config: &ConnectorConfig) -> Option<String> {
    match config {
        ConnectorConfig::Ollama(config) => ollama::endpoint_origin(&config.endpoint),
        ConnectorConfig::OllamaLocal { endpoint } => ollama::endpoint_origin(endpoint),
        ConnectorConfig::Claude(_)
        | ConnectorConfig::Qwen(_)
        | ConnectorConfig::QwenHeadless(_)
        | ConnectorConfig::Codex(_) => None,
        #[cfg(test)]
        ConnectorConfig::Echo => None,
    }
}

#[cfg(test)]
pub(crate) fn test_launch<'a>(
    profile: &'a ResolvedProfile,
    overlay: &'a [(std::ffi::OsString, std::ffi::OsString)],
) -> crate::transport::ProcessLaunch<'a> {
    match &profile.profile.config {
        ConnectorConfig::Claude(_) => claude::launch(profile, overlay),
        ConnectorConfig::Qwen(_) | ConnectorConfig::QwenHeadless(_) => {
            qwen::launch(profile, overlay)
        }
        ConnectorConfig::Codex(_) => codex::launch(profile, overlay),
        _ => unreachable!("test needs a CLI connector"),
    }
}

pub(crate) fn validate_message(config: &ConnectorConfig, message: &Message) -> Result<(), Error> {
    match config {
        ConnectorConfig::Codex(_) => codex::validate_message(message),
        ConnectorConfig::Claude(_)
        | ConnectorConfig::Qwen(_)
        | ConnectorConfig::QwenHeadless(_)
        | ConnectorConfig::Ollama(_)
        | ConnectorConfig::OllamaLocal { .. } => Ok(()),
        #[cfg(test)]
        ConnectorConfig::Echo => Ok(()),
    }
}

pub(crate) fn validate_request(
    config: &ConnectorConfig,
    request: &Request,
    size: usize,
    limit: usize,
) -> Result<usize, Error> {
    match config {
        ConnectorConfig::Claude(config) => claude::validate_request(config, request, size, limit),
        ConnectorConfig::Qwen(_) => qwen::validate_request(request, size, limit),
        ConnectorConfig::QwenHeadless(_) => qwen::validate_headless_request(request, size, limit),
        ConnectorConfig::OllamaLocal { .. } => {
            ollama::validate_local_request(request).map(|()| size)
        }
        ConnectorConfig::Ollama(_) => ollama::validate_chat_request(request).map(|()| size),
        ConnectorConfig::Codex(_) => Ok(size),
        #[cfg(test)]
        ConnectorConfig::Echo => Ok(size),
    }
}

/// Whether the CLI's own policy chooses the tools whose events reach the caller.
pub(crate) fn managed_tools(config: &ConnectorConfig) -> bool {
    matches!(config, ConnectorConfig::Claude(claude) if claude.managed_tools)
}

pub(crate) fn requires_terminal_on_stop_timeout(config: &ConnectorConfig) -> bool {
    match config {
        ConnectorConfig::Claude(_) => true,
        ConnectorConfig::Qwen(_)
        | ConnectorConfig::QwenHeadless(_)
        | ConnectorConfig::Codex(_)
        | ConnectorConfig::Ollama(_)
        | ConnectorConfig::OllamaLocal { .. } => false,
        #[cfg(test)]
        ConnectorConfig::Echo => false,
    }
}
