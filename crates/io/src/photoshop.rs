//! Reading and writing Photoshop documents.
//!
//! Sable's model is close enough to Photoshop's that most of a PSD survives
//! the trip: the layer stack, nesting, opacity, visibility, clipping, and all
//! 27 blend modes map straight across. What cannot be carried is reported
//! rather than dropped silently, because a file that opens looking subtly
//! wrong is worse than one that says what it left behind.
//!
//! Export writes the layer stack back out. Live text, layer effects and
//! adjustment layers become pixels, because Sable's versions of those are not
//! Photoshop's and a wrong interpretation is worse than a flattened one.

use crate::IoError;
use ag_psd::psd::WriteOptions;
use ag_psd::psd::{BlendMode as PsdBlend, Layer as PsdLayer, PixelData, Psd, ReadOptions};
use sable_core::blend::BlendMode;
use sable_core::document::Document;
use sable_core::layer::{Layer, LayerId, LayerKind};
use sable_core::pixmap::Pixmap;

/// Anything the import could not carry across.
///
/// Returned alongside the document rather than thrown away, so the
/// application can tell the person what changed about their file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    /// Blend modes with no equivalent, as `(layer name, mode)`.
    pub unsupported_blends: Vec<(String, String)>,
    /// Layers that carried effects, adjustments or text Sable cannot read and
    /// has imported as plain pixels.
    pub flattened: Vec<String>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.unsupported_blends.is_empty() && self.flattened.is_empty()
    }

    /// One line per thing that changed, for showing to the person.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (layer, mode) in &self.unsupported_blends {
            out.push(format!(
                "\"{layer}\" used the {mode} blend mode, which Sable does not have. It is set to Normal."
            ));
        }
        if !self.flattened.is_empty() {
            out.push(format!(
                "{} layer{} came in as pixels: Sable cannot read Photoshop's live text and effects.",
                self.flattened.len(),
                if self.flattened.len() == 1 { "" } else { "s" }
            ));
        }
        out
    }
}

/// Maps a Photoshop blend mode to Sable's.
///
/// Pass Through is a group-only mode meaning "do not isolate", which is how
/// Sable's groups already behave, so it maps to Normal rather than being
/// reported as lost.
pub fn map_blend(mode: PsdBlend) -> Option<BlendMode> {
    Some(match mode {
        PsdBlend::PassThrough | PsdBlend::Normal => BlendMode::Normal,
        PsdBlend::Dissolve => BlendMode::Dissolve,
        PsdBlend::Darken => BlendMode::Darken,
        PsdBlend::Multiply => BlendMode::Multiply,
        PsdBlend::ColorBurn => BlendMode::ColorBurn,
        PsdBlend::LinearBurn => BlendMode::LinearBurn,
        PsdBlend::DarkerColor => BlendMode::DarkerColor,
        PsdBlend::Lighten => BlendMode::Lighten,
        PsdBlend::Screen => BlendMode::Screen,
        PsdBlend::ColorDodge => BlendMode::ColorDodge,
        PsdBlend::LinearDodge => BlendMode::LinearDodge,
        PsdBlend::LighterColor => BlendMode::LighterColor,
        PsdBlend::Overlay => BlendMode::Overlay,
        PsdBlend::SoftLight => BlendMode::SoftLight,
        PsdBlend::HardLight => BlendMode::HardLight,
        PsdBlend::VividLight => BlendMode::VividLight,
        PsdBlend::LinearLight => BlendMode::LinearLight,
        PsdBlend::PinLight => BlendMode::PinLight,
        PsdBlend::HardMix => BlendMode::HardMix,
        PsdBlend::Difference => BlendMode::Difference,
        PsdBlend::Exclusion => BlendMode::Exclusion,
        PsdBlend::Subtract => BlendMode::Subtract,
        PsdBlend::Divide => BlendMode::Divide,
        PsdBlend::Hue => BlendMode::Hue,
        PsdBlend::Saturation => BlendMode::Saturation,
        PsdBlend::Color => BlendMode::Color,
        PsdBlend::Luminosity => BlendMode::Luminosity,
        // A second encoding of Subtract, used in brush descriptors rather
        // than layer records. Same operation.
        PsdBlend::Subtraction => BlendMode::Subtract,
        // Brush-only modes with no layer-record encoding and no equivalent
        // here; a layer should never carry one, but the enum allows it.
        PsdBlend::Height | PsdBlend::LinearHeight => return None,
    })
}

