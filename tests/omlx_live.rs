use alt_ai::{
    Client, ConnectorConfig, CredentialError, CredentialRef, CredentialResolver, Event,
    FinalStatus, Limits, Message, OmlxConfig, OmlxOptions, Part, Profile, ProviderOptions, Request,
    Role, Secret, StageStatus,
};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

struct InferenceKey;

impl CredentialResolver for InferenceKey {
    fn resolve<'a>(
        &'a self,
        _: &'a CredentialRef,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, CredentialError>> + Send + 'a>> {
        Box::pin(async {
            std::env::var("OMLX_API_KEY")
                .map(Secret::new)
                .map_err(|_| CredentialError)
        })
    }
}

fn reference_profile(model: String) -> Profile {
    let mut config = OmlxConfig::default();
    if let Ok(endpoint) = std::env::var("ALT_AI_OMLX_ENDPOINT") {
        config.endpoint = endpoint;
    }
    if std::env::var_os("OMLX_API_KEY").is_some() {
        config.credential = Some(CredentialRef("omlx-inference".into()));
    }
    Profile {
        id: "omlx-reference".into(),
        revision: 1,
        model,
        config: ConnectorConfig::Omlx(config),
        limits: Limits {
            startup: Duration::from_secs(15),
            no_progress: Duration::from_secs(45),
            ..Limits::default()
        },
    }
}

#[tokio::test]
#[ignore = "requires a caller-managed oMLX 0.8.5 server and a chat model"]
async fn reference_omlx_connector() {
    let model =
        std::env::var("ALT_AI_OMLX_MODEL").expect("set ALT_AI_OMLX_MODEL to an advertised chat ID");
    let profile = reference_profile(model.clone());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    assert!(
        client
            .list_models(&profile)
            .await
            .unwrap()
            .iter()
            .any(|entry| entry.model == model)
    );
    let report = client.capabilities(&profile, Some(&model)).await.unwrap();
    assert_eq!(report.check.provider_version.as_deref(), Some("0.8.5"));
    assert_eq!(report.check.authentication, StageStatus::Passed);
    assert_eq!(report.check.model, StageStatus::Passed);
    assert_eq!(report.check.inference, StageStatus::Unknown);

    for consume_events in [false, true] {
        // A deliberately absent default proves that the explicit override is used.
        let mut profile = profile.clone();
        profile.model = "unused-alt-ai-default".into();
        let operation = client
            .run(
                profile,
                Request {
                    model: Some(model.clone()),
                    messages: [
                        (Role::User, "Remember the word ORCHID."),
                        (Role::Assistant, "I will remember it."),
                        (
                            Role::User,
                            "Reply with the word I asked you to remember. Give only that word.",
                        ),
                    ]
                    .into_iter()
                    .map(|(role, text)| Message {
                        role,
                        parts: vec![Part::Text(text.into())],
                    })
                    .collect(),
                    ..Request::default()
                },
            )
            .await
            .unwrap();
        let mut provisional = String::new();
        if consume_events {
            let mut events = operation.events().unwrap();
            while let Some(event) = events.recv().await {
                if let Event::Text(text) = event {
                    provisional.push_str(&text);
                }
            }
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert_eq!(outcome.requested_model, model);
        assert_eq!(outcome.effective_model.as_deref(), Some(model.as_str()));
        assert!(outcome.text.to_ascii_uppercase().contains("ORCHID"));
        if consume_events {
            assert_eq!(provisional, outcome.text);
        }
        println!(
            "oMLX {} model {model} stream events {consume_events} status {:?} usage {:?}",
            report.check.provider_version.as_deref().unwrap(),
            outcome.status,
            outcome.usage
        );
    }
}

#[tokio::test]
#[ignore = "requires the reference oMLX 0.8.5 Qwen vision model"]
async fn reference_omlx_thinking_toggle() {
    let profile = reference_profile("Qwen4-35B-A3B-oQ6e-mtp".into());
    let client = Client::with_credentials(Arc::new(InferenceKey));
    for enabled in [false, true] {
        let mut options = OmlxOptions::default();
        options.enable_thinking = Some(enabled);
        let operation = client
            .run(
                profile.clone(),
                Request {
                    options: ProviderOptions::Omlx(options),
                    ..Request::text("What is 17 times 19? Give the answer only.")
                },
            )
            .await
            .unwrap();
        let mut events = operation.events().unwrap();
        let mut reasoning_progress = false;
        while let Some(event) = events.recv().await {
            reasoning_progress |= matches!(event, Event::Progress);
        }
        let outcome = operation.result().await;
        assert_eq!(outcome.status, FinalStatus::Completed, "{outcome:?}");
        assert!(outcome.text.contains("323"));
        assert_eq!(reasoning_progress, enabled, "thinking requested: {enabled}");
    }
}
