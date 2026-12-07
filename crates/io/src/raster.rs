//! Importing and exporting flat raster images.

use crate::IoError;
use image::{DynamicImage, ImageFormat, RgbaImage};
use sable_core::pixmap::Pixmap;
use sable_core::prelude::*;
use std::path::Path;

/// Formats that can be opened.
pub const READ_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "sable",
];

/// Formats that can be written.
pub const WRITE_EXTENSIONS: &[&str] =
    &["png", "jpg", "jpeg", "bmp", "tif", "tiff", "webp", "sable"];

/// What to write, chosen by file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    /// Quality is 1..=100.
    Jpeg(u8),
    Bmp,
    Tiff,
    WebP,
}

impl ExportFormat {
    /// Picks a format from a path's extension. JPEG defaults to quality 90.
    pub fn from_path(path: &Path) -> Option<ExportFormat> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "png" => ExportFormat::Png,
            "jpg" | "jpeg" => ExportFormat::Jpeg(90),
            "bmp" => ExportFormat::Bmp,
            "tif" | "tiff" => ExportFormat::Tiff,
            "webp" => ExportFormat::WebP,
            _ => return None,
        })
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Png => "png",
            ExportFormat::Jpeg(_) => "jpg",
            ExportFormat::Bmp => "bmp",
            ExportFormat::Tiff => "tif",
            ExportFormat::WebP => "webp",
        }
    }

    /// Whether the format can store an alpha channel. Exports to a format that
    /// cannot must composite over a matte colour first, or transparent areas
    /// turn black.
    pub fn supports_alpha(self) -> bool {
        !matches!(self, ExportFormat::Jpeg(_))
    }
}

/// Decodes bytes into a pixmap.
pub fn decode(bytes: &[u8]) -> Result<Pixmap, IoError> {
    // Refuse oversized files from the header, before any pixel buffer exists.
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(sable_core::pixmap::MAX_SIDE);
    limits.max_image_height = Some(sable_core::pixmap::MAX_SIDE);
    limits.max_alloc = Some(sable_core::pixmap::MAX_PIXELS * 8);
    reader.limits(limits);
    let img = reader.decode()?;
    dynamic_to_pixmap(img)
}

/// Writes each region as its own image into `dir`, named after the region.
///
/// Returns the files written. Names are made safe for any file system, and a
/// repeated name gets a number so nothing overwrites anything.
pub fn export_regions(
    doc: &Document,
    regions: &[sable_core::regions::Region],
    dir: &Path,
    format: ExportFormat,
    matte: Rgba,
) -> Result<Vec<std::path::PathBuf>, IoError> {
    std::fs::create_dir_all(dir)?;
    let ext = format.extension();
    let mut written: Vec<std::path::PathBuf> = Vec::new();
    for region in regions {
        let mut px = doc.render_region(region)?;
        if !format.supports_alpha() {
            let mut flat = Pixmap::filled(px.width(), px.height(), matte)?;
            flat.draw_over(&px, 0, 0, 1.0);
            px = flat;
        }
        let stem = safe_file_stem(&region.name);
        let mut path = dir.join(format!("{stem}.{ext}"));
        let mut n = 2;
        while written.contains(&path) {
            path = dir.join(format!("{stem}-{n}.{ext}"));
            n += 1;
        }
        save_pixmap(&px, &path, format)?;
        written.push(path);
    }
    Ok(written)
}

/// A name with nothing a file system could object to.
fn safe_file_stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('.').trim().to_string();
    if s.is_empty() {
        "region".into()
    } else {
        s
    }
}

/// Reads an image file into a pixmap.
///
/// The file is read with `std::fs` and decoded from memory rather than handed
/// to the decoder as a path: a missing or unreadable file then reports a plain
/// filesystem error instead of one wrapped inside a decoder error.
pub fn load_pixmap(path: &Path) -> Result<Pixmap, IoError> {
    let bytes = std::fs::read(path)?;
    decode(&bytes)
}

fn dynamic_to_pixmap(img: DynamicImage) -> Result<Pixmap, IoError> {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(Pixmap::from_raw(w, h, rgba.into_raw())?)
}

fn pixmap_to_image(px: &Pixmap) -> RgbaImage {
    RgbaImage::from_raw(px.width(), px.height(), px.data().to_vec())
        .expect("pixmap invariants guarantee the buffer length")
}

/// Writes a pixmap to disk in the given format.
pub fn save_pixmap(px: &Pixmap, path: &Path, format: ExportFormat) -> Result<(), IoError> {
    let img = pixmap_to_image(px);
    match format {
        ExportFormat::Png => img.save_with_format(path, ImageFormat::Png)?,
        ExportFormat::Bmp => img.save_with_format(path, ImageFormat::Bmp)?,
        ExportFormat::Tiff => img.save_with_format(path, ImageFormat::Tiff)?,
        ExportFormat::WebP => img.save_with_format(path, ImageFormat::WebP)?,
        ExportFormat::Jpeg(quality) => {
            // The JPEG encoder has no alpha channel, so drop it explicitly
            // rather than letting the library decide what to do with it.
            let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
            let mut file = std::fs::File::create(path)?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut file,
                quality.clamp(1, 100),
            );
            enc.encode_image(&image::DynamicImage::ImageRgb8(rgb))?;
        }
    }
    Ok(())
}

