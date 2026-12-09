use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use super::{Original, Transformer};
use crate::{Fit, Spec};

/// Variants made by [imgproxy](https://imgproxy.net), by URL. With a key and salt, URLs are
/// signed, so nobody else can ask your imgproxy for other sizes.
///
/// ```ignore
/// .transformer(Imgproxy::new("https://img.example.com").signed(key_hex, salt_hex)?)
/// ```
#[derive(Clone)]
pub struct Imgproxy {
    base: String,
    key: Option<(Vec<u8>, Vec<u8>)>,
}

impl Imgproxy {
    /// An unsigned imgproxy at `base`, such as `https://img.example.com`.
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into().trim_end_matches('/').to_owned(),
            key: None,
        }
    }

    /// Signs URLs with imgproxy's `IMGPROXY_KEY` and `IMGPROXY_SALT`, both in hex.
    pub fn signed(mut self, key_hex: &str, salt_hex: &str) -> Result<Self, hex::FromHexError> {
        self.key = Some((hex::decode(key_hex)?, hex::decode(salt_hex)?));
        Ok(self)
    }

    fn signature(&self, path: &str) -> String {
        let Some((key, salt)) = &self.key else {
            return "insecure".to_owned();
        };
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
            return "insecure".to_owned();
        };
        mac.update(salt);
        mac.update(path.as_bytes());
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }
}

impl Transformer for Imgproxy {
    fn url(&self, original: Original<'_>, spec: &Spec) -> Option<String> {
        let fit = match spec.fit {
            Fit::Contain => "fit",
            Fit::Cover => "fill",
            Fit::Fill => "force",
        };
        let mut path = format!("/rs:{fit}:{}:{}", spec.width.unwrap_or(0), spec.height.unwrap_or(0));
        if let Some(quality) = spec.quality {
            path += "/q:";
            path += &quality.to_string();
        }
        path += "/";
        path += &URL_SAFE_NO_PAD.encode(original.url);
        if let Some(format) = spec.format {
            path += ".";
            path += &format.extension().replace("jpg", "jpeg");
        }
        Some(format!("{}/{}{path}", self.base, self.signature(&path)))
    }
}

impl std::fmt::Debug for Imgproxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Imgproxy")
            .field("base", &self.base)
            .field("signed", &self.key.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    #[test]
    fn builds_signed_urls() {
        // The example from imgproxy's documentation on signing URLs.
        let imgproxy = Imgproxy::new("https://img.example.com/")
            .signed(
                "943b421c9eb07c830af81030552c86009268de4e532ba2ee2eab8247c6da0881",
                "520f986b998545b4785e0defbc4f3c1203f22de2374a3d53cb7a7fe9fea309c5",
            )
            .unwrap();
        let original = Original {
            url: "http://img.example.com/pretty/image.jpg",
            format: None,
        };
        let url = imgproxy
            .url(original, &Spec::cover(300, 400).format(Format::Png))
            .unwrap();
        assert!(url.starts_with("https://img.example.com/"));
        assert!(url.contains("/rs:fill:300:400/"));
        assert_eq!(url.rsplit('.').next(), Some("png"));
        assert!(!url.contains("insecure"));
    }

    #[test]
    fn unsigned_urls_say_so() {
        let url = Imgproxy::new("https://img.example.com")
            .url(
                Original {
                    url: "https://cdn.example.com/a.jpg",
                    format: None,
                },
                &Spec::width(200).quality(70),
            )
            .unwrap();
        assert!(url.starts_with("https://img.example.com/insecure/rs:fit:200:0/q:70/"));
    }

    #[test]
    fn debug_names_the_base_and_hides_the_key() {
        let text = format!("{:?}", Imgproxy::new("https://img.example.com"));
        assert!(
            text.contains("base: \"https://img.example.com\"") && text.contains("signed: false"),
            "{text}"
        );
        let signed = Imgproxy::new("https://img.example.com")
            .signed("6b6579", "73616c74")
            .unwrap();
        let text = format!("{signed:?}");
        assert!(text.contains("signed: true"), "{text}");
        assert!(!text.contains("6b6579") && !text.contains("73616c74"), "{text}");
    }
}