/// The Photoshop blend mode for one of Sable's, for export.
pub fn unmap_blend(mode: BlendMode) -> PsdBlend {
    match mode {
        BlendMode::Normal => PsdBlend::Normal,
        BlendMode::Dissolve => PsdBlend::Dissolve,
        BlendMode::Darken => PsdBlend::Darken,
        BlendMode::Multiply => PsdBlend::Multiply,
        BlendMode::ColorBurn => PsdBlend::ColorBurn,
        BlendMode::LinearBurn => PsdBlend::LinearBurn,
        BlendMode::DarkerColor => PsdBlend::DarkerColor,
        BlendMode::Lighten => PsdBlend::Lighten,
        BlendMode::Screen => PsdBlend::Screen,
        BlendMode::ColorDodge => PsdBlend::ColorDodge,
        BlendMode::LinearDodge => PsdBlend::LinearDodge,
        BlendMode::LighterColor => PsdBlend::LighterColor,
        BlendMode::Overlay => PsdBlend::Overlay,
        BlendMode::SoftLight => PsdBlend::SoftLight,
        BlendMode::HardLight => PsdBlend::HardLight,
        BlendMode::VividLight => PsdBlend::VividLight,
        BlendMode::LinearLight => PsdBlend::LinearLight,
        BlendMode::PinLight => PsdBlend::PinLight,
        BlendMode::HardMix => PsdBlend::HardMix,
        BlendMode::Difference => PsdBlend::Difference,
        BlendMode::Exclusion => PsdBlend::Exclusion,
        BlendMode::Subtract => PsdBlend::Subtract,
        BlendMode::Divide => PsdBlend::Divide,
        BlendMode::Hue => PsdBlend::Hue,
        BlendMode::Saturation => PsdBlend::Saturation,
        BlendMode::Color => PsdBlend::Color,
        BlendMode::Luminosity => PsdBlend::Luminosity,
    }
}

/// Opacity, which both sides express as 0.0 to 1.0.
///
/// The file itself stores a byte; the PSD library does that conversion, so
/// doing it again here divided every layer's opacity by 255 and made it
/// invisible.
pub fn map_opacity(raw: f64) -> f32 {
    (raw as f32).clamp(0.0, 1.0)
}

/// The reverse, for export.
pub fn unmap_opacity(opacity: f32) -> f64 {
    opacity.clamp(0.0, 1.0) as f64
}

/// Reads a Photoshop document.
///
/// Returns the document and a report of anything that could not be carried
/// across.
pub fn load(bytes: &[u8]) -> Result<(Document, Report), IoError> {
    let psd = ag_psd::reader::read_psd(bytes, &ReadOptions::default())
        .map_err(|e| IoError::Psd(format!("{e:?}")))?;

    let width = psd.width.round().max(1.0) as u32;
    let height = psd.height.round().max(1.0) as u32;
    Pixmap::new(width, height)?;

    let mut report = Report::default();
    let mut next_id = 0u64;
    let children = psd.children.clone().unwrap_or_default();
    let mut layers = Vec::new();
    for child in &children {
        if let Some(layer) = convert(child, width, height, &mut next_id, &mut report)? {
            layers.push(layer);
        }
    }

    if layers.is_empty() {
        // A flattened PSD carries no layer records, only the composite.
        let mut base = Pixmap::new(width, height)?;
        if let Some(canvas) = psd.canvas.as_ref().or(psd.image_data.as_ref()) {
            blit(&mut base, canvas, 0, 0);
        }
        next_id += 1;
        layers.push(Layer::new(LayerId(next_id), "Background", base));
    }

    let active = layers.last().map(|l| l.id).unwrap_or(LayerId(1));
    let doc = Document::from_parts(width, height, layers, active, None, 0)?;
    Ok((doc, report))
}