/// Encodes a pixmap to PNG bytes in memory (used by the project format).
pub fn encode_png(px: &Pixmap) -> Result<Vec<u8>, IoError> {
    let mut out = std::io::Cursor::new(Vec::new());
    pixmap_to_image(px).write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Flattens a document and writes it out, matting transparency onto `matte`
/// when the target format has no alpha channel.
pub fn export_document(
    doc: &Document,
    path: &Path,
    format: ExportFormat,
    matte: Rgba,
) -> Result<(), IoError> {
    let flat = if format.supports_alpha() {
        doc.composite()?
    } else {
        doc.composite_with(Some(matte))?
    };
    save_pixmap(&flat, path, format)
}

#[cfg(test)]
mod tests {
    #[test]
    fn regions_export_as_separate_safely_named_files() {
        use sable_core::regions::Region;
        let doc = Document::new(20, 20, Some(Rgba::rgb(5, 6, 7))).unwrap();
        let r = |n: &str, x| Region {
            name: n.into(),
            x,
            y: 0,
            width: 8,
            height: 8,
            background: None,
        };
        let dir = tempfile::tempdir().unwrap();
        let files = export_regions(
            &doc,
            &[r("hero/banner", 0), r("hero/banner", 8), r("..", 4)],
            dir.path(),
            ExportFormat::Png,
            Rgba::WHITE,
        )
        .unwrap();
        assert_eq!(files.len(), 3);
        assert!(files
            .iter()
            .all(|f| f.starts_with(dir.path()) && f.exists()));
        assert_ne!(files[0], files[1], "a repeated name must not overwrite");
        let back = load_pixmap(&files[0]).unwrap();
        assert_eq!((back.width(), back.height()), (8, 8));
    }

    #[test]
    fn jpeg_regions_are_flattened_onto_the_matte() {
        use sable_core::regions::Region;
        let doc = Document::new(10, 10, None).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let region = Region {
            name: "a".into(),
            x: 0,
            y: 0,
            width: 4,
            height: 4,
            background: None,
        };
        let files = export_regions(
            &doc,
            &[region],
            dir.path(),
            ExportFormat::Jpeg(95),
            Rgba::rgb(255, 255, 255),
        )
        .unwrap();
        let back = load_pixmap(&files[0]).unwrap();
        assert!(back.get(1, 1).r > 240, "transparent became the white matte");
    }

    /// A valid PNG whose header claims 40000 x 40000 pixels (6.4 GB as RGBA).
    #[test]
    fn a_header_claiming_a_huge_image_is_refused_not_allocated() {
        let bomb: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x9c, 0x40, 0x00, 0x00, 0x9c, 0x40, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x51, 0x0c, 0x0e, 0x05, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x60, 0x40, 0x05, 0x00, 0x00, 0x10, 0x00, 0x01, 0x39, 0xbd, 0x8f, 0x65,
            0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        assert!(decode(bomb).is_err());
    }

    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join("sable-tests");
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn format_is_chosen_by_extension_case_insensitively() {
        assert_eq!(
            ExportFormat::from_path(Path::new("a.PNG")),
            Some(ExportFormat::Png)
        );
        assert_eq!(
            ExportFormat::from_path(Path::new("a.jpeg")),
            Some(ExportFormat::Jpeg(90))
        );
        assert_eq!(ExportFormat::from_path(Path::new("a.xyz")), None);
        assert_eq!(ExportFormat::from_path(Path::new("noext")), None);
    }

    #[test]
    fn png_round_trips_exactly_including_alpha() {
        let mut px = Pixmap::filled(7, 5, Rgba::new(10, 120, 240, 200)).unwrap();
        px.set(0, 0, Rgba::TRANSPARENT);
        let p = tmp("round.png");
        save_pixmap(&px, &p, ExportFormat::Png).unwrap();
        let back = load_pixmap(&p).unwrap();
        assert_eq!(back, px, "PNG must be lossless");
    }

    #[test]
    fn jpeg_export_mattes_transparency_instead_of_blackening_it() {
        let mut doc = Document::new(8, 8, None).unwrap(); // fully transparent
        doc.layers[0].pixels.set(0, 0, Rgba::rgb(255, 0, 0));
        let p = tmp("matte.jpg");
        export_document(&doc, &p, ExportFormat::Jpeg(95), Rgba::WHITE).unwrap();
        let back = load_pixmap(&p).unwrap();
        let bg = back.get(6, 6);
        assert!(
            bg.r > 230 && bg.g > 230 && bg.b > 230,
            "expected white matte, got {bg:?}"
        );
        assert_eq!(bg.a, 255);
    }

    #[test]
    fn a_missing_file_reports_a_filesystem_error() {
        let err = load_pixmap(Path::new("/definitely/not/here.png")).unwrap_err();
        assert!(matches!(err, IoError::Fs(_)), "got {err:?}");
        // The variant's own message must not repeat its source, or a reporter
        // that prints the chain shows the same sentence twice.
        let msg = err.to_string();
        assert!(
            !msg.contains("No such file"),
            "message repeats its source: {msg}"
        );
        assert!(
            std::error::Error::source(&err).is_some(),
            "the cause must stay reachable"
        );
    }

    #[test]
    fn decoding_junk_fails_cleanly() {
        let err = decode(b"this is not an image at all");
        assert!(err.is_err());
    }

    #[test]
    fn encode_png_is_decodable() {
        let px = Pixmap::filled(3, 3, Rgba::rgb(1, 2, 3)).unwrap();
        let bytes = encode_png(&px).unwrap();
        assert_eq!(decode(&bytes).unwrap(), px);
    }

    #[test]
    fn every_listed_write_extension_resolves_to_a_format() {
        for ext in WRITE_EXTENSIONS {
            if *ext == "sable" {
                continue; // the project format has its own writer
            }
            assert!(
                ExportFormat::from_path(Path::new(&format!("x.{ext}"))).is_some(),
                "{ext} is advertised but not mapped"
            );
        }
    }
}
