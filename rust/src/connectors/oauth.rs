//! The OAuth flows of the connectors that connect to an account, and the signed `state` of the
//! connect routes. The app keys come from the environment (section 9.9).

use std::fmt;

use futures::future::BoxFuture;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::Sha256;

use super::Connect;
use crate::{CabinetConfig, Error, Result};

/// How long a connect state works, in seconds.
const STATE_SECONDS: i64 = 600;

/// The OAuth flow of a connector: the authorize URL, the exchange of a code, and the refresh of
/// a token.
pub trait OAuth: fmt::Debug + Send + Sync {
    /// Where the browser goes, with the provider's parameters.
    fn authorize_url(&self, redirect_uri: &str, state: &str) -> Result<String>;

    /// Exchanges the code of the callback for credentials, which cabinet stores encrypted.
    fn exchange<'a>(&'a self, code: &'a str, redirect_uri: &'a str) -> BoxFuture<'a, Result<Map<String, Value>>>;

    /// Gets a new access token from a refresh token. The answer replaces the stored credentials.
    fn refresh<'a>(&'a self, credentials: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>>;
}

/// What the connect route remembers in its `state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ConnectParams {
    /// The connector's name.
    pub connector: String,
    /// The name of the new connection.
    pub name: String,
    /// The mount path of the new connection.
    pub mount: String,
    /// The owner of the connection, if it belongs to one user or model.
    pub owner_type: Option<String>,
    /// The owner's key.
    pub owner_key: Option<String>,
    /// When the state stops working, in Unix seconds.
    pub expires_at: i64,
}

/// A signed `state` for `params`, which works for ten minutes.
pub(crate) fn sign_state(params: &ConnectParams) -> Result<String> {
    sign_state_with(&state_key()?, params)
}

fn sign_state_with(key: &[u8], params: &ConnectParams) -> Result<String> {
    let payload = base64_url(&serde_json::to_vec(params)?);
    let signature = state_signature(key, &payload)?;
    Ok(format!("{payload}.{}", base64_url(&signature)))
}

/// The parameters in a signed state, or an error when it was changed or has expired.
pub(crate) fn verify_state(state: &str) -> Result<ConnectParams> {
    verify_state_with(&state_key()?, state)
}

fn verify_state_with(key: &[u8], state: &str) -> Result<ConnectParams> {
    // A state that was changed or has expired is a forbidden request, as the PHP package answers.
    let invalid = || Error::Forbidden;
    let (payload, signature) = state.split_once('.').ok_or_else(invalid)?;
    let signature = base64_decode_url(signature).ok_or_else(invalid)?;
    let expected = state_signature(key, payload)?;
    if !constant_time_eq(&signature, &expected) {
        return Err(invalid());
    }
    let bytes = base64_decode_url(payload).ok_or_else(invalid)?;
    let params: ConnectParams = serde_json::from_slice(&bytes)?;
    if params.expires_at < unix_now() {
        return Err(invalid());
    }
    Ok(params)
}

