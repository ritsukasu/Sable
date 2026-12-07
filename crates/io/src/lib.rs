//! File formats for Sable: flat rasters in and out, plus the layered
//! `.sable` project format.

#![forbid(unsafe_code)]

pub mod photoshop;
pub mod project;
pub mod raster;

pub use project::{is_project_path, load as load_project, save as save_project};
pub use raster::{export_document, export_regions, load_pixmap, save_pixmap, ExportFormat};

use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    // These three carry a `source`, so their own message must not repeat it:
    // error reporters print the whole chain and the text would appear twice.
    #[error("could not read or write the file")]
    Fs(#[from] std::io::Error),
    #[error("could not decode or encode the image")]
    Image(#[from] image::ImageError),
    #[error("project metadata is not valid JSON")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Pixmap(#[from] sable_core::pixmap::PixmapError),
    #[error(transparent)]
    Document(#[from] sable_core::document::DocError),
    #[error("not a Sable project file")]
    NotAProject,
    #[error("project file version {0} is newer than this build understands")]
    UnsupportedVersion(u32),
    #[error("project file version {0} is older than this build reads")]
    TooOldVersion(u32),
    #[error("not a readable Photoshop file: {0}")]
    Psd(String),
    #[error("project file ends unexpectedly")]
    Truncated,
    #[error("project file is corrupt: {0}")]
    Corrupt(&'static str),
    #[error("image is too large to encode")]
    TooLarge,
    #[error("{0} is not a format Sable can write")]
    UnsupportedExport(String),
}

/// Opens either a project or a flat image, whichever the path is.
///
/// Opening a flat image gives a one-layer document named after the file, which
/// is what every editor does and what makes "open a JPEG, add a layer, save as
/// .sable" work without a separate import step.
pub fn open_any(path: &Path) -> Result<sable_core::document::Document, IoError> {
    if is_project_path(path) {
        return project::load(path);
    }
    if is_psd_path(path) {
        // The report is dropped here; callers that can show it should use
        // `photoshop::load` directly.
        return Ok(photoshop::load(&std::fs::read(path)?)?.0);
    }
    let px = raster::load_pixmap(path)?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Background");
    Ok(sable_core::document::Document::from_pixmap(px, name))
}

/// Everything `open_any` knows how to read, for a file dialog's filter.
pub const OPENABLE_EXTENSIONS: &[&str] = &[
    "sable", "psd", "png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp", "gif",
];

/// Whether a path names a Photoshop document.
pub fn is_psd_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("psd"))
}

/// Saves to whichever format the path names: `.sable` keeps the layers, anything
/// else flattens.
pub fn save_any(
    doc: &sable_core::document::Document,
    path: &Path,
    matte: sable_core::color::Rgba,
) -> Result<(), IoError> {
    if is_psd_path(path) {
        let (bytes, _) = photoshop::save(doc)?;
        return Ok(std::fs::write(path, bytes)?);
    }
    if is_project_path(path) {
        return project::save(doc, path);
    }
    let format = ExportFormat::from_path(path)
        .ok_or_else(|| IoError::UnsupportedExport(path.display().to_string()))?;
    raster::export_document(doc, path, format, matte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::prelude::*;

    #[test]
    fn open_any_reads_a_flat_image_as_a_named_single_layer() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sunset.png");
        raster::save_pixmap(
            &Pixmap::filled(4, 4, Rgba::rgb(9, 9, 9)).unwrap(),
            &p,
            ExportFormat::Png,
        )
        .unwrap();
        let doc = open_any(&p).unwrap();
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.layers[0].name, "sunset");
        assert_eq!(doc.composite().unwrap().get(0, 0), Rgba::rgb(9, 9, 9));
    }

    #[test]
    fn save_any_picks_the_format_from_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let doc = Document::new(4, 4, Some(Rgba::rgb(5, 5, 5))).unwrap();

        let proj = dir.path().join("a.sable");
        save_any(&doc, &proj, Rgba::WHITE).unwrap();
        assert!(open_any(&proj).is_ok());

        let flat = dir.path().join("a.png");
        save_any(&doc, &flat, Rgba::WHITE).unwrap();
        assert_eq!(load_pixmap(&flat).unwrap().get(0, 0), Rgba::rgb(5, 5, 5));
    }

    #[test]
    fn save_any_refuses_an_unknown_extension() {
        let dir = tempfile::tempdir().unwrap();
        let doc = Document::new(2, 2, None).unwrap();
        let err = save_any(&doc, &dir.path().join("a.xcf"), Rgba::WHITE).unwrap_err();
        assert!(matches!(err, IoError::UnsupportedExport(_)));
    }

    #[test]
    fn save_any_writes_a_photoshop_file_with_its_layers() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        doc.add_empty_layer("Second").unwrap();
        let path = dir.path().join("a.psd");
        save_any(&doc, &path, Rgba::WHITE).unwrap();

        let back = open_any(&path).unwrap();
        assert_eq!(back.layer_count(), 2, "a PSD should keep its layers");
    }

    #[test]
    fn open_any_on_a_missing_file_is_an_error() {
        assert!(open_any(Path::new("/definitely/not/here.png")).is_err());
    }

    #[test]
    fn a_full_edit_cycle_survives_a_save_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("work.sable");

        let mut doc = Document::new(24, 24, Some(Rgba::WHITE)).unwrap();
        Command::AddLayer {
            name: Some("Art".into()),
        }
        .apply(&mut doc)
        .unwrap();
        Command::SelectEllipse {
            rect: Rect::new(4, 4, 16, 16),
            mode: SelectionOp::Replace,
        }
        .apply(&mut doc)
        .unwrap();
        Command::Fill {
            color: Rgba::rgb(230, 60, 20),
        }
        .apply(&mut doc)
        .unwrap();
        Command::Deselect.apply(&mut doc).unwrap();
        Command::ApplyFilter {
            filter: Filter::GaussianBlur { radius: 2.0 },
        }
        .apply(&mut doc)
        .unwrap();
        Command::SetLayerBlend {
            layer: None,
            blend: BlendMode::Multiply,
        }
        .apply(&mut doc)
        .unwrap();

        let before = doc.composite().unwrap();
        save_any(&doc, &p, Rgba::WHITE).unwrap();
        let reopened = open_any(&p).unwrap();
        assert_eq!(
            reopened.composite().unwrap(),
            before,
            "a reload must render identically"
        );
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_psd_path_is_recognised_whatever_its_case() {
        assert!(is_psd_path(Path::new("a.psd")));
        assert!(is_psd_path(Path::new("a.PSD")));
        assert!(is_psd_path(Path::new("/some/dir/My Art.Psd")));
        assert!(!is_psd_path(Path::new("a.png")));
        assert!(!is_psd_path(Path::new("psd")));
        assert!(!is_psd_path(Path::new("a.psd.png")));
    }

    #[test]
    fn every_openable_extension_is_actually_handled() {
        // A dialog filter that offers a format nothing can read is worse than
        // no filter: the file picker lets you choose it and the open fails.
        for ext in OPENABLE_EXTENSIONS {
            let p = std::path::PathBuf::from(format!("sample.{ext}"));
            let known =
                is_project_path(&p) || is_psd_path(&p) || raster::READ_EXTENSIONS.contains(ext);
            assert!(known, "the open dialog offers .{ext} but nothing reads it");
        }
    }
}
