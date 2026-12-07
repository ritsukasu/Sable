//! The `.sable` layered project format.
//!
//! A `.sable` file keeps every layer, mask, blend mode and the live selection, so
//! reopening a project puts you back exactly where you left off.
//!
//! # Format
//!
//! ```text
//! magic     8 bytes   "SABLEIMG"
//! version   u32 LE    currently 1
//! manifest  u32 LE    length, then that many bytes of UTF-8 JSON
//! chunks              one after another, in the manifest's layer order:
//!             u32 LE  pixel PNG length, then the PNG
//!             u32 LE  mask PNG length (0 when the layer has no mask)
//!           u32 LE    selection PNG length (0 when nothing is selected)
//! ```
//!
//! Layer pixels are stored as PNG: lossless, widely inspectable, and it keeps
//! a project file close to the size of the flattened image rather than the
//! uncompressed buffer.
//!
//! Every length is validated against the remaining bytes before it is used, so
//! a truncated or hostile file fails with an error instead of a panic or a
//! huge allocation.

use crate::raster::{decode, encode_png};
use crate::IoError;
use sable_core::layer::LayerKind;
use sable_core::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::Path;

pub const MAGIC: &[u8; 8] = b"SABLEIMG";
pub const VERSION: u32 = 4;

/// The oldest version this build still reads.
///
/// Version 3 added saved paths and vector shape layers. Both are additive, so
/// a version 2 file loads with no paths and every layer raster or group.
/// Version 4 added ruler guides and live text layers, again additive.
pub const MIN_READABLE_VERSION: u32 = 1;
pub const EXTENSION: &str = "sable";

/// Refuse absurd layer counts before allocating for them.
const MAX_LAYERS: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    width: u32,
    height: u32,
    active: u64,
    dither_seed: u64,
    has_selection: bool,
    layers: Vec<LayerMeta>,
    /// Saved paths, as the Paths panel lists them.
    #[serde(default)]
    paths: Vec<sable_core::path::Path>,
    #[serde(default)]
    active_path: Option<usize>,
    /// Ruler guides.
    #[serde(default)]
    guides: Vec<sable_core::document::Guide>,
    /// Layer comps, artboards and slices.
    #[serde(default)]
    comps: Vec<sable_core::regions::LayerComp>,
    #[serde(default)]
    artboards: Vec<sable_core::regions::Region>,
    #[serde(default)]
    slices: Vec<sable_core::regions::Region>,
    /// Written for humans reading the file; ignored on load.
    #[serde(default)]
    generator: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LayerMeta {
    id: u64,
    name: String,
    opacity: f32,
    blend: String,
    visible: bool,
    locked: bool,
    clipped: bool,
    has_mask: bool,
    /// Non-destructive effects. Absent in files written before they existed.
    #[serde(default)]
    style: sable_core::style::LayerStyle,
    /// Pixels, an adjustment, or a group with its own children.
    #[serde(default)]
    kind: KindMeta,
    /// What a live text layer says, so it stays editable.
    #[serde(default)]
    text: Option<sable_core::text::TextLayer>,
    /// The path that clips the layer, if any.
    #[serde(default)]
    vector_mask: Option<sable_core::path::Path>,
}

/// The layer tree, mirrored in the manifest. Pixel data is stored separately,
/// in the same depth-first order this is written in.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum KindMeta {
    #[default]
    Raster,
    Adjustment {
        adjustment: sable_core::adjust::Adjustment,
    },
    Group {
        collapsed: bool,
        children: Vec<LayerMeta>,
    },
    /// A smart object. The source pixels go in their own chunk, like a
    /// raster layer's, and the rendered cache is rebuilt on load.
    Smart {
        transform: sable_core::transform::Matrix,
        #[serde(default)]
        filters: Vec<sable_core::layer::SmartFilter>,
    },
    /// A vector shape. Only the geometry is written; the pixels are a cache
    /// and are rebuilt on load, so the file does not store what it can
    /// recompute.
    Shape {
        path: sable_core::path::Path,
        fill: Option<sable_core::color::Rgba>,
        stroke: Option<sable_core::layer::ShapeStroke>,
    },
}