fn state_signature(key: &[u8], payload: &str) -> Result<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| Error::Connector("cabinet can't sign the connect state".to_owned()))?;
    mac.update(payload.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

fn state_key() -> Result<Vec<u8>> {
    let app_key = laravel::config()
        .app
        .key
        .clone()
        .ok_or_else(|| Error::Connector("APP_KEY isn't set, so cabinet can't sign connect states".to_owned()))?;
    Ok(crate::credentials::key_from(&app_key).to_vec())
}

fn base64_url(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn base64_decode_url(value: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(value).ok()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// The current time in Unix seconds. States expire on the system's clock, also under a test that
/// traveled in time.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}
pub(crate) fn new_params(connector: &str, name: &str, mount: &str, owner: Option<(String, String)>) -> ConnectParams {
    let (owner_type, owner_key) = match owner {
        Some((owner_type, owner_key)) => (Some(owner_type), Some(owner_key)),
        None => (None, None),
    };
    ConnectParams {
        connector: connector.to_owned(),
        name: name.to_owned(),
        mount: mount.to_owned(),
        owner_type,
        owner_key,
        expires_at: unix_now() + STATE_SECONDS,
    }
}

/// The access token of a connection, refreshed and stored when it expired.
pub(crate) async fn access_token(connect: &Connect, oauth: &dyn OAuth) -> Result<String> {
    let credentials = connect.credentials();
    let expires_at = credentials.get("expires_at").and_then(Value::as_i64);
    let fresh = expires_at.is_none_or(|at| at > crate::tables::now() + 60);
    if fresh && let Some(token) = credentials.get("access_token").and_then(Value::as_str) {
        return Ok(token.to_owned());
    }
    if credentials.get("refresh_token").and_then(Value::as_str).is_none() {
        return Err(Error::Unauthorized(
            "the connection has no token and can't refresh it: connect the account again".to_owned(),
        ));
    }
    let refreshed = oauth.refresh(&credentials).await?;
    connect.store_credentials(refreshed.clone()).await?;
    refreshed
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| Error::Unauthorized("the provider didn't send an access token".to_owned()))
}

/// The credentials in a token response: `access_token`, `refresh_token`, and when it expires.
pub(crate) fn token_credentials(body: &Value) -> Map<String, Value> {
    let mut credentials = Map::new();
    if let Some(token) = body.get("access_token") {
        credentials.insert("access_token".to_owned(), token.clone());
    }
    if let Some(refresh) = body.get("refresh_token") {
        credentials.insert("refresh_token".to_owned(), refresh.clone());
    }
    if let Some(seconds) = body.get("expires_in").and_then(Value::as_i64) {
        credentials.insert("expires_at".to_owned(), (crate::tables::now() + seconds).into());
    }
    credentials
}

/// The provider's error, or a token response.
pub(crate) fn token_response(status: u16, body: &Value) -> Result<Map<String, Value>> {
    if let Some(error) = body.get("error") {
        let text = body
            .get("error_description")
            .and_then(Value::as_str)
            .unwrap_or_else(|| error.as_str().unwrap_or("the provider refused"));
        return Err(Error::Unauthorized(text.to_owned()));
    }
    if !(200..300).contains(&status) {
        return Err(Error::Connector(format!(
            "the provider answered {status} to the token request"
        )));
    }
    Ok(token_credentials(body))
}

/// Adds the credentials of a refresh to the ones the connection has, so a provider that doesn't
/// send a new refresh token keeps the old one.
pub(crate) fn keep_refresh_token(mut new: Map<String, Value>, old: &Map<String, Value>) -> Map<String, Value> {
    if !new.contains_key("refresh_token")
        && let Some(refresh) = old.get("refresh_token")
    {
        new.insert("refresh_token".to_owned(), refresh.clone());
    }
    new
}

/// The Microsoft Graph OAuth flow.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GraphOAuth;

impl OAuth for GraphOAuth {
    fn authorize_url(&self, redirect_uri: &str, state: &str) -> Result<String> {
        let config = CabinetConfig::current();
        require(&config.graph_client_id, "CABINET_GRAPH_CLIENT_ID")?;
        Ok(format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/authorize?{}",
            config.graph_tenant,
            query(&[
                ("client_id", config.graph_client_id.as_str()),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("response_mode", "query"),
                ("scope", "offline_access Files.Read.All Sites.Read.All"),
                ("state", state),
            ])
        ))
    }

    fn exchange<'a>(&'a self, code: &'a str, redirect_uri: &'a str) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            require(&config.graph_client_secret, "CABINET_GRAPH_CLIENT_SECRET")?;
            let response = laravel::http::client::post(format!(
                "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
                config.graph_tenant
            ))
            .form([
                ("client_id", config.graph_client_id.as_str()),
                ("client_secret", config.graph_client_secret.as_str()),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("grant_type", "authorization_code"),
                ("scope", "offline_access Files.Read.All Sites.Read.All"),
            ])
            .send()
            .await?;
            token_response(response.status().as_u16(), &response.json()?)
        })
    }

    fn refresh<'a>(&'a self, credentials: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            let refresh = refresh_token(credentials)?;
            let response = laravel::http::client::post(format!(
                "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
                config.graph_tenant
            ))
            .form([
                ("client_id", config.graph_client_id.as_str()),
                ("client_secret", config.graph_client_secret.as_str()),
                ("refresh_token", refresh.as_str()),
                ("grant_type", "refresh_token"),
                ("scope", "offline_access Files.Read.All Sites.Read.All"),
            ])
            .send()
            .await?;
            let new = token_response(response.status().as_u16(), &response.json()?)?;
            Ok(keep_refresh_token(new, credentials))
        })
    }
}