/// Converts one Photoshop layer, recursing into groups.
///
/// Returns `None` for a layer that carries nothing Sable can show, such as a
/// group divider record.
fn convert(
    src: &PsdLayer,
    width: u32,
    height: u32,
    next_id: &mut u64,
    report: &mut Report,
) -> Result<Option<Layer>, IoError> {
    *next_id += 1;
    let id = LayerId(*next_id);
    let name = src
        .additional_info
        .name
        .clone()
        .unwrap_or_else(|| "Layer".to_string());

    let mut layer = if let Some(children) = &src.children {
        let mut group = Layer::group(id, &name);
        let mut converted = Vec::new();
        for child in children {
            if let Some(c) = convert(child, width, height, next_id, report)? {
                converted.push(c);
            }
        }
        if let LayerKind::Group { children: c, .. } = &mut group.kind {
            *c = converted;
        }
        group
    } else {
        let mut pixels = Pixmap::new(width, height)?;
        if let Some(canvas) = src.canvas.as_ref().or(src.image_data.as_ref()) {
            let left = src.left.unwrap_or(0.0).round() as i64;
            let top = src.top.unwrap_or(0.0).round() as i64;
            blit(&mut pixels, canvas, left, top);
        } else {
            // No pixels and no children: a divider or an adjustment layer,
            // neither of which Sable can show as itself.
            report.flattened.push(name.clone());
            return Ok(None);
        }
        Layer::new(id, &name, pixels)
    };

    layer.visible = !src.hidden.unwrap_or(false);
    layer.opacity = map_opacity(src.opacity.unwrap_or(1.0));
    layer.clipped = src.clipping.unwrap_or(false);
    layer.blend = match src.blend_mode.map(map_blend) {
        Some(Some(b)) => b,
        Some(None) => {
            let mode = src.blend_mode.expect("matched Some above");
            report
                .unsupported_blends
                .push((name.clone(), format!("{mode:?}")));
            BlendMode::Normal
        }
        None => BlendMode::Normal,
    };
    Ok(Some(layer))
}

/// Writes a document as a Photoshop file.
///
/// Groups and raster layers go across as themselves. Everything else --
/// adjustment layers, shapes, smart objects -- is written as the pixels it
/// currently shows, which is reported so the person knows what changed.
pub fn save(doc: &Document) -> Result<(Vec<u8>, Report), IoError> {
    let mut report = Report::default();
    let children: Vec<PsdLayer> = doc
        .layers
        .iter()
        .map(|l| to_psd(l, doc, &mut report))
        .collect::<Result<_, IoError>>()?;

    let composite = doc.composite()?;
    let mut psd = Psd {
        width: doc.width as f64,
        height: doc.height as f64,
        children: Some(children),
        canvas: Some(to_pixel_data(&composite)),
        ..Default::default()
    };
    // Photoshop needs 8-bit RGB stated explicitly; without it some readers
    // refuse the file.
    psd.bits_per_channel = Some(8.0);
    psd.channels = Some(4.0);

    Ok((
        ag_psd::writer::write_psd(&psd, &WriteOptions::default()),
        report,
    ))
}

fn to_psd(layer: &Layer, doc: &Document, report: &mut Report) -> Result<PsdLayer, IoError> {
    let mut out = PsdLayer {
        top: Some(0.0),
        left: Some(0.0),
        bottom: Some(doc.height as f64),
        right: Some(doc.width as f64),
        blend_mode: Some(unmap_blend(layer.blend)),
        opacity: Some(unmap_opacity(layer.opacity)),
        hidden: Some(!layer.visible),
        clipping: Some(layer.clipped),
        ..Default::default()
    };
    out.additional_info.name = Some(layer.name.clone());

    match &layer.kind {
        LayerKind::Group { children, .. } => {
            let kids: Vec<PsdLayer> = children
                .iter()
                .map(|c| to_psd(c, doc, report))
                .collect::<Result<_, IoError>>()?;
            out.children = Some(kids);
        }
        kind => {
            if !matches!(kind, LayerKind::Raster) {
                // Photoshop's adjustment layers, shapes and smart objects are
                // not Sable's; writing a wrong interpretation would be worse
                // than writing what the layer currently shows.
                report.flattened.push(layer.name.clone());
            }
            out.canvas = Some(to_pixel_data(&layer.rendered()));
        }
    }
    Ok(out)
}

fn to_pixel_data(px: &Pixmap) -> PixelData {
    PixelData {
        width: px.width(),
        height: px.height(),
        data: px.data().to_vec(),
    }
}

