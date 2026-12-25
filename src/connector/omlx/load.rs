use super::{control_json, http_failure, send_error};
use crate::{
    api::*,
    connector::{ConnectorEvent, ConnectorEventKind as Kind, Exchange, Task},
};
use reqwest::{RequestBuilder, StatusCode};
use std::collections::VecDeque;

/// Loads a model. The server replies only after loading finishes.
pub(super) struct Load {
    reply: Option<Task<'static, Result<VecDeque<Kind>, Diagnostic>>>,
    records: VecDeque<Kind>,
}

impl Load {
    pub(super) fn new(request: RequestBuilder, model: String, operation_id: u64) -> Self {
        Self {
            reply: Some(Box::pin(load(request, model, operation_id))),
            records: VecDeque::new(),
        }
    }
}

async fn load(
    request: RequestBuilder,
    model: String,
    operation_id: u64,
) -> Result<VecDeque<Kind>, Diagnostic> {
    let mut reply = request.send().await.map_err(send_error)?;
    if reply.status() != StatusCode::OK {
        let (status, diagnostic) = http_failure(reply.status());
        return Ok([Kind::Terminal {
            operation_id,
            status,
            diagnostic: Some(diagnostic),
            effective_model: None,
        }]
        .into());
    }
    let body = control_json(&mut reply).await?;
    if body["status"] != "ok" || body["model_id"] != model.as_str() {
        return Err(Diagnostic::InvalidProtocol);
    }
    Ok([
        Kind::Accepted,
        Kind::Terminal {
            operation_id,
            status: FinalStatus::Completed,
            diagnostic: None,
            effective_model: Some(model),
        },
    ]
    .into())
}

impl Exchange for Load {
    fn next(&mut self) -> Task<'_, Result<Option<ConnectorEvent>, Diagnostic>> {
        Box::pin(async {
            if let Some(reply) = &mut self.reply {
                let result = reply.await;
                self.reply = None;
                self.records = result?;
            }
            Ok(self
                .records
                .pop_front()
                .map(|kind| ConnectorEvent { bytes: 0, kind }))
        })
    }

    fn stop(&mut self) -> Task<'_, ()> {
        Box::pin(async { self.reply = None })
    }

    fn approval(&mut self, _: bool) {}

    fn cleanup(&mut self) -> Task<'_, bool> {
        Box::pin(async {
            self.reply = None;
            self.records.clear();
            true
        })
    }
}
