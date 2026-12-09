use super::{Original, Transformer};
use crate::{Fit, Format, Spec};

/// Variants made by [Cloudflare Images](https://developers.cloudflare.com/images/transform-images/),
/// by URL: `https://your-zone/cdn-cgi/image/width=320,fit=cover/<original>`.
///
/// The zone must have transformations turned on, and the original must be fetchable by Cloudflare:
/// a public disk, or temporary URLs.
#[derive(Debug, Clone)]
pub struct Cloudflare {
    zone: String,
}

impl Cloudflare {
    /// Transformations on `zone`, such as `https://example.com`.
    pub fn new(zone: impl Into<String>) -> Self {
        Self {
            zone: zone.into().trim_end_matches('/').to_owned(),
        }
    }
}

impl Transformer for Cloudflare {
    fn url(&self, original: Original<'_>, spec: &Spec) -> Option<String> {
        let mut options = Vec::new();
        if let Some(width) = spec.width {
            options.push(format!("width={width}"));
        }
        if let Some(height) = spec.height {
            options.push(format!("height={height}"));
        }
        options.push(
            match spec.fit {
                Fit::Contain => "fit=scale-down",
                Fit::Cover => "fit=cover",
                Fit::Fill => "fit=pad",
            }
            .to_owned(),
        );
        if let Some(format) = spec.format {
            let name = match format {
                Format::Webp => "webp",
                Format::Jpeg => "jpeg",
                Format::Png => "png",
                Format::Avif => "avif",
            };
            options.push(format!("format={name}"));
        }
        if let Some(quality) = spec.quality {
            options.push(format!("quality={quality}"));
        }
        Some(format!(
            "{}/cdn-cgi/image/{}/{}",
            self.zone,
            options.join(","),
            original.url
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls() {
        let url = Cloudflare::new("https://example.com/").url(
            Original {
                url: "https://example.com/storage/a.jpg",
                format: None,
            },
            &Spec::cover(320, 320).format(Format::Webp).quality(80),
        );
        assert_eq!(
            url.as_deref(),
            Some(
                "https://example.com/cdn-cgi/image/width=320,height=320,fit=cover,format=webp,quality=80/https://example.com/storage/a.jpg"
            )
        );
    }

    #[test]
    fn builds_widths_formats_and_padding() {
        let original = Original {
            url: "https://example.com/a.png",
            format: None,
        };
        let url = Cloudflare::new("https://example.com").url(original, &Spec::width(200).format(Format::Png));
        assert_eq!(
            url.as_deref(),
            Some("https://example.com/cdn-cgi/image/width=200,fit=scale-down,format=png/https://example.com/a.png")
        );
        let url = Cloudflare::new("https://example.com").url(original, &Spec::fill(10, 10).format(Format::Avif));
        assert_eq!(
            url.as_deref(),
            Some("https://example.com/cdn-cgi/image/width=10,height=10,fit=pad,format=avif/https://example.com/a.png")
        );
    }
}
