use super::{ProcessLaunch, ResolvedProfile, policy};
use crate::Error;
use crate::connector::cli::{executable, resolve_cli};
use crate::{CodexConfig, profile::directory};

pub(in crate::connector) fn resolve_config(
    codex: &mut CodexConfig,
) -> Result<Option<std::path::PathBuf>, Error> {
    resolve_cli(&mut codex.cli)?;
    restrict_codex(codex)?;
    codex
        .cli
        .environment
        .remove(std::ffi::OsStr::new("CODEX_HOME"));
    if let Some(home) = &mut codex.home {
        *home = directory(home)?;
        return Ok(None);
    }
    let home = codex.cli.login_home.join(".codex");
    Ok(Some(match home.canonicalize() {
        Ok(path) if path.is_dir() => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => home,
        _ => return Err(Error::InvalidProfile),
    }))
}

fn restrict_codex(codex: &mut CodexConfig) -> Result<(), Error> {
    let cli = &codex.cli;
    if cli.credential.is_some()
        || cli.workspace.to_str().is_none()
        || cli.environment.keys().any(|name| {
            let name = name.to_string_lossy();
            matches!(
                name.as_ref(),
                "OPENAI_API_KEY"
                    | "CODEX_API_KEY"
                    | "CODEX_ACCESS_TOKEN"
                    | "NODE_OPTIONS"
                    | "NODE_TLS_REJECT_UNAUTHORIZED"
                    | "BASH_ENV"
                    | "ENV"
                    | "ZDOTDIR"
            ) || name.starts_with("DYLD_")
        })
    {
        return Err(Error::InvalidProfile);
    }
    if let Some(filesystem) = &mut codex.filesystem {
        filesystem.command = executable(&filesystem.command).ok_or(Error::InvalidProfile)?;
        let mut folders = filesystem
            .extra_folders
            .iter()
            .map(|path| directory(path))
            .collect::<Result<Vec<_>, _>>()?;
        if filesystem.command.to_str().is_none()
            || folders.iter().any(|path| path.to_str().is_none())
        {
            return Err(Error::InvalidProfile);
        }
        folders.retain(|path| *path != cli.workspace);
        folders.sort();
        folders.dedup();
        filesystem.extra_folders = folders;
    }
    Ok(())
}

pub(in crate::connector) fn launch<'a>(
    profile: &'a ResolvedProfile,
    overlay: &'a [(std::ffi::OsString, std::ffi::OsString)],
) -> ProcessLaunch<'a> {
    let config = policy::config(profile);
    ProcessLaunch {
        cli: &config.cli,
        limits: &profile.profile.limits,
        overlay,
        final_variable: Some((
            "CODEX_HOME",
            config.home.as_deref().map(std::path::Path::as_os_str),
        )),
    }
}

pub(in crate::connector) fn validate_message(message: &crate::Message) -> Result<(), Error> {
    if message.role != crate::Role::User {
        return Err(Error::InvalidRequest);
    }
    Ok(())
}
