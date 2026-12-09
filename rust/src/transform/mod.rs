//! Transformers make image variants. Register one with
//! [`CabinetServiceProvider::transformer`](crate::CabinetServiceProvider::transformer).
//!
//! There are two ways to make a variant, and a transformer may do either:
//!
//! - **In the app**: [`Native`] resizes the image in your binary and stores the result next to
//!   the original. It runs on the first request for the variant, or in advance with
//!   `cabinet:variants`.
//! - **By URL**: [`Imgproxy`] and [`Cloudflare`] build a URL that a service resizes on request.
//!   Nothing is stored.
//!
//! Without a transformer, a variant's URL is the original's.

mod cloudflare;
mod imgproxy;
#[cfg(feature = "native")]
mod native;

use std::fmt::Debug;

pub use cloudflare::Cloudflare;
pub use imgproxy::Imgproxy;
#[cfg(feature = "native")]
pub use native::Native;

use crate::{Format, Spec};

/// A variant that a transformer made in the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The image.
    pub bytes: Vec<u8>,
    /// Its format.
    pub format: Format,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
}

/// What a transformer knows about the original image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Original<'a> {
    /// A URL that the transformer's service can fetch: a temporary URL to the stored file, or an
    /// external thumbnail.
    pub url: &'a str,
    /// The original's format, if it's one of the variant formats.
    pub format: Option<Format>,
}

/// Makes image variants: by URL, in the app, or both.
pub trait Transformer: Debug + Send + Sync + 'static {
    /// The URL of the variant `spec` of `original`, made by a service. `None` means this
    /// transformer makes variants in the app with [`make`](Self::make) instead.
    fn url(&self, original: Original<'_>, spec: &Spec) -> Option<String> {
        let _ = (original, spec);
        None
    }

    /// Makes the variant `spec` of the image `bytes` in the app. `Ok(None)` means it can't, such
    /// as for an SVG; then the variant's URL is the original's.
    fn make(&self, bytes: &[u8], spec: &Spec) -> laravel::Result<Option<Made>> {
        let _ = (bytes, spec);
        Ok(None)
    }

    /// Whether this transformer makes variants in the app.
    fn makes_files(&self) -> bool {
        false
    }
}

/// The box an image of `width` × `height` gets with `spec`: its size before cropping, and its
/// size after. `contain`, `width`, and `height` never enlarge an image; `cover` and `fill` do, to
/// fill their box.
#[cfg_attr(
    not(any(feature = "native", test)),
    expect(dead_code, reason = "the native transformer and the conformance tables use it")
)]
pub(crate) fn target_size(width: u32, height: u32, spec: &Spec) -> ((u32, u32), (u32, u32)) {
    use crate::Fit;

    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let size = |value: f64| -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "rounded and clamped"
        )]
        let value = value.round().clamp(1.0, f64::from(u32::MAX)) as u32;
        value
    };
    match (spec.width, spec.height) {
        (Some(target), None) if target < width => {
            let scaled = (target, size(h * f64::from(target) / w));
            (scaled, scaled)
        }
        (None, Some(target)) if target < height => {
            let scaled = (size(w * f64::from(target) / h), target);
            (scaled, scaled)
        }
        (_, None) | (None, _) => ((width, height), (width, height)),
        (Some(tw), Some(th)) => match spec.fit {
            Fit::Fill => ((tw, th), (tw, th)),
            Fit::Contain => {
                let scale = (f64::from(tw) / w).min(f64::from(th) / h).min(1.0);
                let scaled = (size(w * scale), size(h * scale));
                (scaled, scaled)
            }
            Fit::Cover => {
                let scale = (f64::from(tw) / w).max(f64::from(th) / h);
                ((size(w * scale), size(h * scale)), (tw, th))
            }
        },
    }
}