/// The Dropbox OAuth flow.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DropboxOAuth;

impl OAuth for DropboxOAuth {
    fn authorize_url(&self, redirect_uri: &str, state: &str) -> Result<String> {
        let config = CabinetConfig::current();
        require(&config.dropbox_key, "CABINET_DROPBOX_KEY")?;
        Ok(format!(
            "https://www.dropbox.com/oauth2/authorize?{}",
            query(&[
                ("client_id", config.dropbox_key.as_str()),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("token_access_type", "offline"),
                ("scope", "files.metadata.read files.content.read"),
                ("state", state),
            ])
        ))
    }

    fn exchange<'a>(&'a self, code: &'a str, redirect_uri: &'a str) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            require(&config.dropbox_secret, "CABINET_DROPBOX_SECRET")?;
            let response = laravel::http::client::post("https://api.dropboxapi.com/oauth2/token")
                .basic_auth(&config.dropbox_key, &config.dropbox_secret)
                .form([
                    ("code", code),
                    ("grant_type", "authorization_code"),
                    ("redirect_uri", redirect_uri),
                ])
                .send()
                .await?;
            token_response(response.status().as_u16(), &response.json()?)
        })
    }

    fn refresh<'a>(&'a self, credentials: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            let refresh = refresh_token(credentials)?;
            let response = laravel::http::client::post("https://api.dropboxapi.com/oauth2/token")
                .basic_auth(&config.dropbox_key, &config.dropbox_secret)
                .form([("refresh_token", refresh.as_str()), ("grant_type", "refresh_token")])
                .send()
                .await?;
            let new = token_response(response.status().as_u16(), &response.json()?)?;
            Ok(keep_refresh_token(new, credentials))
        })
    }
}

/// The Google Drive OAuth flow.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GoogleOAuth;

impl OAuth for GoogleOAuth {
    fn authorize_url(&self, redirect_uri: &str, state: &str) -> Result<String> {
        let config = CabinetConfig::current();
        require(&config.google_client_id, "CABINET_GOOGLE_CLIENT_ID")?;
        Ok(format!(
            "https://accounts.google.com/o/oauth2/v2/auth?{}",
            query(&[
                ("client_id", config.google_client_id.as_str()),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("access_type", "offline"),
                ("prompt", "consent"),
                ("scope", "https://www.googleapis.com/auth/drive.readonly"),
                ("state", state),
            ])
        ))
    }

    fn exchange<'a>(&'a self, code: &'a str, redirect_uri: &'a str) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            require(&config.google_client_secret, "CABINET_GOOGLE_CLIENT_SECRET")?;
            let response = laravel::http::client::post("https://oauth2.googleapis.com/token")
                .form([
                    ("client_id", config.google_client_id.as_str()),
                    ("client_secret", config.google_client_secret.as_str()),
                    ("code", code),
                    ("redirect_uri", redirect_uri),
                    ("grant_type", "authorization_code"),
                ])
                .send()
                .await?;
            token_response(response.status().as_u16(), &response.json()?)
        })
    }

    fn refresh<'a>(&'a self, credentials: &'a Map<String, Value>) -> BoxFuture<'a, Result<Map<String, Value>>> {
        Box::pin(async move {
            let config = CabinetConfig::current();
            let refresh = refresh_token(credentials)?;
            let response = laravel::http::client::post("https://oauth2.googleapis.com/token")
                .form([
                    ("client_id", config.google_client_id.as_str()),
                    ("client_secret", config.google_client_secret.as_str()),
                    ("refresh_token", refresh.as_str()),
                    ("grant_type", "refresh_token"),
                ])
                .send()
                .await?;
            let new = token_response(response.status().as_u16(), &response.json()?)?;
            Ok(keep_refresh_token(new, credentials))
        })
    }
}

