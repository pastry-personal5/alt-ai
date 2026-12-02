use crate::Diagnostic;

pub(crate) async fn http_json(
    response: &mut reqwest::Response,
    byte_limit: usize,
) -> Result<serde_json::Value, Diagnostic> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| Diagnostic::TransportFailed)?
    {
        if bytes.len().saturating_add(chunk.len()) > byte_limit {
            return Err(Diagnostic::WireLimit);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Diagnostic::InvalidTerminal)
}