/// The stored variant `definition` of the image of `entry`: made now if it isn't yet. `None` when
/// the entry has no bytes, or the transformer can't make the variant, such as for an SVG.
pub(crate) async fn ensure(
    registry: &crate::registry::Registry,
    entry: &mut crate::Entry,
    definition: &crate::variant::VariantDef,
    transformer: &std::sync::Arc<dyn Transformer>,
) -> crate::Result<Option<crate::file::MadeVariant>> {
    let Some(file) = &entry.file else {
        return Ok(None);
    };
    let disk = file.disk()?;
    if let Some(made) = file.variants.get(definition.name)
        && disk.exists(&made.path).await?
    {
        return Ok(Some(made.clone()));
    }
    let bytes = file.bytes(64 * 1024 * 1024).await?;
    let spec = definition.spec;
    let worker = std::sync::Arc::clone(transformer);
    let made = laravel::task::spawn_blocking(move || worker.make(&bytes, &spec))
        .await
        .map_err(laravel::Error::from)??;
    let Some(made) = made else {
        return Ok(None);
    };
    let layout = crate::file::LayoutEntry {
        id: &entry.id,
        folder: &entry.folder,
        name: &entry.name,
        kind: entry.kind,
    };
    let path = registry.layout(
        &crate::tables::root()?,
        &layout,
        &format!("{}.{}", definition.name, made.format.extension()),
    );
    let size = made.bytes.len() as u64;
    disk.put(&path, made.bytes).await?;
    let variant = crate::file::MadeVariant {
        path,
        mime: made.format.mime().to_owned(),
        width: made.width,
        height: made.height,
        size,
    };
    entry.set_variant(definition.name, variant.clone()).await?;
    Ok(Some(variant))
}

#[cfg(test)]
mod tests {
    use super::{Original, Transformer, ensure, target_size};
    use crate::Spec;

    #[derive(Debug)]
    struct Bare;

    impl Transformer for Bare {}

    #[test]
    fn a_transformer_with_only_the_basics() {
        let original = Original {
            url: "https://example.com/a.png",
            format: None,
        };
        assert!(Bare.url(original, &Spec::width(10)).is_none());
        assert_eq!(Bare.make(b"x", &Spec::width(10)).unwrap(), None);
        assert!(!Bare.makes_files());
    }

    #[cfg(feature = "native")]
    #[test]
    fn makes_a_variant_once_and_skips_entries_without_bytes() {
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
            0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
            0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9,
            0xfe, 0x92, 0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];

        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = crate::Folder::parse("variant-test").unwrap();
            let entry = folder.add_bytes("photo.png", PNG).await.unwrap();
            let registry = crate::registry::registry().await.unwrap();
            let transformer = registry.transformer.clone().unwrap();
            let definition = crate::variant::VariantDef {
                name: "thumb",
                spec: Spec::cover(10, 10).format(crate::Format::Webp),
            };

            let mut entry = crate::Entry::find_or_fail(&entry.id).await.unwrap();
            let made = ensure(&registry, &mut entry, &definition, &transformer)
                .await
                .unwrap()
                .unwrap();
            assert!(made.path.ends_with("thumb.webp"), "{}", made.path);
            let again = ensure(&registry, &mut entry, &definition, &transformer)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(again.path, made.path);

            let link = folder.add_url("https://example.com/page").await.unwrap();
            let mut link = crate::Entry::find_or_fail(&link.id).await.unwrap();
            assert!(
                ensure(&registry, &mut link, &definition, &transformer)
                    .await
                    .unwrap()
                    .is_none()
            );
        });
    }

    #[test]
    fn sizes_for_each_fit() {
        assert_eq!(target_size(1000, 500, &Spec::width(200)), ((200, 100), (200, 100)));
        assert_eq!(target_size(1000, 500, &Spec::height(100)), ((200, 100), (200, 100)));
        assert_eq!(
            target_size(1000, 500, &Spec::contain(300, 300)),
            ((300, 150), (300, 150))
        );
        assert_eq!(target_size(1000, 500, &Spec::cover(300, 300)), ((600, 300), (300, 300)));
        assert_eq!(target_size(1000, 500, &Spec::fill(300, 300)), ((300, 300), (300, 300)));
        assert_eq!(target_size(1000, 500, &Spec::original()), ((1000, 500), (1000, 500)));
        assert_eq!(target_size(100, 50, &Spec::contain(300, 300)), ((100, 50), (100, 50)));
        assert_eq!(target_size(100, 50, &Spec::width(300)), ((100, 50), (100, 50)));
    }
}
