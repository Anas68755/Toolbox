//! Media tools: color conversion, palette harmonies, QR generation and image
//! processing — same formulas, formats and file naming as the original.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::Serialize;

// ─── Color math ──────────────────────────────────────────────────────────────

pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

/// `hex_to_rgb`: 3-digit hex is expanded, everything else needs 6 digits.
pub fn hex_to_rgb(hex: &str) -> Result<(u8, u8, u8), String> {
    let h = hex.trim().trim_start_matches('#');
    let h = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        h.to_string()
    };
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("bad hex".into());
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| "bad hex".to_string());
    Ok((byte(0)?, byte(2)?, byte(4)?))
}

pub fn rgb_to_hex(r: f64, g: f64, b: f64) -> String {
    format!("#{:02X}{:02X}{:02X}", clamp(r, 0.0, 255.0) as i32, clamp(g, 0.0, 255.0) as i32, clamp(b, 0.0, 255.0) as i32)
}

/// H, S, L in 0..360 / 0..100 / 0..100, rounded to 0.1 like the original.
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, (l * 100.0 * 10.0).round() / 10.0);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (
        (h * 60.0 * 10.0).round() / 10.0,
        (s * 100.0 * 10.0).round() / 10.0,
        (l * 100.0 * 10.0).round() / 10.0,
    )
}

pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0);
    let (s, l) = (clamp(s, 0.0, 100.0) / 100.0, clamp(l, 0.0, 100.0) / 100.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let seg = (h / 60.0) as usize;
    let rgb = [(c, x, 0.0), (x, c, 0.0), (0.0, c, x), (0.0, x, c), (x, 0.0, c), (c, 0.0, x)]
        .get(seg % 6)
        .copied()
        .unwrap_or((0.0, 0.0, 0.0));
    let to_byte = |v: f64| ((v + m) * 255.0).round() as u8;
    (to_byte(rgb.0), to_byte(rgb.1), to_byte(rgb.2))
}

/// Everything the Color Converter shows for one RGB color.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ColorInfo {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub info: String,
}

fn color_info(r: u8, g: u8, b: u8) -> ColorInfo {
    let hex = rgb_to_hex(r as f64, g as f64, b as f64);
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let lum = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) / 255.0;
    let info = format!(
        "rgba({r},{g},{b},1)   \u{b7}   luminance {lum:.2}   \u{b7}   contrast-safe text: {}   \u{b7}   CMYK-ish {},{},{}",
        if lum > 0.55 { "black" } else { "white" },
        100 - (r as f64 / 2.55) as i32,
        100 - (g as f64 / 2.55) as i32,
        100 - (b as f64 / 2.55) as i32,
    );
    ColorInfo {
        hex,
        rgb: format!("{r}, {g}, {b}"),
        hsl: format!("{h}, {s}%, {l}%"),
        info,
    }
}

/// Convert from one of the three input fields ("hex" / "rgb" / "hsl").
pub fn color_convert(format: &str, value: &str) -> Result<ColorInfo, String> {
    let (r, g, b) = match format {
        "hex" => hex_to_rgb(value)?,
        "rgb" => {
            let parts: Vec<i64> = value
                .split(|c: char| !c.is_ascii_digit())
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse().ok())
                .take(3)
                .collect();
            if parts.len() != 3 {
                return Err("bad rgb".into());
            }
            (parts[0] as u8, parts[1] as u8, parts[2] as u8)
        }
        "hsl" => {
            let parts: Vec<f64> = value
                .split(|c: char| !(c.is_ascii_digit() || c == '.'))
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse().ok())
                .take(3)
                .collect();
            if parts.len() != 3 {
                return Err("bad hsl".into());
            }
            hsl_to_rgb(parts[0], parts[1], parts[2])
        }
        other => return Err(format!("unknown format: {other}")),
    };
    Ok(color_info(r, g, b))
}

pub const PALETTE_SCHEMES: [&str; 6] = [
    "Complementary", "Analogous", "Triadic", "Tetradic", "Monochromatic", "Shades",
];

