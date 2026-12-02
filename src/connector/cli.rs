use crate::{
    CliConfig, CliPolicy, Diagnostic, Error, Part, Request, Role, StageStatus, profile::directory,
};
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

pub(crate) fn joined_prompt(request: &Request, limit: usize) -> Result<String, Error> {
    let prompt = join_prompt(request, limit)?;
    if prompt_start(&prompt).starts_with('/') {
        return Err(Error::InvalidRequest);
    }
    Ok(prompt)
}

/// Joins user-role text without rejecting a leading slash command.
pub(super) fn join_prompt(request: &Request, limit: usize) -> Result<String, Error> {
    let mut prompt = String::new();
    for (index, message) in request.messages.iter().enumerate() {
        if message.role != Role::User {
            return Err(Error::InvalidRequest);
        }
        if index != 0 {
            append(&mut prompt, "\n\n", limit)?;
        }
        for part in &message.parts {
            if let Part::Text(text) = part {
                append(&mut prompt, text, limit)?;
            }
        }
    }
    Ok(prompt)
}

pub(super) fn prompt_start(prompt: &str) -> &str {
    prompt
        .trim_start_matches(|character: char| character.is_whitespace() || character == '\u{feff}')
}

fn append(prompt: &mut String, text: &str, limit: usize) -> Result<(), Error> {
    if text.len() > limit - prompt.len() {
        return Err(Error::InvalidRequest);
    }
    prompt.push_str(text);
    Ok(())
}

/// A strict `major.minor.patch` CLI version.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Version(pub(crate) u64, pub(crate) u64, pub(crate) u64);

impl Version {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut groups = value.split('.').map(|group| {
            // `u64::from_str` also accepts a leading plus sign.
            let digits = group.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| group.parse().ok()).flatten()
        });
        let version = Self(groups.next()??, groups.next()??, groups.next()??);
        groups.next().is_none().then_some(version)
    }
}

/// Exact tool names, each with the first version that passed its proof.
pub(crate) type ProvenTools = [(&'static str, Version)];

/// Fails unless every allowed name is proven for this version.
pub(crate) fn check_tools(
    policy: &CliPolicy,
    version: Option<Version>,
    proven: &ProvenTools,
) -> Result<(), Diagnostic> {
    match tool_stage(policy, version, proven) {
        StageStatus::Passed | StageStatus::Inapplicable => Ok(()),
        StageStatus::Failed | StageStatus::Unknown => Err(Diagnostic::ToolUnavailable),
    }
}

/// Reports whether the table covers the allowed tools, without opening a session.
pub(crate) fn tool_stage(
    policy: &CliPolicy,
    version: Option<Version>,
    proven: &ProvenTools,
) -> StageStatus {
    if policy.allowed_tools.is_empty() {
        return StageStatus::Inapplicable;
    }
    let qualifies = |name: &String| {
        proven.iter().any(|(tool, first)| {
            tool == name && version.is_none_or(|version| version.0 == first.0 && version >= *first)
        })
    };
    if !policy.allowed_tools.iter().all(qualifies) {
        StageStatus::Failed
    } else if version.is_none() {
        StageStatus::Unknown
    } else {
        StageStatus::Passed
    }
}

/// Whether a variable could supply a secret, change the CLI's policy, or load code.
///
/// Qwen settings can use any variable name for a key, so this can't catch every key.
fn reserved_variable(name: &str) -> bool {
    const PREFIXES: [&str; 6] = [
        "ANTHROPIC_",
        "CLAUDE",
        "DYLD_",
        "QWEN",
        "SANDBOX",
        "SEATBELT_",
    ];
    const SUFFIXES: [&str; 4] = ["_API_KEY", "_SANDBOX", "_SECRET", "_TOKEN"];
    const NAMES: [&str; 9] = [
        "BASH_ENV",
        "DISABLE_AUTOUPDATER",
        "ENABLE_TOOL_SEARCH",
        "ENV",
        "HOME",
        "NODE_OPTIONS",
        "PATH",
        "SHELL",
        "ZDOTDIR",
    ];
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        || NAMES.contains(&name)
}

pub(super) struct ProfileRules {
    pub(super) config_variable: &'static str,
    pub(super) default_dir: &'static str,
    pub(super) extra_login_file: Option<&'static str>,
    pub(super) allow_tools: bool,
    pub(super) unset_default: bool,
}

/// Applies shared CLI rules to resolved settings.
pub(super) fn restrict_cli(cli: &mut CliConfig, rules: &ProfileRules) -> Result<(), Error> {
    let (variable, default) = (rules.config_variable, rules.default_dir);
    let reserved = |name: &OsString| name != variable && reserved_variable(&name.to_string_lossy());
    if cli.credential.is_some() || cli.environment.keys().any(reserved) {
        return Err(Error::InvalidProfile);
    }
    if !rules.allow_tools && !cli.policy.allowed_tools.is_empty() {
        return Err(Error::InvalidProfile);
    }
    if let Some(value) = cli.environment.get_mut(OsStr::new(variable)) {
        let path = directory(Path::new(value))?;
        // Some default logins require the config variable to be unset.
        if rules.unset_default
            && cli.login_home.join(default).canonicalize().ok().as_ref() == Some(&path)
        {
            cli.environment.remove(OsStr::new(variable));
        } else {
            *value = path.into_os_string();
        }
    }
    if !cli.policy.allowed_tools.is_empty() && overlaps_login(cli, rules) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

/// Whether the workspace contains, or lies within, a login or configuration path.
pub(super) fn overlaps_login(cli: &CliConfig, rules: &ProfileRules) -> bool {
    login_paths(cli, rules)
        .iter()
        .any(|path| cli.workspace.starts_with(path) || path.starts_with(&cli.workspace))
}

/// Returns each login and configuration path, along with its target if it's a symlink.
pub(super) fn login_paths(cli: &CliConfig, rules: &ProfileRules) -> Vec<PathBuf> {
    let (variable, default) = (rules.config_variable, rules.default_dir);
    let mut paths = vec![match cli.environment.get(OsStr::new(variable)) {
        Some(path) => PathBuf::from(path),
        None => cli.login_home.join(default),
    }];
    if let Some(file) = rules.extra_login_file {
        paths.push(cli.login_home.join(file));
    }
    let targets: Vec<_> = paths.iter().flat_map(|path| path.canonicalize()).collect();
    paths.extend(targets);
    paths.sort();
    paths.dedup();
    paths
}

pub(super) fn executable(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    if !path.is_absolute() {
        return None;
    }
    let path = path.canonicalize().ok()?;
    let meta = path.metadata().ok()?;
    (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(path)
}

pub(super) fn resolve_cli(cli: &mut CliConfig) -> Result<(), Error> {
    cli.executable = if cli.executable.is_absolute() {
        executable(&cli.executable)
    } else if cli.executable.file_name() == Some(cli.executable.as_os_str()) {
        cli.search_path
            .iter()
            .filter(|dir| dir.is_absolute())
            .find_map(|dir| executable(&dir.join(&cli.executable)))
    } else {
        None
    }
    .ok_or(Error::InvalidProfile)?;
    cli.workspace = directory(&cli.workspace)?;
    cli.login_home = directory(&cli.login_home)?;
    if cli.search_path.iter().any(|path| !path.is_absolute()) {
        return Err(Error::InvalidProfile);
    }
    Ok(())
}

pub(super) fn account_prompt(request: &Request, size: usize, limit: usize) -> Result<usize, Error> {
    let size = size.saturating_add(request.messages.len().saturating_sub(1).saturating_mul(2));
    if size > limit {
        return Err(Error::InvalidRequest);
    }
    Ok(size)
}
