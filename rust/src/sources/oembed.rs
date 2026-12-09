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
