use crate::{
    Profile,
    api::*,
    connector::{
        Connector, ConnectorCheck, Inspection, SessionSetup, access, built_ins, conditions,
    },
    live::{
        Audio, AudioInput, BUFFERED_CHUNKS, FileTranscriptionOptions, LiveAudio,
        LiveTranscriptionOptions, valid_language, validate_wav,
    },
    operation::Operation,
    profile::ResolvedProfile,
    runtime::{
        Mode, Observation, Reservation, Runtime, TurnShape, check_connector, require, status,
    },
    session::{Session, SessionHandle, SessionIdentity, SessionOptions},
};
use std::sync::{Arc, atomic::Ordering};
use tokio::{
    sync::mpsc,
    time::{Instant, timeout},
};

/// Application entry point for readiness checks, one-shot requests, and sessions.
///
/// Async methods require a Tokio runtime with I/O and time drivers enabled.
#[derive(Clone)]
pub struct Client {
    pub(crate) inner: Arc<Runtime>,
    pub(crate) allow_unqualified_one_shot: bool,
}
impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    /// Creates a client with this build's connectors.
    pub fn new() -> Self {
        Self::with_resolver(None)
    }

    /// Creates a client with a caller-supplied credential resolver.
    ///
    /// Each credentialed readiness check or inspection resolves once. Each credentialed
    /// operation resolves again after admission, under the startup deadline.
    /// Lookups are dropped on cancellation or timeout.
    pub fn with_credentials(resolver: Arc<dyn CredentialResolver>) -> Self {
        Self::with_resolver(Some(resolver))
    }

    fn with_resolver(resolver: Option<Arc<dyn CredentialResolver>>) -> Self {
        Self {
            inner: Arc::new(Runtime::new(built_ins(resolver))),
            allow_unqualified_one_shot: false,
        }
    }

    /// Allows one-shot image and structured output requests on the supported
    /// connector paths when scoped qualification is missing. Known unsupported
    /// paths, tool policy, and request and reply validation still apply.
    pub fn allow_unqualified_one_shot(mut self) -> Self {
        self.allow_unqualified_one_shot = true;
        self
    }

    fn resolve(&self, profile: &Profile) -> Result<ResolvedProfile, Error> {
        let mut resolved = ResolvedProfile::resolve(profile)?;
        resolved.allow_unqualified_one_shot = self.allow_unqualified_one_shot;
        Ok(resolved)
    }

    #[cfg(test)]
    pub(crate) fn test_connector(connector: impl Connector + 'static) -> Self {
        Self {
            inner: Arc::new(Runtime::new(vec![Arc::new(connector)])),
            allow_unqualified_one_shot: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_handle_owner(&self) -> u64 {
        self.inner.handle_owner
    }

    pub(crate) fn connector(&self, profile: &ResolvedProfile) -> Result<Arc<dyn Connector>, Error> {
        self.inner
            .connectors
            .iter()
            .find(|connector| connector.id() == profile.profile.config.connector())
            .cloned()
            .ok_or(Error::ConnectorUnavailable)
    }

    /// Checks only the readiness stages the selected connector can observe.
    pub async fn check(&self, profile: &Profile) -> CheckReport {
        let Ok(profile) = self.resolve(profile) else {
            return CheckReport {
                configuration: StageStatus::Failed,
                ..CheckReport::default()
            };
        };
        let mut checked = check_connector(self.connector(&profile).ok(), &profile).await;
        checked.report.capabilities = summarize(&checked, &profile);
        checked.report
    }

    /// Inspects one model under a profile without sending user content.
    ///
    /// `None` selects the profile's default model. Like [`Client::check`], this
    /// skips admission and runs within the profile's startup limit. It can start
    /// the CLI or contact the endpoint, and resolves a configured credential
    /// once. Provider failures appear in the report.
    ///
    /// Returns [`Error::InvalidProfile`] for an invalid profile,
    /// [`Error::InvalidRequest`] for a model ID the profile can't select, and
    /// [`Error::ConnectorUnavailable`] when this build lacks the connector.
    pub async fn capabilities(
        &self,
        profile: &Profile,
        model: Option<&str>,
    ) -> Result<CapabilityReport, Error> {
        let mut profile = self.resolve(profile)?;
        profile.select_model(model)?;
        let connector = self.connector(&profile)?;
        let started = Instant::now();
        let Inspection {
            mut checked,
            image_input,
            reasoning,
        } = timeout(profile.profile.limits.startup, connector.inspect(&profile))
            .await
            .unwrap_or_default();
        checked.report.configuration = StageStatus::Passed;
        checked.report.capabilities = summarize(&checked, &profile);
        Ok(CapabilityReport {
            model: profile.profile.model.clone(),
            check: checked.report.clone(),
            access: access(&profile),
            image_input,
            reasoning,
            conditions: conditions(&profile.profile.config),
            observation: Arc::new(Observation {
                checked,
                profile,
                started,
            }),
        })
    }

    /// Lists the models the profile's connector reports, and the reasoning
    /// levels each accepts.
    ///
    /// Like [`Client::check`], this skips admission and runs within the
    /// profile's startup limit. It sends no prompt. Returns
    /// [`Error::InvalidProfile`] for an invalid profile,
    /// [`Error::ModelListFailed`] with the reason when an oMLX lookup fails, and
    /// [`Error::ModelListUnavailable`] when the connector can't list models,
    /// the startup limit passes, or another provider fails.
    pub async fn list_models(&self, profile: &Profile) -> Result<Vec<ModelInfo>, Error> {
        let profile = ResolvedProfile::resolve(profile)?;
        let connector = self.connector(&profile)?;
        let mut models = timeout(profile.profile.limits.startup, connector.models(&profile))
            .await
            .map_err(|_| Error::ModelListUnavailable)??;
        models.retain(|entry| valid_model_id(&entry.model));
        Ok(models)
    }

    /// Submits a one-shot request and returns its single operation handle.
    pub async fn run(&self, profile: Profile, request: Request) -> Result<Operation, Error> {
        let received = Instant::now();
        self.submit(
            self.resolve(&profile)?,
            request,
            None,
            false,
            None,
            received,
        )
        .await
    }

    /// Uploads a complete WAV to a loopback oMLX speech model.
    ///
    /// The file waits for ordinary admission. Both the WAV and the encoded
    /// multipart body must fit [`Limits::request_bytes`]. The server decodes
    /// audio after upload. Model loading can delay the first event through
    /// the entire decode. Completion verifies the stream, while server-side
    /// truncation remains undetectable.
    ///
    /// Returns [`Error::InvalidRequest`] for a non-oMLX profile, malformed
    /// RIFF framing, invalid language syntax, a blank prompt, or a WAV and
    /// prompt larger than the request budget. Multipart overhead can cause
    /// [`crate::Diagnostic::RequestLimit`] after admission. A prompt with an
    /// unqualified speech model yields [`crate::Diagnostic::CapabilityUnverified`].
    pub async fn transcribe_file(
        &self,
        profile: Profile,
        wav: Vec<u8>,
        options: FileTranscriptionOptions,
    ) -> Result<Operation, Error> {
        let received = Instant::now();
        let profile = self.resolve(&profile)?;
        let budget = profile.profile.limits.request_bytes;
        if !matches!(profile.profile.config, ConnectorConfig::Omlx(_))
            || wav.len() > budget
            || !valid_language(options.language.as_deref(), budget)
            || options
                .prompt
                .as_ref()
                .is_some_and(|prompt| prompt.len() > budget - wav.len() || prompt.trim().is_empty())
        {
            return Err(Error::InvalidRequest);
        }
        validate_wav(&wav)?;
        let audio = Audio::file(wav, options.language, options.prompt);
        let request = Request {
            model: options.model,
            limits: options.limits,
            ..Request::default()
        };
        self.submit(profile, request, None, false, Some(audio), received)
            .await
    }

    /// Transcribes microphone audio on oMLX while it's being recorded.
    ///
    /// Send audio through the returned [`AudioInput`] and read text from the
    /// [`Operation`]. The only [`Event::Progress`] means that the server has
    /// loaded the model and is ready for speech. Text arrives as
    /// [`Event::Text`], and with Qwen3-ASR after each pause in speech.
    ///
    /// The profile must use [`ConnectorConfig::Omlx`] and a speech model.
    /// Returns [`Error::QueueFull`] when the profile or endpoint has no free
    /// slot, because live audio can't wait. [`Limits::wall_time`] stops a
    /// session after 5 minutes by default.
    pub async fn transcribe_live(
        &self,
        profile: Profile,
        options: LiveTranscriptionOptions,
    ) -> Result<(AudioInput, Operation), Error> {
        let received = Instant::now();
        let profile = self.resolve(&profile)?;
        if !matches!(profile.profile.config, ConnectorConfig::Omlx(_))
            || !options.valid(profile.profile.limits.request_bytes)
        {
            return Err(Error::InvalidRequest);
        }
        let (samples, receiver) = mpsc::channel(BUFFERED_CHUNKS);
        let live = LiveAudio {
            samples: receiver,
            language: options.language,
        };
        let request = Request {
            model: options.model,
            limits: options.limits,
            ..Request::default()
        };
        let operation = self
            .submit(
                profile,
                request,
                None,
                false,
                Some(Audio::Live(live)),
                received,
            )
            .await?;
        let audio = AudioInput {
            samples,
            stop: operation.stop.clone(),
            finished: false,
        };
        Ok((audio, operation))
    }

    /// Opens a fresh native session where the profile has qualifying evidence.
    pub async fn start_session(
        &self,
        profile: Profile,
        options: SessionOptions,
    ) -> Result<Session, Error> {
        self.open_session(ResolvedProfile::resolve(&profile)?, None, options)
            .await
    }

    /// Reopens an opaque handle on the originating client or one of its clones.
    pub async fn resume_session(
        &self,
        profile: Profile,
        handle: SessionHandle,
    ) -> Result<Session, Error> {
        let profile = ResolvedProfile::resolve(&profile)?;
        if self.inner.handle_owner != handle.owner
            || profile.scope != handle.scope
            || profile.profile.model != handle.profile_default
        {
            return Err(Error::SessionScopeMismatch);
        }
        self.open_session(
            profile,
            Some(handle.identity),
            SessionOptions {
                persistent: true,
                model: handle.model,
            },
        )
        .await
    }

    pub(crate) async fn open_session(
        &self,
        mut profile: ResolvedProfile,
        reference: Option<SessionIdentity>,
        options: SessionOptions,
    ) -> Result<Session, Error> {
        let profile_default = profile.profile.model.clone();
        profile.select_model(options.model.as_deref())?;
        if options.persistent
            && !profile
                .policy()
                .is_some_and(|policy| policy.allow_persistence)
        {
            return Err(Error::SessionUnavailable);
        }
        let connector = self.connector(&profile)?;
        let gates = self.admission_gates(
            &profile,
            reference
                .as_ref()
                .map(|identity| self.session_gate(&profile.scope, identity)),
        );
        let _active = match gates.reserve()? {
            Reservation::Active(active) => active,
            Reservation::Queued(queued) => {
                let active = timeout(profile.profile.limits.queue_wait, gates.enter())
                    .await
                    .map_err(|_| Error::SessionUnavailable)?;
                drop(queued);
                active
            }
        };
        let identity = timeout(profile.profile.limits.startup, async {
            let checked = connector.check(&profile).await;
            let shape = TurnShape::new(&Request::default(), Mode::session(&options), false);
            require(&checked, &profile, &shape)?;
            if let Some(identity) = &reference
                && identity.provider_id().is_none()
            {
                return Ok(identity.clone());
            }
            if options.persistent && reference.is_none() && connector.binds_session_on_first_send()
            {
                return Ok(SessionIdentity::Deferred {
                    key: self.inner.next_id.fetch_add(1, Ordering::Relaxed),
                    provider_id: Arc::default(),
                });
            }
            let provider_id = reference.as_ref().and_then(SessionIdentity::provider_id);
            let native_id = connector
                .session(SessionSetup {
                    profile: profile.clone(),
                    reference: provider_id.map(str::to_owned),
                    persistent: options.persistent,
                })
                .await?;
            if native_id.is_empty() || provider_id.is_some_and(|expected| expected != native_id) {
                return Err(Error::SessionUnavailable);
            }
            Ok(reference.unwrap_or(SessionIdentity::Loaded(native_id)))
        })
        .await
        .map_err(|_| Error::SessionUnavailable)??;
        let gate = self.session_gate(&profile.scope, &identity);
        Ok(Session {
            client: self.clone(),
            profile,
            identity,
            options,
            profile_default,
            gate,
        })
    }
}

fn summarize(
    checked: &ConnectorCheck,
    profile: &ResolvedProfile,
) -> Vec<(Capability, CapabilityStatus)> {
    [
        Capability::StructuredOutput,
        Capability::ImageInput,
        Capability::NativeSession,
        Capability::Compaction,
        Capability::Cancellation,
    ]
    .into_iter()
    .map(|capability| {
        (
            capability,
            status(checked, &profile.scope, &profile.profile.model, capability),
        )
    })
    .collect()
}

impl Profile {
    /// Describes configured access and history without contacting a provider.
    ///
    /// This resolves the profile, which reads the filesystem to check its
    /// paths. It starts no process, opens no connection, and resolves no
    /// credential. Returns [`Error::InvalidProfile`] for an invalid profile.
    pub fn access(&self) -> Result<AccessReport, Error> {
        Ok(access(&ResolvedProfile::resolve(self)?))
    }
}
