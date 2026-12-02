use super::{
    Connector, ConnectorCheck, ConnectorEvent, ConnectorEventKind, Exchange, SessionSetup, Task,
    Turn,
};
use crate::{
    CheckReport, Client, ConnectorConfig, ConnectorId, Diagnostic, Error, Event, FinalStatus,
    Limits, Outcome, Part, Profile, Provider, Request, StageStatus, profile::ResolvedProfile,
};
use std::collections::VecDeque;

pub(super) struct Echo;

impl Connector for Echo {
    fn id(&self) -> ConnectorId {
        ConnectorId::Echo
    }

    fn check<'a>(&'a self, _: &'a ResolvedProfile) -> Task<'a, ConnectorCheck> {
        Box::pin(async {
            ConnectorCheck {
                report: CheckReport {
                    transport: StageStatus::Passed,
                    ..CheckReport::default()
                },
                ..ConnectorCheck::default()
            }
        })
    }

    fn open(&self, turn: Turn) -> Task<'_, Result<Box<dyn Exchange>, Diagnostic>> {
        Box::pin(async move {
            let text: String = turn
                .request
                .messages
                .into_iter()
                .flat_map(|message| message.parts)
                .filter_map(|part| match part {
                    Part::Text(text) => Some(text),
                    Part::Image { .. } => None,
                })
                .collect();
            let events = [
                ConnectorEventKind::Accepted,
                ConnectorEventKind::Text(text),
                ConnectorEventKind::Terminal {
                    operation_id: turn.operation_id,
                    status: FinalStatus::Completed,
                    effective_model: Some(turn.model),
                    diagnostic: None,
                },
            ]
            .into();
            Ok(Box::new(EchoExchange(events)) as Box<dyn Exchange>)
        })
    }

    fn session(&self, _: SessionSetup) -> Task<'_, Result<String, Error>> {
        Box::pin(async { Err(Error::SessionUnavailable) })
    }
}

struct EchoExchange(VecDeque<ConnectorEventKind>);

impl Exchange for EchoExchange {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            Ok(self.0.pop_front().map(|kind| ConnectorEvent {
                bytes: match &kind {
                    ConnectorEventKind::Text(text) => text.len(),
                    _ => 0,
                },
                kind,
            }))
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async { self.0.clear() })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async { true })
    }
}

fn profile() -> Profile {
    Profile {
        id: "echo".into(),
        revision: 1,
        model: "fixture-echo".into(),
        config: ConnectorConfig::Echo,
        limits: Limits::default(),
    }
}

fn assert_outcome(outcome: &Outcome) {
    assert_eq!(outcome.status, FinalStatus::Completed);
    assert_eq!(outcome.provider, Provider::Echo);
    assert_eq!(outcome.connector, ConnectorId::Echo);
    assert_eq!(outcome.text, "echo through the registry");
}

#[tokio::test]
async fn runs_without_taking_the_stream() {
    let client = Client::new();
    let profile = profile();
    assert_eq!(client.check(&profile).await.transport, StageStatus::Passed);
    let operation = client
        .run(profile, Request::text("echo through the registry"))
        .await
        .unwrap();
    assert_outcome(&operation.result().await);
}

#[tokio::test]
async fn streams_text_and_reconciles_the_outcome() {
    let operation = Client::new()
        .run(profile(), Request::text("echo through the registry"))
        .await
        .unwrap();
    let mut events = operation.events().unwrap();
    let mut streamed = String::new();
    while let Some(event) = events.recv().await {
        if let Event::Text(text) = event {
            streamed.push_str(&text);
        }
    }
    let outcome = operation.result().await;
    assert_eq!(streamed, outcome.text);
    assert_outcome(&outcome);
}