/// The harmony colors of one scheme, in the original's order.
pub fn palette_generate(base_hex: &str, scheme: &str) -> Result<Vec<String>, String> {
    let (r, g, b) = hex_to_rgb(base_hex)?;
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let specs: Vec<(f64, f64, f64)> = match scheme {
        "Complementary" => vec![(h, s, l), (h + 180.0, s, l), (h, s * 0.6, l * 1.2), (h + 180.0, s * 0.6, l * 0.8)],
        "Analogous" => vec![(h - 60.0, s, l), (h - 30.0, s, l), (h, s, l), (h + 30.0, s, l), (h + 60.0, s, l)],
        "Triadic" => vec![(h, s, l), (h + 120.0, s, l), (h + 240.0, s, l)],
        "Tetradic" => vec![(h, s, l), (h + 90.0, s, l), (h + 180.0, s, l), (h + 270.0, s, l)],
        "Monochromatic" => [20.0, 35.0, 50.0, 65.0, 80.0].iter().map(|x| (h, s, *x)).collect(),
        "Shades" => [10.0, 25.0, 40.0, 55.0, 70.0, 85.0].iter().map(|x| (h, s, *x)).collect(),
        other => return Err(format!("unknown scheme: {other}")),
    };
    Ok(specs
        .iter()
        .map(|(hh, ss, ll)| rgb_to_hex(
            hsl_to_rgb(*hh, *ss, *ll).0 as f64,
            hsl_to_rgb(*hh, *ss, *ll).1 as f64,
            hsl_to_rgb(*hh, *ss, *ll).2 as f64,
        ))
        .collect())
}

// ─── QR Code ─────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct QrImage {
    pub base64_png: String,
    pub width: u32,
    pub height: u32,
}

/// Generate a QR code (error correction M, 2-module quiet zone like the
/// original) and render it as a PNG at the requested box size.
pub fn qr_generate(data: &str, box_size: u32) -> Result<QrImage, String> {
    let payload = if data.trim().is_empty() { " " } else { data.trim() };
    let box_size = box_size.clamp(1, 20);
    let code = qrcode::QrCode::with_error_correction_level(payload.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    let modules = code.width() as u32;
    let border = 2;
    let size = (modules + border * 2) * box_size;
    let colors = code.to_colors();
    let mut canvas = image::GrayImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let mx = x / box_size;
            let my = y / box_size;
            let dark = mx >= border
                && my >= border
                && mx < modules + border
                && my < modules + border
                && colors[(my - border) as usize * modules as usize + (mx - border) as usize]
                    == qrcode::Color::Dark;
            canvas.put_pixel(x, y, image::Luma([if dark { 0 } else { 255 }]));
        }
    }
    let mut png = Vec::new();
    image::DynamicImage::ImageLuma8(canvas)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(QrImage {
        base64_png: base64::engine::general_purpose::STANDARD.encode(&png),
        width: size,
        height: size,
    })
}

// ─── Image Tools ─────────────────────────────────────────────────────────────

pub const IMAGE_OPS: [&str; 9] = [
    "Resize", "Rotate 90", "Rotate 180", "Grayscale", "Flip horizontal",
    "Flip vertical", "Convert format", "Thumbnail 256", "Auto contrast",
];

pub const IMAGE_FORMATS: [&str; 4] = ["PNG", "JPEG", "WEBP", "BMP"];

fn first_int(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|p| !p.is_empty())
        .and_then(|p| p.parse().ok())
}