fn meta_of(l: &Layer) -> LayerMeta {
    LayerMeta {
        id: l.id.0,
        name: l.name.clone(),
        opacity: l.opacity,
        blend: l.blend.id().to_string(),
        visible: l.visible,
        locked: l.locked,
        clipped: l.clipped,
        has_mask: l.mask.is_some(),
        style: l.style,
        text: l.text.clone(),
        vector_mask: l.vector_mask.clone(),
        kind: match &l.kind {
            LayerKind::Raster => KindMeta::Raster,
            LayerKind::Adjustment { adjustment } => KindMeta::Adjustment {
                adjustment: adjustment.clone(),
            },
            LayerKind::Group {
                children,
                collapsed,
            } => KindMeta::Group {
                collapsed: *collapsed,
                children: children.iter().map(meta_of).collect(),
            },
            LayerKind::Smart {
                transform, filters, ..
            } => KindMeta::Smart {
                transform: *transform,
                filters: filters.clone(),
            },
            LayerKind::Shape { path, fill, stroke } => KindMeta::Shape {
                path: path.clone(),
                fill: *fill,
                stroke: *stroke,
            },
        },
    }
}

/// Counts a subtree, so a corrupt manifest cannot ask for unbounded work.
fn meta_count(m: &LayerMeta) -> usize {
    1 + match &m.kind {
        KindMeta::Group { children, .. } => children.iter().map(meta_count).sum(),
        _ => 0,
    }
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_chunk(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), IoError> {
    let len = u32::try_from(bytes.len()).map_err(|_| IoError::TooLarge)?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// A cursor that can never read past the end of the buffer.
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], IoError> {
        let end = self.pos.checked_add(n).ok_or(IoError::Truncated)?;
        if end > self.buf.len() {
            return Err(IoError::Truncated);
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u32(&mut self) -> Result<u32, IoError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn chunk(&mut self) -> Result<&'a [u8], IoError> {
        let len = self.u32()? as usize;
        self.take(len)
    }
}

/// Serialises a document to `.sable` bytes.
pub fn serialize(doc: &Document) -> Result<Vec<u8>, IoError> {
    let manifest = Manifest {
        width: doc.width,
        height: doc.height,
        active: doc.active.0,
        dither_seed: doc.dither_seed,
        has_selection: doc.selection.is_some(),
        generator: format!("sable {}", sable_core::VERSION),
        layers: doc.layers.iter().map(meta_of).collect(),
        paths: doc.paths.clone(),
        active_path: doc.active_path,
        guides: doc.guides.clone(),
        comps: doc.comps.clone(),
        artboards: doc.artboards.clone(),
        slices: doc.slices.clone(),
    };
    let json = serde_json::to_vec(&manifest)?;

    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_u32(&mut out, VERSION);
    put_chunk(&mut out, &json)?;

    // Pixel and mask blobs, depth first, in the manifest's order. Groups and
    // adjustment layers still write their placeholder so reading stays a
    // straight walk of the same tree.
    fn write_layers(out: &mut Vec<u8>, layers: &[Layer]) -> Result<(), IoError> {
        for l in layers {
            // What a layer stores is not always what it shows.
            //
            // A shape's pixels are a cache of geometry the manifest already
            // holds, so a 1x1 placeholder goes in and the cache is rebuilt on
            // load. A smart object's pixels are its source seen through the
            // saved transform: writing those and reading them back as the
            // source would apply the transform a second time on every open.
            let pixels = match &l.kind {
                LayerKind::Shape { .. } => Cow::Owned(Pixmap::new(1, 1)?),
                LayerKind::Smart { source, .. } => Cow::Borrowed(source),
                _ => Cow::Borrowed(&l.pixels),
            };
            put_chunk(out, &encode_png(&pixels)?)?;
            match &l.mask {
                Some(m) => put_chunk(out, &encode_png(&mask_to_pixmap(m)?)?)?,
                None => put_u32(out, 0),
            }
            if let Some(children) = l.children() {
                write_layers(out, children)?;
            }
        }
        Ok(())
    }
    write_layers(&mut out, &doc.layers)?;
    match &doc.selection {
        Some(m) => put_chunk(&mut out, &encode_png(&mask_to_pixmap(m)?)?)?,
        None => put_u32(&mut out, 0),
    }
    Ok(out)
}

/// Parses `.sable` bytes back into a document.
pub fn deserialize(bytes: &[u8]) -> Result<Document, IoError> {
    let mut r = Reader::new(bytes);
    if r.take(8)? != MAGIC {
        return Err(IoError::NotAProject);
    }
    let version = r.u32()?;
    // Newer fields are all additive and default when absent, so an older file
    // opens as it always did. Refusing one would have stranded every project
    // saved before paths existed.
    if version > VERSION {
        return Err(IoError::UnsupportedVersion(version));
    }
    if version < MIN_READABLE_VERSION {
        return Err(IoError::TooOldVersion(version));
    }
    let manifest: Manifest = serde_json::from_slice(r.chunk()?)?;
    if manifest.layers.is_empty() {
        return Err(IoError::Corrupt("a project needs at least one layer"));
    }
    if manifest.layers.len() > MAX_LAYERS {
        return Err(IoError::Corrupt("implausible layer count"));
    }
    // Validate the canvas size before any allocation keyed to it.
    Pixmap::new(manifest.width, manifest.height)?;

    let total: usize = manifest.layers.iter().map(meta_count).sum();
    if total > MAX_LAYERS {
        return Err(IoError::Corrupt("implausible layer count"));
    }

    fn read_layers(
        r: &mut Reader<'_>,
        metas: &[LayerMeta],
        width: u32,
        height: u32,
    ) -> Result<Vec<Layer>, IoError> {
        let mut out = Vec::with_capacity(metas.len());
        for meta in metas {
            let pixels = decode(r.chunk()?)?;
            let mask_bytes = r.chunk()?;
            let mask = if meta.has_mask {
                if mask_bytes.is_empty() {
                    return Err(IoError::Corrupt("a layer claims a mask but stores none"));
                }
                Some(pixmap_to_mask(&decode(mask_bytes)?)?)
            } else {
                None
            };

            let kind = match &meta.kind {
                KindMeta::Raster => LayerKind::Raster,
                KindMeta::Adjustment { adjustment } => LayerKind::Adjustment {
                    adjustment: adjustment.clone(),
                },
                KindMeta::Group {
                    collapsed,
                    children,
                } => LayerKind::Group {
                    collapsed: *collapsed,
                    children: read_layers(r, children, width, height)?,
                },
                // The chunk holds the untouched source; the rendered cache
                // is rebuilt below, once the transform is known.
                KindMeta::Smart { transform, filters } => LayerKind::Smart {
                    source: pixels.clone(),
                    transform: *transform,
                    filters: filters.clone(),
                },
                KindMeta::Shape { path, fill, stroke } => LayerKind::Shape {
                    path: path.clone(),
                    fill: *fill,
                    stroke: *stroke,
                },
            };

            // Only raster layers carry full-size pixels; the others store a
            // placeholder the compositor never reads.
            if matches!(kind, LayerKind::Raster)
                && (pixels.width() != width || pixels.height() != height)
            {
                return Err(IoError::Corrupt("a layer does not match the canvas size"));
            }

            let mut layer = Layer::new(LayerId(meta.id), meta.name.clone(), pixels);
            layer.mask = mask;
            layer.opacity = meta.opacity.clamp(0.0, 1.0);
            // An unknown blend mode means a newer file; fall back rather than
            // refusing to open the project.
            layer.blend = BlendMode::from_id(&meta.blend).unwrap_or(BlendMode::Normal);
            layer.visible = meta.visible;
            layer.locked = meta.locked;
            layer.clipped = meta.clipped;
            layer.style = meta.style;
            layer.kind = kind;
            layer.text = meta.text.clone();
            layer.vector_mask = meta.vector_mask.clone();
            out.push(layer);
        }
        Ok(out)
    }

    let layers = read_layers(&mut r, &manifest.layers, manifest.width, manifest.height)?;

    let sel_bytes = r.chunk()?;
    let selection = if manifest.has_selection && !sel_bytes.is_empty() {
        Some(pixmap_to_mask(&decode(sel_bytes)?)?)
    } else {
        None
    };

    // `from_parts` re-validates the stack and reseeds the id counter, so a
    // hand-edited manifest cannot leave the editor in a broken state.
    let mut doc = Document::from_parts(
        manifest.width,
        manifest.height,
        layers,
        LayerId(manifest.active),
        selection,
        manifest.dither_seed,
    )?;

    doc.paths = manifest.paths;
    // A guide at a non-finite position would poison snapping, so a hand-edited
    // file cannot bring one in.
    doc.guides = manifest
        .guides
        .into_iter()
        .filter(|g| g.position.is_finite())
        .collect();
    // A region from a hand-edited file must still be one we can render.
    doc.comps = manifest.comps;
    let ok = |doc: &Document, r: &sable_core::regions::Region| r.validate(doc).is_ok();
    let arts: Vec<_> = manifest
        .artboards
        .into_iter()
        .filter(|r| ok(&doc, r))
        .collect();
    let slices: Vec<_> = manifest
        .slices
        .into_iter()
        .filter(|r| ok(&doc, r))
        .collect();
    doc.artboards = arts;
    doc.slices = slices;
    // A saved index could point past the end if the file was hand-edited.
    doc.active_path = manifest.active_path.filter(|i| *i < doc.paths.len());

    // Shape pixels are a cache the file does not carry, so rebuild them from
    // the geometry now that the canvas size is known.
    let (w, h) = (doc.width, doc.height);
    rebuild_caches(&mut doc.layers, w, h);

    Ok(doc)
}

/// Rebuilds every rendered cache in a tree after loading.
///
/// A shape stores a 1x1 placeholder, so its cache has to be sized to the
/// canvas before it is drawn into. A smart object stores its source, so its
/// cache is re-rendered through the saved transform.
fn rebuild_caches(layers: &mut [Layer], width: u32, height: u32) {
    for layer in layers.iter_mut() {
        if layer.is_shape() {
            if let Ok(blank) = Pixmap::new(width, height) {
                layer.pixels = blank;
            }
            // A shape that fails to rasterise leaves its cache empty rather
            // than refusing to open the whole project.
            let _ = layer.rebuild_shape();
        }
        layer.rebuild_smart();
        if let LayerKind::Group { children, .. } = &mut layer.kind {
            rebuild_caches(children, width, height);
        }
    }
}

pub fn save(doc: &Document, path: &Path) -> Result<(), IoError> {
    std::fs::write(path, serialize(doc)?)?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Document, IoError> {
    deserialize(&std::fs::read(path)?)
}

/// True when the path looks like a project file.
pub fn is_project_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

fn mask_to_pixmap(m: &Mask) -> Result<Pixmap, IoError> {
    // Stored as grey with opaque alpha so any image viewer shows the mask.
    let data = m.data().iter().flat_map(|&v| [v, v, v, 255]).collect();
    Ok(Pixmap::from_raw(m.width(), m.height(), data)?)
}

fn pixmap_to_mask(p: &Pixmap) -> Result<Mask, IoError> {
    let data: Vec<u8> = p.data().chunks_exact(4).map(|c| c[0]).collect();
    Ok(Mask::from_raw(p.width(), p.height(), data)?)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_smart_object_round_trips_and_stays_lossless() {
        let mut doc = Document::new(32, 32, Some(sable_core::color::Rgba::WHITE)).unwrap();
        {
            let px = &mut doc.layers[0].pixels;
            for y in 0..32i64 {
                for x in 0..32i64 {
                    if (x + y) % 2 == 0 {
                        px.set(x, y, sable_core::color::Rgba::BLACK);
                    }
                }
            }
        }
        let id = doc.active;
        doc.convert_to_smart(id).unwrap();
        let shrink = sable_core::transform::Transform {
            pivot: (16.0, 16.0),
            scale: (0.25, 0.25),
            rotation: 0.0,
            skew: (0.0, 0.0),
            translate: (0.0, 0.0),
        };
        doc.transform_active(&shrink).unwrap();
        let rendered = doc.layers[0].pixels.data().to_vec();

        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        let layer = &back.layers[0];
        assert!(layer.is_smart(), "it must come back as a smart object");
        assert_eq!(
            layer.pixels.data(),
            &rendered[..],
            "the render should be rebuilt identically"
        );

        // And the source must still be the full-detail original: scaling back
        // up has to recover it, not the shrunken render.
        let mut grown = back;
        let grow = sable_core::transform::Transform {
            pivot: (16.0, 16.0),
            scale: (4.0, 4.0),
            rotation: 0.0,
            skew: (0.0, 0.0),
            translate: (0.0, 0.0),
        };
        grown.transform_active(&grow).unwrap();
        let contrast: f32 = grown.layers[0]
            .pixels
            .data()
            .chunks(4)
            .map(|p| (p[0] as f32 - 127.5).abs())
            .sum::<f32>()
            / (32.0 * 32.0);
        assert!(
            contrast > 100.0,
            "the source should still hold its detail, got {contrast:.1}"
        );
    }

    /// Rewrites a project's version field, to stand in for an older file.
    fn with_version(bytes: &[u8], version: u32) -> Vec<u8> {
        let mut out = bytes.to_vec();
        out[8..12].copy_from_slice(&version.to_le_bytes());
        out
    }

    #[test]
    fn a_project_from_an_older_build_still_opens() {
        // The regression this guards: the version check demanded an exact
        // match, so bumping the format to add paths made every project saved
        // by an earlier build unopenable.
        let mut doc = Document::new(12, 12, Some(sable_core::color::Rgba::WHITE)).unwrap();
        doc.add_empty_layer("Two").unwrap();
        let bytes = serialize(&doc).unwrap();

        for older in MIN_READABLE_VERSION..VERSION {
            let back = deserialize(&with_version(&bytes, older))
                .unwrap_or_else(|e| panic!("version {older} should open: {e}"));
            assert_eq!(back.layer_count(), 2);
            assert!(back.paths.is_empty(), "an older file has no paths");
        }
    }

    #[test]
    fn a_project_from_a_newer_build_is_refused_as_newer() {
        let doc = Document::new(4, 4, None).unwrap();
        let bytes = with_version(&serialize(&doc).unwrap(), VERSION + 1);
        let err = deserialize(&bytes).unwrap_err();
        assert!(
            matches!(err, IoError::UnsupportedVersion(v) if v == VERSION + 1),
            "got {err}"
        );
        assert!(err.to_string().contains("newer"), "got {err}");
    }

    #[test]
    fn a_version_below_the_floor_is_refused_as_older() {
        let doc = Document::new(4, 4, None).unwrap();
        let bytes = with_version(&serialize(&doc).unwrap(), 0);
        let err = deserialize(&bytes).unwrap_err();
        assert!(err.to_string().contains("older"), "got {err}");
    }

    #[test]
    fn guides_survive_a_round_trip() {
        use sable_core::command::Command;
        let mut doc = Document::new(16, 16, None).unwrap();
        Command::AddGuide {
            vertical: true,
            position: 4.5,
        }
        .apply(&mut doc)
        .unwrap();
        Command::AddGuide {
            vertical: false,
            position: 9.0,
        }
        .apply(&mut doc)
        .unwrap();
        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        assert_eq!(back.guides, doc.guides);
    }

    #[test]
    fn comps_artboards_and_slices_survive_a_round_trip() {
        use sable_core::command::Command;
        use sable_core::regions::Region;
        let mut doc = Document::new(16, 16, None).unwrap();
        Command::AddComp {
            name: "Draft".into(),
        }
        .apply(&mut doc)
        .unwrap();
        let r = |n: &str| Region {
            name: n.into(),
            x: 1,
            y: 2,
            width: 6,
            height: 7,
            background: Some(sable_core::color::Rgba::rgb(9, 8, 7)),
        };
        Command::AddArtboard { region: r("phone") }
            .apply(&mut doc)
            .unwrap();
        Command::AddSlice { region: r("hero") }
            .apply(&mut doc)
            .unwrap();
        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        assert_eq!(back.comps, doc.comps);
        assert_eq!(back.artboards, doc.artboards);
        assert_eq!(back.slices, doc.slices);
    }

    #[test]
    fn a_live_text_layer_stays_live_after_saving() {
        use sable_core::command::Command;
        use sable_core::text::{TextLayer, TextSpec};
        let mut doc = Document::new(24, 16, None).unwrap();
        let text = TextLayer {
            spec: TextSpec {
                text: "Hello\nworld".into(),
                size: 18.0,
                ..Default::default()
            },
            font: "Some Sans".into(),
            anchor: (2.0, 3.0),
            origin: (2, 3),
        };
        let px = sable_core::pixmap::Pixmap::filled(5, 5, sable_core::color::Rgba::BLACK).unwrap();
        Command::SetText {
            layer: None,
            text: text.clone(),
            pixels: px,
        }
        .apply(&mut doc)
        .unwrap();
        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        let l = back.active_layer().unwrap();
        assert_eq!(l.text.as_ref(), Some(&text));
        assert_eq!(
            l.pixels,
            doc.active_layer().unwrap().pixels,
            "the cached pixels come back too"
        );
    }

    #[test]
    fn saved_paths_survive_a_round_trip() {
        let mut doc = Document::new(16, 16, None).unwrap();
        doc.add_path(sable_core::path::Path::ellipse("Oval", 8.0, 8.0, 5.0, 3.0));
        doc.add_path(sable_core::path::Path::rect("Box", 1.0, 1.0, 4.0, 4.0));

        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        assert_eq!(back.paths, doc.paths);
        assert_eq!(back.active_path, Some(1));
    }

    #[test]
    fn a_shape_layer_survives_a_round_trip_and_is_still_vector() {
        let mut doc = Document::new(24, 24, None).unwrap();
        let path = sable_core::path::Path::ellipse("c", 12.0, 12.0, 8.0, 8.0);
        doc.add_shape_layer(
            "Circle",
            path.clone(),
            Some(sable_core::color::Rgba::rgb(10, 20, 30)),
            Some(sable_core::layer::ShapeStroke {
                color: sable_core::color::Rgba::BLACK,
                width: 2.5,
            }),
        )
        .unwrap();

        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        let layer = back.layers.last().unwrap();
        assert!(layer.is_shape(), "it must come back as a shape, not pixels");
        assert_eq!(layer.path(), Some(&path));

        // The cache is rebuilt, not loaded, so it must still match the canvas.
        assert_eq!(layer.pixels.width(), 24);
        assert_eq!(layer.pixels.height(), 24);
        assert_eq!(layer.pixels.get(12, 12).r, 10, "the fill was rebuilt");
    }

    #[test]
    fn a_shape_inside_a_group_is_rebuilt_too() {
        // The regression this guards: rebuilding only the top level leaves a
        // nested shape with its 1x1 placeholder, so it vanishes on reopening.
        let mut doc = Document::new(20, 20, None).unwrap();
        let group = doc.add_group("Set").unwrap();
        let shape = doc
            .add_shape_layer(
                "Inner",
                sable_core::path::Path::rect("r", 2.0, 2.0, 10.0, 10.0),
                Some(sable_core::color::Rgba::rgb(200, 0, 0)),
                None,
            )
            .unwrap();
        doc.move_to_group(shape, Some(group)).unwrap();

        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        let inner = back
            .flattened()
            .into_iter()
            .map(|(l, _)| l)
            .find(|l| l.is_shape())
            .expect("the nested shape is still there");
        assert_eq!(inner.pixels.width(), 20, "it was resized to the canvas");
        assert_eq!(inner.pixels.get(6, 6).r, 200, "and re-rasterised");
    }

    #[test]
    fn the_file_does_not_store_a_shapes_pixels() {
        // Geometry plus a 1x1 placeholder should be far smaller than a
        // full-canvas PNG of the same shape painted onto a raster layer.
        let path = sable_core::path::Path::ellipse("c", 150.0, 150.0, 140.0, 140.0);

        let mut vector = Document::new(300, 300, None).unwrap();
        vector
            .add_shape_layer(
                "S",
                path.clone(),
                Some(sable_core::color::Rgba::BLACK),
                None,
            )
            .unwrap();

        let mut raster = Document::new(300, 300, None).unwrap();
        raster.add_empty_layer("R").unwrap();
        raster.add_path(path);
        raster.fill_path(0, sable_core::color::Rgba::BLACK).unwrap();

        let vector_size = serialize(&vector).unwrap().len();
        let raster_size = serialize(&raster).unwrap().len();
        assert!(
            vector_size < raster_size,
            "vector {vector_size} should be smaller than raster {raster_size}"
        );
    }

    #[test]
    fn a_file_with_no_paths_still_loads() {
        // Paths are additive, so an older project must open with none.
        let doc = Document::new(8, 8, None).unwrap();
        let back = deserialize(&serialize(&doc).unwrap()).unwrap();
        assert!(back.paths.is_empty());
        assert_eq!(back.active_path, None);
    }
    use super::*;

    fn rich_doc() -> Document {
        let mut d = Document::new(12, 9, Some(Rgba::rgb(20, 40, 60))).unwrap();
        d.layers[0].name = "Base".into();
        let top = d.add_empty_layer("Paint").unwrap();
        {
            let l = d.layer_mut(top).unwrap();
            l.pixels.fill(Rgba::new(200, 10, 10, 128));
            l.opacity = 0.6;
            l.blend = BlendMode::Multiply;
            l.visible = false;
            l.locked = true;
            l.clipped = true;
            l.add_mask().unwrap();
            l.mask.as_mut().unwrap().set(3, 3, 17);
        }
        d.set_selection(
            Mask::rect(12, 9, Rect::new(1, 1, 4, 4)).unwrap(),
            SelectionOp::Replace,
        );
        d
    }

    #[test]
    fn groups_adjustments_and_styles_survive_a_round_trip() {
        use sable_core::adjust::Adjustment;
        use sable_core::style::{DropShadow, LayerStyle};

        let mut d = Document::new(10, 8, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Sky").unwrap();
        let inner = d.add_empty_layer("Cloud").unwrap();
        d.layer_mut(inner)
            .unwrap()
            .pixels
            .fill(Rgba::new(10, 20, 200, 180));
        d.layer_mut(inner).unwrap().style = LayerStyle {
            drop_shadow: Some(DropShadow::default()),
            ..Default::default()
        };
        d.move_to_group(inner, Some(g)).unwrap();
        d.layer_mut(g).unwrap().opacity = 0.6;
        // New layers land above the active one, so select the group first to
        // put the adjustment at the top level rather than inside it.
        d.active = g;
        d.add_adjustment_layer(Adjustment::Levels {
            black: 12,
            white: 240,
            gamma: 1.3,
        })
        .unwrap();

        let before = d.composite().unwrap();
        let back = deserialize(&serialize(&d).unwrap()).unwrap();

        assert_eq!(back.layer_count(), d.layer_count(), "the tree must survive");
        assert_eq!(back.composite().unwrap(), before, "and render identically");

        let reloaded_group = back.layer(g).unwrap();
        assert!(reloaded_group.is_group());
        assert_eq!(reloaded_group.opacity, 0.6);
        assert_eq!(reloaded_group.children().unwrap().len(), 1);

        let reloaded_inner = back.layer(inner).unwrap();
        assert!(
            reloaded_inner.style.drop_shadow.is_some(),
            "layer styles must be written, not dropped"
        );

        let adj = back
            .flattened()
            .iter()
            .find(|(l, _)| l.is_adjustment())
            .map(|(l, _)| l.id);
        assert!(adj.is_some(), "the adjustment layer must come back");
    }

    #[test]
    fn a_deeply_nested_tree_round_trips() {
        let mut d = Document::new(6, 6, Some(Rgba::WHITE)).unwrap();
        let outer = d.add_group("Outer").unwrap();
        let middle = d.add_group("Middle").unwrap();
        let leaf = d.add_empty_layer("Leaf").unwrap();
        d.layer_mut(leaf).unwrap().pixels.fill(Rgba::rgb(9, 9, 9));
        d.move_to_group(leaf, Some(middle)).unwrap();
        d.move_to_group(middle, Some(outer)).unwrap();

        let back = deserialize(&serialize(&d).unwrap()).unwrap();
        assert_eq!(back.layer_count(), 4);
        assert_eq!(
            back.layer(leaf).unwrap().pixels.get(0, 0),
            Rgba::rgb(9, 9, 9)
        );
        assert_eq!(back.composite().unwrap(), d.composite().unwrap());
    }

    #[test]
    fn a_project_round_trips_with_every_property_intact() {
        let d = rich_doc();
        let bytes = serialize(&d).unwrap();
        let back = deserialize(&bytes).unwrap();

        assert_eq!((back.width, back.height), (d.width, d.height));
        assert_eq!(back.layers.len(), d.layers.len());
        assert_eq!(back.active, d.active);
        assert_eq!(back.dither_seed, d.dither_seed);
        for (a, b) in d.layers.iter().zip(back.layers.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.name, b.name);
            assert_eq!(a.pixels, b.pixels, "pixels must survive exactly");
            assert_eq!(a.opacity, b.opacity);
            assert_eq!(a.blend, b.blend);
            assert_eq!(a.visible, b.visible);
            assert_eq!(a.locked, b.locked);
            assert_eq!(a.clipped, b.clipped);
            assert_eq!(a.mask, b.mask);
        }
        assert_eq!(back.selection, d.selection);
        assert_eq!(back.composite().unwrap(), d.composite().unwrap());
    }

    #[test]
    fn a_file_round_trips_through_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.sable");
        let d = rich_doc();
        save(&d, &p).unwrap();
        let back = load(&p).unwrap();
        assert_eq!(back.composite().unwrap(), d.composite().unwrap());
    }

    #[test]
    fn saving_does_not_disturb_ids_on_reload() {
        let d = rich_doc();
        let mut back = deserialize(&serialize(&d).unwrap()).unwrap();
        let existing: Vec<_> = back.layers.iter().map(|l| l.id).collect();
        let fresh = back.add_empty_layer("New").unwrap();
        assert!(
            !existing.contains(&fresh),
            "a reloaded project handed out a used id"
        );
    }

    #[test]
    fn rejects_a_file_that_is_not_a_project() {
        assert!(matches!(
            deserialize(b"not a sable file at all"),
            Err(IoError::NotAProject)
        ));
    }

    #[test]
    fn rejects_an_empty_file_without_panicking() {
        assert!(matches!(deserialize(b""), Err(IoError::Truncated)));
        assert!(matches!(deserialize(b"SABLEIMG"), Err(IoError::Truncated)));
    }

    #[test]
    fn rejects_a_future_version() {
        let mut bytes = serialize(&rich_doc()).unwrap();
        bytes[8..12].copy_from_slice(&999u32.to_le_bytes());
        assert!(matches!(
            deserialize(&bytes),
            Err(IoError::UnsupportedVersion(999))
        ));
    }

    #[test]
    fn truncation_anywhere_is_an_error_not_a_panic() {
        let bytes = serialize(&rich_doc()).unwrap();
        // Every prefix of a valid file must fail cleanly.
        for cut in 0..bytes.len() {
            let r = deserialize(&bytes[..cut]);
            assert!(
                r.is_err(),
                "a {cut}-byte prefix was accepted as a whole project"
            );
        }
    }

    #[test]
    fn a_lying_length_prefix_cannot_allocate_the_world() {
        let mut bytes = serialize(&rich_doc()).unwrap();
        // Claim the manifest is 4 GB long.
        bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(deserialize(&bytes), Err(IoError::Truncated)));
    }

    #[test]
    fn an_unknown_blend_mode_falls_back_to_normal() {
        let d = rich_doc();
        let bytes = serialize(&d);
        let mut bytes = bytes.unwrap();
        // Patch the manifest JSON in place: "multiply" -> "mxltiply".
        let needle = b"multiply";
        let pos = bytes
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap();
        bytes[pos + 1] = b'x';
        let back = deserialize(&bytes).unwrap();
        assert_eq!(back.layers[1].blend, BlendMode::Normal);
    }

    #[test]
    fn an_active_id_that_does_not_exist_falls_back() {
        let d = rich_doc();
        assert!(
            d.active.0 < 10,
            "this test patches a single-digit id in place"
        );
        let mut bytes = serialize(&d).unwrap();
        let needle = format!("\"active\":{}", d.active.0).into_bytes();
        let pos = bytes
            .windows(needle.len())
            .position(|w| w == needle)
            .expect("the manifest records the active id");
        // Same byte length, so every chunk header after it stays valid.
        let last = pos + needle.len() - 1;
        bytes[last] = b'9';
        assert!(
            d.layers.iter().all(|l| l.id.0 != 9),
            "9 must be an unused id"
        );

        let back = deserialize(&bytes).unwrap();
        assert!(
            back.layer(back.active).is_ok(),
            "the active layer must always exist"
        );
        assert_eq!(
            back.active, back.layers[0].id,
            "it falls back to the bottom layer"
        );
    }

    #[test]
    fn is_project_path_is_case_insensitive() {
        assert!(is_project_path(Path::new("a.SABLE")));
        assert!(is_project_path(Path::new("a.sable")));
        assert!(!is_project_path(Path::new("a.png")));
        assert!(
            !is_project_path(Path::new("sable")),
            "a bare name is not a project"
        );
    }
}
