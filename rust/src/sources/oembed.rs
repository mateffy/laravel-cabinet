//! oEmbed: one way to ask many sites about a URL. Use [`fetch`] in a source of your own, for a
//! service such as Loom or SoundCloud:
//!
//! ```ignore
//! fn resolve(&self, id: &str) -> impl Future<Output = laravel::Result<ExternalInfo>> + Send {
//!     oembed::fetch("https://www.loom.com/v1/oembed", format!("https://www.loom.com/share/{id}"))
//! }
//! ```

use laravel::http::client;
use laravel::prelude::*;
use serde::Deserialize;

use super::ExternalInfo;

#[derive(Debug, Deserialize)]
struct Response {
    title: Option<String>,
    author_name: Option<String>,
    thumbnail_url: Option<String>,
    duration: Option<f64>,
}

/// What `endpoint` says about `url`. Only `https` endpoints are asked; anything else, and any
/// failure, gives an empty result rather than an error, so the item can still be added.
pub async fn fetch(endpoint: &str, url: String) -> laravel::Result<ExternalInfo> {
    if !endpoint.starts_with("https://") {
        return Ok(ExternalInfo::default());
    }
    let response = client::get(endpoint)
        .query([("url", url.as_str()), ("format", "json")])
        .timeout(5.seconds())
        .await;
    let Ok(response) = response else {
        return Ok(ExternalInfo::default());
    };
    if !response.status().is_success() {
        return Ok(ExternalInfo::default());
    }
    let Ok(found) = response.json::<Response>() else {
        return Ok(ExternalInfo::default());
    };
    Ok(ExternalInfo {
        title: found.title,
        author: found.author_name,
        thumbnail: found.thumbnail_url.filter(|url| url.starts_with("https://")),
        duration: found.duration.and_then(seconds),
        url: Some(url),
    })
}

fn seconds(duration: f64) -> Option<u32> {
    if duration.is_finite() && duration >= 0.0 && duration < f64::from(u32::MAX) {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked above")]
        Some(duration.round() as u32)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::http::client::{self, response};
    use serde_json::json;

    #[test]
    fn only_https_endpoints_are_asked() {
        crate::test_support::in_app(async || {
            let http = client::fake();
            let found = fetch("http://example.test/oembed", "https://example.test/v".to_owned())
                .await
                .unwrap();
            assert_eq!(found, ExternalInfo::default());
            http.assert_nothing_sent();
        });
    }

    #[test]
    fn a_valid_answer_is_read() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with(
                "example.test/oembed*",
                json!({
                    "title": "A video",
                    "author_name": "Acme",
                    "thumbnail_url": "https://cdn.example/t.jpg",
                    "duration": 61.6
                }),
            );
            let found = fetch("https://example.test/oembed", "https://example.test/v".to_owned())
                .await
                .unwrap();
            assert_eq!(found.title.as_deref(), Some("A video"));
            assert_eq!(found.author.as_deref(), Some("Acme"));
            assert_eq!(found.thumbnail.as_deref(), Some("https://cdn.example/t.jpg"));
            assert_eq!(found.duration, Some(62));
            assert_eq!(found.url.as_deref(), Some("https://example.test/v"));
        });
    }

    #[test]
    fn a_failed_or_odd_answer_is_empty() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("example.test/500*", response().status(500))
                .with("example.test/text*", "not json")
                .with(
                    "example.test/thumbnail*",
                    json!({ "thumbnail_url": "http://insecure.example/t.jpg", "duration": -1 }),
                )
                .with("example.test/down*", client::failed_connection());
            for endpoint in ["500", "text", "thumbnail", "down"] {
                let found = fetch(
                    &format!("https://example.test/{endpoint}"),
                    format!("https://example.test/{endpoint}"),
                )
                .await
                .unwrap();
                assert_eq!(found.thumbnail, None, "{endpoint}");
                assert_eq!(found.duration, None, "{endpoint}");
            }
        });
    }

    #[test]
    fn durations_are_rounded_and_bounded() {
        assert_eq!(seconds(0.0), Some(0));
        assert_eq!(seconds(1.5), Some(2));
        assert_eq!(seconds(f64::NAN), None);
        assert_eq!(seconds(-1.0), None);
        assert_eq!(seconds(f64::from(u32::MAX)), None);
    }
}