/// Copies a layer's pixels into the canvas at `(left, top)`, clipping to the
/// canvas. Photoshop layers can hang off the edge, and often do.
fn blit(dst: &mut Pixmap, src: &PixelData, left: i64, top: i64) {
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    for y in 0..src.height as i64 {
        let dy = top + y;
        if dy < 0 || dy >= dh {
            continue;
        }
        for x in 0..src.width as i64 {
            let dx = left + x;
            if dx < 0 || dx >= dw {
                continue;
            }
            let i = ((y * src.width as i64 + x) * 4) as usize;
            let Some(p) = src.data.get(i..i + 4) else {
                return;
            };
            dst.set(dx, dy, sable_core::color::Rgba::new(p[0], p[1], p[2], p[3]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::color::Rgba;

    /// Every mode a layer record can actually carry.
    const LAYER_MODES: [PsdBlend; 28] = [
        PsdBlend::PassThrough,
        PsdBlend::Normal,
        PsdBlend::Dissolve,
        PsdBlend::Darken,
        PsdBlend::Multiply,
        PsdBlend::ColorBurn,
        PsdBlend::LinearBurn,
        PsdBlend::DarkerColor,
        PsdBlend::Lighten,
        PsdBlend::Screen,
        PsdBlend::ColorDodge,
        PsdBlend::LinearDodge,
        PsdBlend::LighterColor,
        PsdBlend::Overlay,
        PsdBlend::SoftLight,
        PsdBlend::HardLight,
        PsdBlend::VividLight,
        PsdBlend::LinearLight,
        PsdBlend::PinLight,
        PsdBlend::HardMix,
        PsdBlend::Difference,
        PsdBlend::Exclusion,
        PsdBlend::Subtract,
        PsdBlend::Subtraction,
        PsdBlend::Divide,
        PsdBlend::Hue,
        PsdBlend::Saturation,
        PsdBlend::Color,
    ];

    #[test]
    fn every_layer_blend_mode_maps_to_one_of_ours() {
        // Sable implements the 27 the W3C spec lists, which is the set
        // Photoshop exposes on a layer, so none should fall back to Normal.
        for mode in LAYER_MODES {
            assert!(map_blend(mode).is_some(), "{mode:?} has no equivalent");
        }
        assert!(map_blend(PsdBlend::Luminosity).is_some());
    }

    #[test]
    fn the_brush_only_modes_have_no_equivalent() {
        // Height and Linear Height exist only in brush descriptors and have
        // no layer-record encoding at all, so there is nothing to map them to.
        assert_eq!(map_blend(PsdBlend::Height), None);
        assert_eq!(map_blend(PsdBlend::LinearHeight), None);
    }

    #[test]
    fn subtraction_is_the_same_operation_as_subtract() {
        assert_eq!(map_blend(PsdBlend::Subtraction), Some(BlendMode::Subtract));
    }

    #[test]
    fn pass_through_becomes_normal() {
        // Pass Through means "do not isolate the group", which is already how
        // Sable's groups behave, so nothing is lost.
        assert_eq!(map_blend(PsdBlend::PassThrough), Some(BlendMode::Normal));
    }

    #[test]
    fn blend_modes_survive_a_round_trip() {
        // Export then import must not quietly change how a layer composites.
        for mode in BlendMode::ALL {
            let there_and_back = map_blend(unmap_blend(mode));
            assert_eq!(there_and_back, Some(mode), "{mode:?} did not survive");
        }
    }

    #[test]
    fn opacity_spans_the_whole_range() {
        assert_eq!(map_opacity(0.0), 0.0);
        assert_eq!(map_opacity(1.0), 1.0);
        assert!((map_opacity(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn opacity_survives_the_byte_the_file_stores() {
        // The file keeps one byte per layer, so a value should come back
        // within half a step of where it went in.
        for raw in [0u8, 1, 64, 128, 200, 254, 255] {
            let ours = raw as f32 / 255.0;
            let byte = (unmap_opacity(ours) * 255.0).round() as u8;
            assert_eq!(byte, raw, "opacity {raw} drifted");
        }
    }

    #[test]
    fn out_of_range_opacity_is_clamped() {
        assert_eq!(map_opacity(-5.0), 0.0);
        assert_eq!(map_opacity(999.0), 1.0);
        assert_eq!(unmap_opacity(-1.0), 0.0);
        assert_eq!(unmap_opacity(2.0), 1.0);
    }

    #[test]
    fn a_clean_report_says_nothing() {
        assert!(Report::default().is_clean());
        assert!(Report::default().lines().is_empty());
    }

    #[test]
    fn a_report_names_what_it_could_not_carry() {
        let report = Report {
            unsupported_blends: vec![("Sky".into(), "Height".into())],
            flattened: vec!["Headline".into()],
        };
        assert!(!report.is_clean());
        let lines = report.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("Sky") && lines[0].contains("Height"));
        assert!(lines[1].contains('1') && !lines[1].contains("layers came"));
    }

    #[test]
    fn the_report_counts_layers_in_plain_english() {
        let report = Report {
            flattened: vec!["a".into(), "b".into()],
            ..Report::default()
        };
        assert!(report.lines()[0].contains("2 layers came"));
    }

    fn pixels(w: u32, h: u32, fill: Rgba) -> PixelData {
        PixelData {
            width: w,
            height: h,
            data: (0..w * h)
                .flat_map(|_| [fill.r, fill.g, fill.b, fill.a])
                .collect(),
        }
    }

    #[test]
    fn a_layer_lands_at_its_offset() {
        let mut dst = Pixmap::new(8, 8).unwrap();
        blit(&mut dst, &pixels(2, 2, Rgba::rgb(255, 0, 0)), 3, 4);
        assert_eq!(dst.get(3, 4).r, 255);
        assert_eq!(dst.get(4, 5).r, 255);
        assert_eq!(dst.get(0, 0).a, 0, "nothing outside the layer");
    }

    #[test]
    fn a_layer_hanging_off_the_canvas_is_clipped_not_wrapped() {
        // Photoshop layers often extend past the canvas; writing those rows
        // into the next line would smear the image across it.
        let mut dst = Pixmap::new(4, 4).unwrap();
        blit(&mut dst, &pixels(4, 4, Rgba::rgb(0, 255, 0)), 2, 2);
        assert_eq!(dst.get(3, 3).g, 255);
        assert_eq!(dst.get(1, 1).a, 0);
        assert_eq!(dst.get(0, 3).a, 0, "no wrap onto the next row");
    }

    #[test]
    fn a_negative_offset_is_clipped_too() {
        let mut dst = Pixmap::new(4, 4).unwrap();
        blit(&mut dst, &pixels(4, 4, Rgba::rgb(0, 0, 255)), -2, -2);
        assert_eq!(dst.get(0, 0).b, 255);
        assert_eq!(dst.get(3, 3).a, 0);
    }

    #[test]
    fn a_truncated_layer_buffer_stops_rather_than_panicking() {
        let mut dst = Pixmap::new(4, 4).unwrap();
        let short = PixelData {
            width: 4,
            height: 4,
            data: vec![255, 255, 255, 255, 255, 255, 255, 255],
        };
        blit(&mut dst, &short, 0, 0);
        assert_eq!(dst.get(0, 0).r, 255);
        assert_eq!(dst.get(3, 3).a, 0);
    }

    #[test]
    fn rubbish_is_rejected_as_a_psd_error() {
        let err = load(b"this is not a photoshop file").unwrap_err();
        assert!(matches!(err, IoError::Psd(_)), "got {err}");
    }

    #[test]
    fn exporting_reports_what_it_had_to_flatten() {
        // An adjustment layer is not Photoshop's adjustment layer, so it goes
        // out as pixels -- and the person is told.
        let mut doc = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        doc.add_adjustment_layer(sable_core::adjust::Adjustment::Invert)
            .unwrap();
        let (bytes, report) = save(&doc).unwrap();
        assert!(!bytes.is_empty());
        assert_eq!(report.flattened.len(), 1);
    }

    #[test]
    fn exporting_a_plain_document_reports_nothing() {
        let mut doc = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        doc.add_empty_layer("Two").unwrap();
        let (_, report) = save(&doc).unwrap();
        assert!(report.is_clean(), "{:?}", report.lines());
    }

    #[test]
    fn a_document_survives_export_and_import() {
        let mut doc = Document::new(16, 16, Some(Rgba::rgb(10, 20, 30))).unwrap();
        doc.layers[0].name = "Base".into();
        let id = doc.add_empty_layer("Over").unwrap();
        {
            let l = doc.layer_mut(id).unwrap();
            l.opacity = 0.5;
            l.blend = BlendMode::Multiply;
            l.visible = false;
        }

        let (bytes, _) = save(&doc).unwrap();
        let (back, _) = load(&bytes).unwrap();

        assert_eq!(back.width, 16);
        assert_eq!(back.height, 16);
        assert_eq!(back.layer_count(), 2, "both layers should come back");

        let names: Vec<String> = back.layers.iter().map(|l| l.name.clone()).collect();
        assert_eq!(names, vec!["Base".to_string(), "Over".to_string()]);

        let over = &back.layers[1];
        assert_eq!(over.blend, BlendMode::Multiply);
        assert!(!over.visible, "hidden should stay hidden");
        assert!((over.opacity - 0.5).abs() < 0.01, "got {}", over.opacity);
    }

    #[test]
    fn a_group_survives_export_and_import() {
        let mut doc = Document::new(12, 12, None).unwrap();
        let group = doc.add_group("Set").unwrap();
        let child = doc.add_empty_layer("Inner").unwrap();
        doc.move_to_group(child, Some(group)).unwrap();

        let (bytes, _) = save(&doc).unwrap();
        let (back, _) = load(&bytes).unwrap();

        let group = back
            .flattened()
            .into_iter()
            .map(|(l, _)| l)
            .find(|l| l.is_group())
            .expect("the group came back");
        assert_eq!(group.name, "Set");
        assert_eq!(group.children().map(|c| c.len()), Some(1));
    }
}