fn refresh_token(credentials: &Map<String, Value>) -> Result<String> {
    credentials
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| Error::Unauthorized("the connection has no refresh token: connect again".to_owned()))
}

fn require(value: &str, key: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::Connector(format!("set {key} to connect this account")));
    }
    Ok(())
}

/// A query string from `(name, value)` pairs, percent-encoded.
fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::http::client::{self, response};
    use serde_json::json;

    const KEYS: [(&str, &str); 6] = [
        ("CABINET_GRAPH_CLIENT_ID", "graph-client"),
        ("CABINET_GRAPH_CLIENT_SECRET", "graph-secret"),
        ("CABINET_DROPBOX_KEY", "dropbox-key"),
        ("CABINET_DROPBOX_SECRET", "dropbox-secret"),
        ("CABINET_GOOGLE_CLIENT_ID", "google-client"),
        ("CABINET_GOOGLE_CLIENT_SECRET", "google-secret"),
    ];

    #[test]
    fn states_round_trip_and_expire() {
        let key = b"a test key";
        let params = new_params("graph", "Marketing", "connections/marketing", None);
        let state = sign_state_with(key, &params).unwrap();
        assert_eq!(verify_state_with(key, &state).unwrap(), params);
        assert!(verify_state_with(b"another key", &state).is_err());
        assert!(verify_state_with(key, &format!("{state}x")).is_err());
        let mut expired = params;
        expired.expires_at = 0;
        assert!(verify_state_with(key, &sign_state_with(key, &expired).unwrap()).is_err());
    }

    #[test]
    fn signed_states_use_the_app_key() {
        crate::test_support::in_app(async || {
            let params = new_params(
                "dropbox",
                "Marketing",
                "connections/marketing",
                Some(("user".to_owned(), "7".to_owned())),
            );
            let state = sign_state(&params).unwrap();
            assert_eq!(verify_state(&state).unwrap(), params);
            assert!(verify_state("garbage").is_err());
        });
    }

    #[test]
    fn a_state_needs_an_app_key() {
        let app = laravel::Application::configure()
            .replace_env(laravel::config::Env::default())
            .create();
        laravel::testing::__run(app.scope(async || {
            assert!(sign_state(&new_params("graph", "N", "m", None)).is_err());
        }));
    }

    #[test]
    fn a_signed_state_without_json_is_refused() {
        let key = b"a test key";
        let payload = base64_url(b"not json");
        let signature = base64_url(&state_signature(key, &payload).unwrap());
        assert!(verify_state_with(key, &format!("{payload}.{signature}")).is_err());
    }

    #[test]
    fn authorize_urls_carry_the_client_ids() {
        crate::test_support::in_app_with(
            [
                ("CABINET_GRAPH_CLIENT_ID", "graph-client"),
                ("CABINET_DROPBOX_KEY", "dropbox-key"),
                ("CABINET_GOOGLE_CLIENT_ID", "google-client"),
            ],
            async || {
                let url = GraphOAuth.authorize_url("https://app.test/callback", "state").unwrap();
                assert!(
                    url.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"),
                    "{url}"
                );
                assert!(
                    url.contains("client_id=graph-client") && url.contains("state=state"),
                    "{url}"
                );
                let url = DropboxOAuth
                    .authorize_url("https://app.test/callback", "state")
                    .unwrap();
                assert!(url.starts_with("https://www.dropbox.com/oauth2/authorize?"), "{url}");
                assert!(url.contains("client_id=dropbox-key"), "{url}");
                let url = GoogleOAuth.authorize_url("https://app.test/callback", "state").unwrap();
                assert!(
                    url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"),
                    "{url}"
                );
                assert!(url.contains("client_id=google-client"), "{url}");
            },
        );
    }

    #[test]
    fn authorize_urls_need_the_client_ids() {
        crate::test_support::in_app(async || {
            assert!(GraphOAuth.authorize_url("https://app.test/callback", "state").is_err());
            assert!(
                DropboxOAuth
                    .authorize_url("https://app.test/callback", "state")
                    .is_err()
            );
            assert!(GoogleOAuth.authorize_url("https://app.test/callback", "state").is_err());
        });
    }

    #[test]
    fn exchanges_and_refreshes_tokens_over_http() {
        crate::test_support::in_app_with(KEYS, async || {
            let http = client::fake()
                .with(
                    "login.microsoftonline.com*",
                    response()
                        .json(json!({ "access_token": "graph-at", "refresh_token": "graph-rt", "expires_in": 3600 })),
                )
                .with(
                    "api.dropboxapi.com/oauth2/token",
                    response().json(json!({ "access_token": "dbx-at", "refresh_token": "dbx-rt" })),
                )
                .with(
                    "oauth2.googleapis.com/token",
                    response().json(json!({ "access_token": "google-at", "expires_in": 600 })),
                );
            let graph = GraphOAuth.exchange("code", "https://app.test/callback").await.unwrap();
            assert_eq!(graph["access_token"], "graph-at");
            assert!(graph["expires_at"].as_i64().unwrap() > 0);
            let graph = GraphOAuth.refresh(&graph).await.unwrap();
            assert_eq!(graph["refresh_token"], "graph-rt");

            let dropbox = DropboxOAuth
                .exchange("code", "https://app.test/callback")
                .await
                .unwrap();
            assert_eq!(dropbox["access_token"], "dbx-at");
            let dropbox = DropboxOAuth.refresh(&dropbox).await.unwrap();
            assert_eq!(dropbox["refresh_token"], "dbx-rt");

            let google = GoogleOAuth.exchange("code", "https://app.test/callback").await.unwrap();
            assert_eq!(google["access_token"], "google-at");
            let google = GoogleOAuth
                .refresh(&json!({ "refresh_token": "google-rt" }).as_object().unwrap().clone())
                .await
                .unwrap();
            assert_eq!(google["access_token"], "google-at");
            // A provider that doesn't send a new refresh token keeps the old one.
            assert_eq!(google["refresh_token"], "google-rt");
            http.assert_sent(|request| request.url().contains("api.dropboxapi.com/oauth2/token"));
        });
    }

    #[test]
    fn an_exchange_needs_the_client_secret() {
        crate::test_support::in_app_with(
            [
                ("CABINET_GRAPH_CLIENT_ID", "graph-client"),
                ("CABINET_DROPBOX_KEY", "dropbox-key"),
                ("CABINET_GOOGLE_CLIENT_ID", "google-client"),
            ],
            async || {
                assert!(GraphOAuth.exchange("code", "https://app.test/callback").await.is_err());
                assert!(
                    DropboxOAuth
                        .exchange("code", "https://app.test/callback")
                        .await
                        .is_err()
                );
                assert!(GoogleOAuth.exchange("code", "https://app.test/callback").await.is_err());
            },
        );
    }

    #[test]
    fn a_refresh_needs_a_refresh_token() {
        crate::test_support::in_app_with(KEYS, async || {
            let empty = Map::new();
            assert!(matches!(
                GraphOAuth.refresh(&empty).await.unwrap_err(),
                Error::Unauthorized(_)
            ));
            assert!(matches!(
                DropboxOAuth.refresh(&empty).await.unwrap_err(),
                Error::Unauthorized(_)
            ));
            assert!(matches!(
                GoogleOAuth.refresh(&empty).await.unwrap_err(),
                Error::Unauthorized(_)
            ));
        });
    }

    #[test]
    fn a_provider_error_is_a_token_failure() {
        let error = token_response(
            400,
            &json!({ "error": "invalid_grant", "error_description": "the code is old" }),
        )
        .unwrap_err();
        assert!(
            matches!(&error, Error::Unauthorized(message) if message == "the code is old"),
            "{error}"
        );
        let error = token_response(400, &json!({ "error": "invalid_grant" })).unwrap_err();
        assert!(
            matches!(&error, Error::Unauthorized(message) if message == "invalid_grant"),
            "{error}"
        );
        let error = token_response(500, &json!({})).unwrap_err();
        assert!(
            matches!(&error, Error::Connector(message) if message.contains("500")),
            "{error}"
        );
        assert_eq!(
            token_response(200, &json!({ "access_token": "at" })).unwrap()["access_token"],
            "at"
        );
    }
}
