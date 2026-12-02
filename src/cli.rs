use crate::{Error, Part, Provider, Request, Role};

pub(crate) fn joined_prompt(
    request: &Request,
    provider: Provider,
    request_limit: usize,
) -> Result<String, Error> {
    let limit = if provider == Provider::Claude {
        request_limit.min(10 * 1024 * 1024)
    } else {
        request_limit
    };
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
    let start = prompt
        .trim_start_matches(|character: char| character.is_whitespace() || character == '\u{feff}');
    // Claude print mode exits before init on empty input, which would surface as `Uncertain`.
    if start.starts_with('/')
        || (provider == Provider::Claude && (start.is_empty() || prompt.contains('@')))
    {
        return Err(Error::InvalidRequest);
    }
    Ok(prompt)
}

fn append(prompt: &mut String, text: &str, limit: usize) -> Result<(), Error> {
    if text.len() > limit - prompt.len() {
        return Err(Error::InvalidRequest);
    }
    prompt.push_str(text);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        CliConfig, CliPolicy, Limits, Profile, ProfileConfig, transport::tests::FixtureDirs,
    };
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    pub(crate) fn profile(
        dirs: &FixtureDirs,
        route: fn(CliConfig) -> ProfileConfig,
        executable: &Path,
    ) -> Profile {
        Profile {
            id: "cli-fixture".into(),
            revision: 0,
            model: "fixture-model".into(),
            config: route(CliConfig {
                executable: executable.into(),
                search_path: vec!["/bin".into(), "/usr/bin".into()],
                workspace: dirs.second.clone(),
                login_home: dirs.first.clone(),
                environment: [("FIXTURE_ENTRY".into(), "test".into())].into(),
                credential: None,
                policy: CliPolicy::default(),
            }),
            limits: Limits::default(),
        }
    }

    pub(crate) fn executable(dirs: &FixtureDirs, script: &str) -> std::path::PathBuf {
        let path = dirs.root.join("fixture peer");
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    pub(crate) fn live_profile(
        provider: &str,
        route: fn(crate::CliConfig) -> crate::ProfileConfig,
        workspace: &FixtureDirs,
    ) -> Profile {
        use std::path::PathBuf;

        let executable_key = format!("ALT_AI_LIVE_{provider}");
        let model_key = format!("{executable_key}_MODEL");
        let executable = std::env::var_os(&executable_key)
            .map(PathBuf::from)
            .unwrap_or_else(|| panic!("set {executable_key} to the CLI executable"));
        let mut profile = profile(workspace, route, &executable);
        profile.model = std::env::var(&model_key).unwrap_or_else(|_| panic!("set {model_key}"));
        let (crate::ProfileConfig::Claude(cli) | crate::ProfileConfig::Qwen(cli)) =
            &mut profile.config
        else {
            unreachable!();
        };
        cli.login_home = std::env::var_os("HOME").expect("login home").into();
        cli.search_path =
            std::env::split_paths(&std::env::var_os("PATH").expect("search path")).collect();
        cli.environment.clear();
        if provider == "CLAUDE" {
            let user = std::env::var_os("USER").expect("Claude login account name");
            cli.environment.insert("USER".into(), user);
        }
        profile
    }

    pub(crate) async fn live_text(connector: &crate::Connector, profile: &Profile) {
        use crate::{CapabilityStatus, Event, FinalStatus, Provider, Request, StageStatus};

        let report = connector.check(profile).await;
        assert_eq!(report.transport, StageStatus::Passed, "{report:?}");
        let claude = profile.config.provider() == Provider::Claude;
        if claude {
            assert_eq!(report.tools, StageStatus::Inapplicable);
            assert_eq!(report.authentication, StageStatus::Passed, "{report:?}");
        } else {
            assert_eq!(report.tools, StageStatus::Unknown);
        }
        assert!(
            report
                .capabilities
                .iter()
                .all(|(_, stage)| *stage == CapabilityStatus::Unknown)
        );

        // Literal Qwen input is verified at the loopback endpoint. The live
        // smoke checks that the reference model produces visible text.
        let (prompt, marker) = if claude {
            (
                "Reply with just ALT_AI_SYNTHETIC.",
                Some("ALT_AI_SYNTHETIC"),
            )
        } else {
            (
                "What is two plus two? Reply with a short text answer.",
                None,
            )
        };
        let request = Request::text(prompt);
        let check_text = |text: &str| {
            assert!(!text.trim().is_empty(), "expected visible assistant text");
            if let Some(marker) = marker {
                assert!(text.contains(marker));
            }
        };
        let operation = connector
            .run_once(profile.clone(), request.clone())
            .await
            .unwrap();
        let mut events = operation.events().unwrap();
        let mut text = String::new();
        while let Some(event) = events.recv().await {
            if let Event::Text(delta) = event {
                text.push_str(&delta);
            }
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        check_text(&text);
        assert_eq!(text, outcome.text);

        let outcome = connector
            .run_once(profile.clone(), request)
            .await
            .unwrap()
            .result()
            .await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        check_text(&outcome.text);
        assert!(outcome.effective_model.is_some());
    }
}
