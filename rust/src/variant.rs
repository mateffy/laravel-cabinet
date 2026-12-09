use std::fmt::Debug;
use std::hash::Hash;

use serde::{Deserialize, Serialize};

/// The image variants of an app: a fieldless enum, defined once and registered with
/// [`CabinetServiceProvider::variants`](crate::CabinetServiceProvider::variants).
///
/// Derive it, and give each variant its size, fit, format, and quality:
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Variants)]
/// pub enum Variant {
///     #[variant(cover(320, 320), format = Webp)]
///     Thumb,
///     #[variant(contain(1200, 1200), format = Webp, quality = 80)]
///     Card,
///     #[variant(width(1920))]
///     Large,
/// }
/// ```
///
/// The variant's name in URLs and in the database is its name in snake case, such as `thumb`.
pub trait Variants: Copy + Eq + Hash + Debug + Send + Sync + 'static {
    /// Every variant, in declaration order.
    fn all() -> &'static [Self];

    /// The name in URLs, in JSON, and in the database, such as `thumb`.
    fn name(self) -> &'static str;

    /// How to make this variant.
    fn spec(self) -> Spec;

    /// The variant with this name.
    fn from_name(name: &str) -> Option<Self> {
        Self::all().iter().copied().find(|variant| variant.name() == name)
    }
}

/// An app without image variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoVariants {}

impl Variants for NoVariants {
    fn all() -> &'static [Self] {
        &[]
    }

    fn name(self) -> &'static str {
        match self {}
    }

    fn spec(self) -> Spec {
        match self {}
    }
}

/// How to make a variant, independent of the transformer that makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Spec {
    /// The width in pixels. With no height, the height follows the aspect ratio.
    pub width: Option<u32>,
    /// The height in pixels. With no width, the width follows the aspect ratio.
    pub height: Option<u32>,
    /// How the image fits the box of `width` × `height`.
    pub fit: Fit,
    /// The format. `None` keeps the original's format.
    pub format: Option<Format>,
    /// The quality of lossy formats, from 1 to 100.
    pub quality: Option<u8>,
}

impl Spec {
    /// A spec that keeps the original's size and format.
    pub const fn original() -> Self {
        Self {
            width: None,
            height: None,
            fit: Fit::Contain,
            format: None,
            quality: None,
        }
    }

    /// Fills `width` × `height` exactly, and crops what is outside.
    pub const fn cover(width: u32, height: u32) -> Self {
        Self::sized(Some(width), Some(height), Fit::Cover)
    }

    /// Fits inside `width` × `height`, and keeps the aspect ratio.
    pub const fn contain(width: u32, height: u32) -> Self {
        Self::sized(Some(width), Some(height), Fit::Contain)
    }

    /// Stretches to `width` × `height`.
    pub const fn fill(width: u32, height: u32) -> Self {
        Self::sized(Some(width), Some(height), Fit::Fill)
    }

    /// `width` wide, and as high as the aspect ratio gives.
    pub const fn width(width: u32) -> Self {
        Self::sized(Some(width), None, Fit::Contain)
    }

    /// `height` high, and as wide as the aspect ratio gives.
    pub const fn height(height: u32) -> Self {
        Self::sized(None, Some(height), Fit::Contain)
    }

    const fn sized(width: Option<u32>, height: Option<u32>, fit: Fit) -> Self {
        Self {
            width,
            height,
            fit,
            format: None,
            quality: None,
        }
    }

    /// The same spec in `format`.
    #[must_use]
    pub const fn format(mut self, format: Format) -> Self {
        self.format = Some(format);
        self
    }

    /// The same spec with `quality`, from 1 to 100.
    #[must_use]
    pub const fn quality(mut self, quality: u8) -> Self {
        self.quality = Some(quality);
        self
    }

    /// The format of the variant of an original in `original`.
    pub fn output_format(&self, original: Option<Format>) -> Format {
        self.format.or(original).unwrap_or(Format::Png)
    }
}

/// How an image fits the box of a [`Spec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fits inside the box, and keeps the aspect ratio.
    Contain,
    /// Fills the box, and crops what is outside.
    Cover,
    /// Stretches to the box.
    Fill,
}

/// An image format of a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// WebP.
    Webp,
    /// JPEG.
    Jpeg,
    /// PNG.
    Png,
    /// AVIF. URL transformers make it; the native transformer falls back to WebP.
    Avif,
}

impl Format {
    /// The file extension, such as `webp`.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Avif => "avif",
        }
    }

    /// The MIME type, such as `image/webp`.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Avif => "image/avif",
        }
    }

    /// The format of an image with this MIME type.
    pub fn of_mime(mime: &str) -> Option<Self> {
        match mime.split(';').next().unwrap_or(mime).trim() {
            "image/webp" => Some(Self::Webp),
            "image/jpeg" | "image/jpg" => Some(Self::Jpeg),
            "image/png" => Some(Self::Png),
            "image/avif" => Some(Self::Avif),
            _ => None,
        }
    }
}

/// A registered variant, without its type: the HTTP API and transformers use names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VariantDef {
    pub(crate) name: &'static str,
    pub(crate) spec: Spec,
}

pub(crate) fn definitions<V: Variants>() -> Vec<VariantDef> {
    V::all()
        .iter()
        .map(|variant| VariantDef {
            name: variant.name(),
            spec: variant.spec(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_can_have_no_variants() {
        assert_eq!(NoVariants::all().len(), 0);
        assert!(NoVariants::from_name("thumb").is_none());
        assert_eq!(definitions::<NoVariants>().len(), 0);
    }

    #[test]
    fn formats_name_themselves() {
        for (format, extension, mime) in [
            (Format::Webp, "webp", "image/webp"),
            (Format::Jpeg, "jpg", "image/jpeg"),
            (Format::Png, "png", "image/png"),
            (Format::Avif, "avif", "image/avif"),
        ] {
            assert_eq!(format.extension(), extension);
            assert_eq!(format.mime(), mime);
            assert_eq!(Format::of_mime(mime), Some(format));
        }
        assert_eq!(Format::of_mime("IMAGE/PNG"), None);
        assert_eq!(Format::of_mime("image/jpg"), Some(Format::Jpeg));
        assert_eq!(Format::of_mime("text/plain; charset=utf-8"), None);
    }
}