/// Process one image like the original: the operation word becomes the output
/// suffix (`photo_resize.png`), JPEG forces RGB, the report carries the size.
pub fn image_process(
    path: &str,
    op: &str,
    width: &str,
    height: &str,
    format: &str,
) -> Result<String, String> {
    let src = Path::new(path);
    if !src.is_file() {
        return Err(format!("not a file: {path}"));
    }
    let img = image::open(src).map_err(|e| format!("cannot open image: {e}"))?;
    let op_word = op.split(' ').next().unwrap_or("op").to_lowercase();
    let img = match op {
        "Resize" => {
            let w = first_int(width).ok_or("bad width")?;
            let h = first_int(height)
                .filter(|h| *h > 0)
                .unwrap_or_else(|| (img.height() as f64 * w as f64 / img.width() as f64) as u32);
            img.resize_exact(w.max(1), h.max(1), image::imageops::FilterType::Lanczos3)
        }
        "Rotate 90" => img.rotate270(), // PIL rotate(-90) = 90° clockwise
        "Rotate 180" => img.rotate180(),
        "Grayscale" => image::imageops::grayscale(&img).into(),
        "Flip horizontal" => img.fliph(),
        "Flip vertical" => img.flipv(),
        "Convert format" => img,
        "Thumbnail 256" => {
            let scale = (256.0 / img.width() as f64).min(256.0 / img.height() as f64);
            if scale < 1.0 {
                img.resize(((img.width() as f64 * scale) as u32).max(1),
                    ((img.height() as f64 * scale) as u32).max(1),
                    image::imageops::FilterType::Lanczos3)
            } else {
                img
            }
        }
        "Auto contrast" => auto_contrast(&img.to_rgb8()).map(image::DynamicImage::ImageRgb8)?,
        other => return Err(format!("unknown operation: {other}")),
    };
    let ext = match format {
        "JPEG" => "jpg",
        "PNG" => "png",
        "WEBP" => "webp",
        "BMP" => "bmp",
        other => return Err(format!("unknown format: {other}")),
    };
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let mut dst: PathBuf = src.to_path_buf();
    dst.set_file_name(format!("{stem}_{op_word}.{ext}"));
    let final_img = if format == "JPEG" { img.to_rgb8().into() } else { img };
    final_img
        .save_with_format(&dst, match format {
            "JPEG" => image::ImageFormat::Jpeg,
            "WEBP" => image::ImageFormat::WebP,
            "BMP" => image::ImageFormat::Bmp,
            _ => image::ImageFormat::Png,
        })
        .map_err(|e| format!("cannot save: {e}"))?;
    let bytes = std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
    Ok(format!(
        "✓ {op}\n source : {}\n output : {}\n size   : {}×{}  \u{b7}  {}",
        src.display(),
        dst.display(),
        final_img.width(),
        final_img.height(),
        crate::util::human_size(bytes as f64),
    ))
}

