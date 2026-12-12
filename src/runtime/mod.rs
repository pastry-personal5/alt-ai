use crate::{
    Client,
    api::*,
    connector::Turn,
    operation::{Delivery, Operation},
    profile::ResolvedProfile,
    session::Session,
};
use std::sync::{Arc, atomic::Ordering};
use tokio::{sync::watch, time::Instant};
use tracing::instrument::WithSubscriber;

mod admission;
mod capability;
mod request;
mod supervisor;

pub(crate) use admission::Reservation;
pub(crate) use admission::Runtime;
pub(crate) use capability::{
    CapabilityEvidence, Mode, check_connector, needs_evidence, qualification_diagnostic, require,
    status,
};
use request::Prepared;
pub(crate) use request::{OperationKind, RequestShape};
use supervisor::{Publication, Supervisor};

#[cfg(test)]
pub(crate) mod tests;

impl Client {
    pub(crate) async fn submit(
        &self,
        mut profile: ResolvedProfile,
        request: Request,
        session: Option<&Session>,
        compact: bool,
        received: Instant,
    ) -> Result<Operation, Error> {
        let mode = session.map_or(Mode::OneShot, |session| Mode::session(&session.options));
        let prepared = Prepared::new(&profile, &request, compact)?;
        if session.is_some()
            && (prepared.model != profile.profile.model
                || request
                    .messages
                    .iter()
                    .any(|message| message.role != Role::User))
        {
            return Err(Error::InvalidRequest);
        }
        profile.profile.model.clone_from(&prepared.model);
        let shape = RequestShape::new(&request, mode, compact);
        let connector = self.connector(&profile)?;
        let gates =
            self.admission_gates(&profile, session.map(|session| Arc::clone(&session.gate)));
        let reservation = gates.reserve()?;
        let mut admitted_evidence = None;
        if needs_evidence(&shape, &profile.profile.config) {
            let checked = check_connector(Some(Arc::clone(&connector)), &profile).await;
            require(&checked, &profile, &shape)?;
            if matches!(reservation, Reservation::Active(_)) {
                admitted_evidence = Some(checked);
            }
        }
        let limits = &profile.profile.limits;
        let delivery = Arc::new(Delivery::new(limits.event_count, limits.event_bytes));
        let submitted = Instant::now();
        let (result_send, result) = watch::channel(None);
        let (stop, stop_receive) = watch::channel(false);
        let operation_id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let work = Turn {
            profile,
            request,
            shape,
            model: prepared.model.clone(),
            operation_id,
            native_session: session.map(|session| session.identity.clone()),
            compact,
        };
        let mut supervisor = Supervisor::new(
            self.inner.handle_owner,
            &work,
            prepared,
            Arc::clone(&delivery),
            received,
            submitted,
        );
        let mut fallback = supervisor.outcome.clone();
        fallback.status = FinalStatus::Uncertain;
        fallback.diagnostics.push(Diagnostic::TransportFailed);
        let publication = Publication {
            delivery: Arc::clone(&delivery),
            result: result_send,
            fallback: Some(fallback),
            received,
        };
        tokio::spawn(
            async move {
                supervisor
                    .run(
                        connector,
                        work,
                        &gates,
                        reservation,
                        admitted_evidence,
                        stop_receive,
                    )
                    .await;
                let outcome = supervisor.finish();
                publication.finish(outcome);
            }
            .with_current_subscriber(),
        );
        Ok(Operation {
            delivery,
            result,
            stop,
        })
    }
}
