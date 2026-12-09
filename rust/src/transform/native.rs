use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};

use super::{Made, Transformer, target_size};
use crate::{Fit, Format, Spec};

/// Variants made in your binary with the [`image`](https://docs.rs/image) crate, and stored next
/// to the original. Pure Rust, so it works in WebAssembly too.
///
/// It reads PNG, JPEG, WebP, and GIF, and writes PNG, JPEG, and WebP (lossless). AVIF falls back to
/// WebP. Images larger than `max_pixels` (40 megapixels by default) aren't resized.
#[derive(Debug, Clone, Copy)]
pub struct Native {
    max_pixels: u64,
}

impl Native {
    /// The native transformer, with the default limit.
    pub fn new() -> Self {
        Self { max_pixels: 40_000_000 }
    }

    /// Doesn't resize images of more than `pixels`.
    #[must_use]
    pub fn max_pixels(mut self, pixels: u64) -> Self {
        self.max_pixels = pixels;
        self
    }
}

impl Default for Native {
    fn default() -> Self {
        Self::new()
    }
}

impl Transformer for Native {
    fn make(&self, bytes: &[u8], spec: &Spec) -> laravel::Result<Option<Made>> {
        let Ok(format) = image::guess_format(bytes) else {
            return Ok(None);
        };
        let original = match format {
            ImageFormat::Png | ImageFormat::Gif => Format::Png,
            ImageFormat::Jpeg => Format::Jpeg,
            ImageFormat::WebP => Format::Webp,
            _ => return Ok(None),
        };
        let reader = image::ImageReader::with_format(Cursor::new(bytes), format);
        let Ok((width, height)) = reader.into_dimensions() else {
            return Ok(None);
        };
        if u64::from(width) * u64::from(height) > self.max_pixels {
            return Ok(None);
        }
        let Ok(image) = image::load_from_memory_with_format(bytes, format) else {
            return Ok(None);
        };

        let (scaled, cropped) = target_size(width, height, spec);
        // A fast shrink to twice the size first, then the fine filter: much faster for large photos,
        // and the same to the eye...
        let image = if width > scaled.0.saturating_mul(2) && height > scaled.1.saturating_mul(2) {
            image.thumbnail_exact(scaled.0 * 2, scaled.1 * 2)
        } else {
            image
        };
        let mut resized = image.resize_exact(scaled.0, scaled.1, FilterType::Lanczos3);
        if spec.fit == Fit::Cover && scaled != cropped {
            let x = (scaled.0 - cropped.0) / 2;
            let y = (scaled.1 - cropped.1) / 2;
            resized = resized.crop_imm(x, y, cropped.0, cropped.1);
        }

        let output = match spec.output_format(Some(original)) {
            Format::Avif => Format::Webp,
            other => other,
        };
        let bytes = encode(&resized, output, spec.quality)?;
        Ok(Some(Made {
            bytes,
            format: output,
            width: resized.width(),
            height: resized.height(),
        }))
    }

    fn makes_files(&self) -> bool {
        true
    }
}

fn encode(image: &DynamicImage, format: Format, quality: Option<u8>) -> laravel::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        Format::Jpeg => {
            let encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality.unwrap_or(82).clamp(1, 100));
            image
                .to_rgb8()
                .write_with_encoder(encoder)
                .map_err(laravel::Error::from)?;
        }
        Format::Png => {
            image
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(laravel::Error::from)?;
        }
        Format::Webp | Format::Avif => {
            image
                .to_rgba8()
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::WebP)
                .map_err(laravel::Error::from)?;
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_fn(width, height, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn covers_and_converts() {
        let made = Native::new()
            .make(&png(400, 200), &Spec::cover(100, 100).format(Format::Webp))
            .unwrap()
            .unwrap();
        assert_eq!((made.width, made.height), (100, 100));
        assert_eq!(made.format, Format::Webp);
        assert_eq!(image::guess_format(&made.bytes).unwrap(), ImageFormat::WebP);
    }

    #[test]
    fn contains_as_jpeg() {
        let made = Native::new()
            .make(
                &png(400, 200),
                &Spec::contain(100, 100).format(Format::Jpeg).quality(60),
            )
            .unwrap()
            .unwrap();
        assert_eq!((made.width, made.height), (100, 50));
        assert_eq!(image::guess_format(&made.bytes).unwrap(), ImageFormat::Jpeg);
    }

    #[test]
    fn skips_what_it_cannot_read_or_is_too_large() {
        assert_eq!(Native::new().make(b"not an image", &Spec::width(10)).unwrap(), None);
        let mut broken = png(20, 20);
        broken.truncate(40);
        assert_eq!(Native::new().make(&broken, &Spec::width(10)).unwrap(), None);
        assert_eq!(
            Native::new()
                .max_pixels(100)
                .make(&png(20, 20), &Spec::width(10))
                .unwrap(),
            None
        );
        // A format that it doesn't read, and a header without an image.
        let mut bitmap = b"BM".to_vec();
        bitmap.extend_from_slice(&[0; 50]);
        assert_eq!(Native::new().make(&bitmap, &Spec::width(10)).unwrap(), None);
        let mut header = png(20, 20);
        header.truncate(33);
        assert_eq!(Native::new().make(&header, &Spec::width(10)).unwrap(), None);
    }

    #[test]
    fn the_default_reads_avif_as_webp() {
        let made = Native::default()
            .make(&png(20, 10), &Spec::width(10).format(Format::Avif))
            .unwrap()
            .unwrap();
        assert_eq!(made.format, Format::Webp);
        assert_eq!((made.width, made.height), (10, 5));
        assert_eq!(Native::new().max_pixels(1_000_000).max_pixels, 1_000_000);
        assert!(Native::new().makes_files());
    }
}
