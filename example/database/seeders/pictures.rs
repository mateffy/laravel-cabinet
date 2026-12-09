//! Pictures and PDFs for the demo, drawn in code, so the repository has no binary files.

use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};

/// The hue of a `#rrggbb` color, in degrees.
pub(super) fn hue_of(color: &str) -> f32 {
    let channel = |range: std::ops::Range<usize>| {
        f32::from(u8::from_str_radix(color.get(range).unwrap_or("80"), 16).unwrap_or(128)) / 255.0
    };
    let (r, g, b) = (channel(1..3), channel(3..5), channel(5..7));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if (max - min).abs() < f32::EPSILON {
        return 0.0;
    }
    let hue = if (max - r).abs() < f32::EPSILON {
        60.0 * ((g - b) / (max - min)).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        60.0 * ((b - r) / (max - min) + 2.0)
    } else {
        60.0 * ((r - g) / (max - min) + 4.0)
    };
    hue.rem_euclid(360.0)
}

/// A square logo: a colored field with a shape that depends on `index`.
pub(super) fn logo(hue: f32, index: usize) -> Vec<u8> {
    let size = 256u32;
    let field = hsl(hue, 0.85, 0.72);
    let ink = Rgb([20, 18, 31]);
    let image = RgbImage::from_fn(size, size, |x, y| {
        let (fx, fy) = (x as f32 - 128.0, y as f32 - 128.0);
        let border = x < 10 || y < 10 || x >= size - 10 || y >= size - 10;
        let inside = match index % 3 {
            0 => fx.hypot(fy) < 70.0,
            1 => fx.abs() + fy.abs() < 90.0,
            _ => fx.abs() < 62.0 && fy.abs() < 62.0,
        };
        if border || inside { ink } else { field }
    });
    encode(&image, ImageFormat::Png)
}

/// A landscape photo: a sky gradient, hills, and a sun, in the colors around `hue`.
pub(super) fn landscape(hue: f32, seed: usize) -> Vec<u8> {
    let (width, height) = (960u32, 640u32);
    let seed = seed as f32;
    let image = RgbImage::from_fn(width, height, |x, y| {
        let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
        let hills = 0.62 + 0.08 * (fx * 6.0 + seed).sin() + 0.04 * (fx * 17.0 + seed * 2.0).sin();
        let far = 0.52 + 0.06 * (fx * 4.0 + seed * 3.0).cos();
        let sun = ((fx - 0.25 - seed * 0.07 % 0.5).powi(2) + (fy - 0.28).powi(2)).sqrt() < 0.08;
        if fy > hills {
            hsl(hue + 120.0, 0.35, 0.28 + 0.1 * (1.0 - fy))
        } else if fy > far {
            hsl(hue + 90.0, 0.3, 0.45)
        } else if sun {
            hsl(45.0, 1.0, 0.75)
        } else {
            hsl(hue, 0.7, 0.88 - 0.35 * fy)
        }
    });
    encode(&image, ImageFormat::Jpeg)
}

/// A one-page PDF with `title` on it.
pub(super) fn pdf(title: &str) -> Vec<u8> {
    let text: String = title.chars().filter(|c| c.is_ascii() && !"()\\".contains(*c)).collect();
    let content =
        format!("BT /F1 28 Tf 72 720 Td ({text}) Tj ET\nBT /F1 12 Tf 72 690 Td (Made by the cabinet demo.) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn encode(image: &RgbImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .expect("encoding an image in memory doesn't fail");
    bytes
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> Rgb<u8> {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let (r, g, b) = match hue as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |value: f32| ((value + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb([channel(r), channel(g), channel(b)])
}