/// Per-channel histogram stretch (Pillow's `ImageOps.autocontrast`, cutoff 0).
fn auto_contrast(img: &image::RgbImage) -> Result<image::RgbImage, String> {
    let mut mins = [u8::MAX; 3];
    let mut maxs = [u8::MIN; 3];
    for pixel in img.pixels() {
        for (ch, value) in pixel.0.iter().enumerate() {
            mins[ch] = mins[ch].min(*value);
            maxs[ch] = maxs[ch].max(*value);
        }
    }
    let mut out = img.clone();
    for pixel in out.pixels_mut() {
        for (ch, value) in pixel.0.iter_mut().enumerate() {
            let span = maxs[ch] - mins[ch];
            if span > 0 {
                *value = (((*value - mins[ch]) as f64 / span as f64) * 255.0).round() as u8;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_rgb_hsl_round_trip() {
        assert_eq!(hex_to_rgb("#E01B24").unwrap(), (224, 27, 36));
        assert_eq!(hex_to_rgb("E01B24").unwrap(), (224, 27, 36));
        assert_eq!(hex_to_rgb("#abc").unwrap(), (170, 187, 204), "3-digit expanded");
        assert!(hex_to_rgb("#12345").is_err());
        assert!(hex_to_rgb("#GGHHII").is_err());
        assert_eq!(rgb_to_hex(224.0, 27.0, 36.0), "#E01B24");
        assert_eq!(rgb_to_hex(300.0, -5.0, 36.0), "#FF0024", "clamped to 0..255");
        let (h, s, l) = rgb_to_hsl(224, 27, 36);
        assert_eq!((h, s, l), (357.3, 78.5, 49.2), "{h} {s} {l}");
        // hsl_to_rgb of the same triple lands within rounding distance.
        let (r2, g2, b2) = hsl_to_rgb(357.3, 78.5, 49.2);
        assert!((i16::from(r2) - 224).abs() <= 1
            && (i16::from(g2) - 27).abs() <= 1
            && (i16::from(b2) - 36).abs() <= 1);
        assert_eq!(hsl_to_rgb(0.0, 0.0, 50.0), (128, 128, 128), "grey midpoint");
    }

    #[test]
    fn color_convert_matches_the_original_fields() {
        let info = color_convert("hex", "#E01B24").unwrap();
        assert_eq!(info.hex, "#E01B24");
        assert_eq!(info.rgb, "224, 27, 36");
        assert_eq!(info.hsl, "357.3, 78.5%, 49.2%");
        assert!(info.info.contains("rgba(224,27,36,1)"));
        assert!(info.info.contains("contrast-safe text: white"));
        assert!(info.info.contains("CMYK-ish 13,90,86"), "{}", info.info);
        let from_rgb = color_convert("rgb", "224, 27, 36").unwrap();
        assert_eq!(from_rgb, info);
        let from_hsl = color_convert("hsl", "357.3, 78.5%, 49.2%").unwrap();
        assert_eq!(from_hsl.hex, info.hex, "hsl input lands on the same color");
        assert!(color_convert("hex", "nope").is_err());
    }

    #[test]
    fn palette_schemes_match_the_specs() {
        for scheme in PALETTE_SCHEMES {
            let colors = palette_generate("#E01B24", scheme).unwrap();
            let real = match scheme {
                "Complementary" => 4,
                "Analogous" | "Monochromatic" => 5,
                "Triadic" => 3,
                "Tetradic" => 4,
                "Shades" => 6,
                _ => panic!(),
            };
            assert_eq!(colors.len(), real, "{scheme}");
            assert!(colors.iter().all(|c| c.starts_with('#') && c.len() == 7));
        }
        assert_eq!(
            palette_generate("#000000", "Monochromatic").unwrap().len(),
            5
        );
        assert!(palette_generate("nope", "Triadic").is_err());
        assert!(palette_generate("#E01B24", "Nope").is_err());
        // Complementary includes the 180° hue rotation.
        let comp = palette_generate("#FF0000", "Complementary").unwrap();
        assert_eq!(comp[0], "#FF0000");
        assert_eq!(comp[1], "#00FFFF");
    }

    #[test]
    fn qr_generation_produces_a_real_png() {
        let qr = qr_generate("https://example.com", 8).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(&qr.base64_png).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(decoded.width(), qr.width);
        assert_eq!(decoded.height(), qr.height);
        // 25 modules + 2×2 border at box size 8 → 232 px.
        assert_eq!(qr.width, 232, "v1 qr has 21 modules; payload needs v2 (25)");
        assert!(qr_generate("", 8).is_ok(), "empty text becomes a space");
        assert!(qr_generate("x", 0).is_ok(), "box size clamped");
        assert!(qr_generate("https://example.com", 4).unwrap().width
            < qr.width, "bigger box size → bigger png");
    }

    #[test]
    fn image_ops_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("photo.png");
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(100, 60, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 77])
        }))
        .save_with_format(&src, image::ImageFormat::Png)
        .unwrap();

        let resize = image_process(src.to_str().unwrap(), "Resize", "50", "0 (auto)", "PNG").unwrap();
        assert!(resize.contains("photo_resize.png"), "{resize}");
        assert!(resize.contains("50×30"), "auto height keeps the ratio: {resize}");

        let gray = image_process(src.to_str().unwrap(), "Grayscale", "", "", "PNG").unwrap();
        assert!(gray.contains("100×60"));
        let gray_img = image::open(dir.path().join("photo_grayscale.png")).unwrap();
        assert_eq!(gray_img.color(), image::ColorType::L8);

        let rot = image_process(src.to_str().unwrap(), "Rotate 90", "", "", "PNG").unwrap();
        assert!(rot.contains("60×100"), "90° clockwise swaps the sides: {rot}");

        let flip = image_process(src.to_str().unwrap(), "Flip horizontal", "", "", "PNG").unwrap();
        assert!(flip.contains("photo_flip.png"));

        let jpeg = image_process(src.to_str().unwrap(), "Convert format", "", "", "JPEG").unwrap();
        assert!(jpeg.contains("photo_convert.jpg"), "{jpeg}");

        let thumb = image_process(src.to_str().unwrap(), "Thumbnail 256", "", "", "PNG").unwrap();
        assert!(thumb.contains("100×60"), "thumbnail never upscales: {thumb}");

        let bmp = image_process(src.to_str().unwrap(), "Convert format", "", "", "BMP").unwrap();
        assert!(bmp.contains("photo_convert.bmp"));
        assert!(bmp.contains("\u{b7}"), "report carries the file size");

        assert!(image_process("/no/such/file.png", "Grayscale", "", "", "PNG").is_err());
        assert!(image_process(src.to_str().unwrap(), "Nope", "", "", "PNG").is_err());
    }

    #[test]
    fn auto_contrast_stretches_the_histogram() {
        let mut img = image::RgbImage::new(4, 1);
        for (x, px) in img.pixels_mut().enumerate() {
            *px = image::Rgb([(10 + x * 10) as u8, 5, 200]);
        }
        let out = auto_contrast(&img).unwrap();
        let channel: Vec<u8> = out.pixels().map(|p| p.0[0]).collect();
        // Inputs 10, 20, 30, 40 over the span 30 stretch to 0 … 255.
        assert_eq!(channel, vec![0, 85, 170, 255]);
    }
}
