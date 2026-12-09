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

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::http::client::{self, response};
    use serde_json::json;

    #[test]
    fn a_provider_error_names_the_status_and_its_message() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with(
                "example.test/*",
                response().status(500).json(json!({ "error": { "message": "boom" } })),
            );
            let error = send_json(client::get("https://example.test/x")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Connector(message) if message == "boom"),
                "{error}"
            );
        });
    }

    #[test]
    fn a_401_or_403_is_unauthorized() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with(
                    "example.test/401",
                    response().status(401).json(json!({ "error_description": "expired" })),
                )
                .with(
                    "example.test/403",
                    response().status(403).json(json!({ "error_summary": "refused" })),
                );
            let error = send_json(client::get("https://example.test/401")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Unauthorized(message) if message == "expired"),
                "{error}"
            );
            let error = send_json(client::get("https://example.test/403")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Unauthorized(message) if message == "refused"),
                "{error}"
            );
        });
    }

    #[test]
    fn a_success_without_json_is_a_connector_error() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("example.test/*", "not json");
            let error = send_json(client::get("https://example.test/x")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Connector(message) if message.contains("without JSON")),
                "{error}"
            );
            let error = send_json_missing(client::get("https://example.test/x"), &[404])
                .await
                .unwrap_err();
            assert!(
                matches!(&error, Error::Connector(message) if message.contains("without JSON")),
                "{error}"
            );
        });
    }

    #[test]
    fn missing_statuses_are_gone() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("example.test/409", response().status(409).body("{}"))
                .with("example.test/404", response().status(404).body("{}"));
            assert!(
                send_json_missing(client::get("https://example.test/409"), &[409])
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(
                send_json_optional(client::get("https://example.test/404"))
                    .await
                    .unwrap()
                    .is_none()
            );
        });
    }

    #[test]
    fn errors_of_missing_requests_are_mapped() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("example.test/401", response().status(401).body("{}"))
                .with(
                    "example.test/500",
                    response().status(500).json(json!({ "error": "down" })),
                );
            let error = send_json_missing(client::get("https://example.test/401"), &[404])
                .await
                .unwrap_err();
            assert!(matches!(error, Error::Unauthorized(_)), "{error}");
            let error = send_json_optional(client::get("https://example.test/500"))
                .await
                .unwrap_err();
            assert!(matches!(error, Error::Connector(_)), "{error}");
        });
    }

    #[test]
    fn bytes_are_read_and_errors_mapped() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("example.test/bytes", response().body(b"BYTES".to_vec()))
                .with(
                    "example.test/403",
                    response().status(403).json(json!({ "error": { "message": "no" } })),
                )
                .with("example.test/500", response().status(500).body("boom"));
            assert_eq!(
                send_bytes(client::get("https://example.test/bytes")).await.unwrap(),
                b"BYTES"
            );
            let error = send_bytes(client::get("https://example.test/403")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Unauthorized(message) if message == "no"),
                "{error}"
            );
            let error = send_bytes(client::get("https://example.test/500")).await.unwrap_err();
            assert!(matches!(error, Error::Connector(_)), "{error}");
        });
    }

    #[test]
    fn a_body_names_the_providers_message() {
        assert_eq!(message_of(Some(&json!({ "error": { "message": "m" } })), 500), "m");
        assert_eq!(message_of(Some(&json!({ "error": "e" })), 500), "e");
        assert_eq!(message_of(None, 500), "the connector answered 500");
    }

    #[test]
    fn values_are_encoded_for_a_query_string() {
        assert_eq!(encode("a b/c"), "a+b%2Fc");
        assert_eq!(encode("plain"), "plain");
    }
}
