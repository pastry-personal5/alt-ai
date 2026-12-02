/// Optional behavior that requires scoped evidence.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum Capability {
    /// Schema-constrained results.
    StructuredOutput,
    /// Image input.
    ImageInput,
    /// Native session continuation.
    NativeSession,
    /// Confirmed native compaction.
    Compaction,
    /// Provider-confirmed interruption.
    Cancellation,
}

/// Strength of evidence for a capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityStatus {
    /// A qualifying live probe passed in scope.
    Verified,
    /// The connector or tested configuration does not support the capability.
    Unsupported,
    /// Evidence is absent, expired, or outside the applicable scope.
    Unknown,
}

/// Observation for a stage of profile readiness.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StageStatus {
    /// Stage passed.
    Passed,
    /// Stage failed.
    Failed,
    /// Stage was not established.
    #[default]
    Unknown,
    /// Stage is not applicable to this connector.
    Inapplicable,
}

/// Readiness observations for the profile's default model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CheckReport {
    /// Local configuration resolution.
    pub configuration: StageStatus,
    /// Transport compatibility.
    pub transport: StageStatus,
    /// Authentication stage.
    pub authentication: StageStatus,
    /// Model availability.
    pub model: StageStatus,
    /// Inference readiness.
    pub inference: StageStatus,
    /// Whether each allowed tool is proven for the observed CLI version.
    ///
    /// CLI connectors separately check the effective policy before dispatch.
    /// A Claude profile with `managed_tools` and an empty `allowed_tools`
    /// reports `Unknown`: its tools are live, but Claude's policy can't be
    /// proven before dispatch.
    pub tools: StageStatus,
    /// Provider version observed during the connector check.
    pub provider_version: Option<String>,
    /// Optional capability statuses evaluated in the selected profile scope.
    ///
    /// A verified capability has an applicable mode. Exact feature combinations
    /// are checked when submitting a request.
    pub capabilities: Vec<(Capability, CapabilityStatus)>,
}
