//! The HTTP client calls the OAuth connectors share, with the provider's errors as cabinet
//! errors.

use laravel::http::client::{PendingRequest, Response};
use serde_json::Value;

use crate::{Error, Result};

/// Sends `request` and reads its JSON. A `401` or `403` is an authentication failure, so the sync
/// marks the connection `failed`; another failure names the status and the provider's message.
pub(crate) async fn send_json(request: PendingRequest) -> Result<Value> {
    let response = request.send().await?;
    let status = response.status().as_u16();
    if status != 401 && status != 403 && !response.successful() {
        return Err(refusal(&response, status));
    }
    let body = body_json(&response);
    if status == 401 || status == 403 {
        return Err(Error::Unauthorized(message_of(body.as_ref(), status)));
    }
    body.ok_or_else(|| Error::Connector(format!("the connector answered {status} without JSON")))
}

/// As [`send_json`], with `Ok(None)` for a status in `missing`: the item is gone.
pub(crate) async fn send_json_missing(request: PendingRequest, missing: &[u16]) -> Result<Option<Value>> {
    let response = request.send().await?;
    let status = response.status().as_u16();
    if missing.contains(&status) {
        return Ok(None);
    }
    if status != 401 && status != 403 && !response.successful() {
        return Err(refusal(&response, status));
    }
    let body = body_json(&response);
    if status == 401 || status == 403 {
        return Err(Error::Unauthorized(message_of(body.as_ref(), status)));
    }
    body.map(Some)
        .ok_or_else(|| Error::Connector(format!("the connector answered {status} without JSON")))
}

/// As [`send_json_missing`], with `Ok(None)` for a `404`.
pub(crate) async fn send_json_optional(request: PendingRequest) -> Result<Option<Value>> {
    send_json_missing(request, &[404]).await
}

/// Sends `request` and reads its bytes.
pub(crate) async fn send_bytes(request: PendingRequest) -> Result<Vec<u8>> {
    let response = request.send().await?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(Error::Unauthorized(message_of(body_json(&response).as_ref(), status)));
    }
    if !response.successful() {
        return Err(refusal(&response, status));
    }
    Ok(response.bytes().to_vec())
}

fn body_json(response: &Response) -> Option<Value> {
    response.json::<Value>().ok()
}

fn message_of(body: Option<&Value>, status: u16) -> String {
    let error = body.and_then(|body| {
        body.pointer("/error/message")
            .or_else(|| body.pointer("/error_description"))
            .or_else(|| body.get("error_summary"))
            .or_else(|| body.get("error"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    });
    error.unwrap_or_else(|| format!("the connector answered {status}"))
}

fn refusal(response: &Response, status: u16) -> Error {
    let body = body_json(response);
    Error::Connector(message_of(body.as_ref(), status))
}

/// Percent-encodes a value for a query string.
pub(crate) fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}
