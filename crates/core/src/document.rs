//! The document: a stack of layers, a selection, and the compositor.

use crate::adjust::Adjustment;
use crate::blend::blend_pixel;
use crate::color::Rgba;
use crate::layer::{Layer, LayerId, LayerKind};
use crate::pixmap::{source_over, Pixmap, PixmapError};
use crate::selection::{Mask, Rect, SelectionOp};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DocError {
    #[error("no layer with id {0}")]
    NoSuchLayer(LayerId),
    #[error("layer {0} is locked")]
    Locked(LayerId),
    #[error("a document must keep at least one layer")]
    LastLayer,
    #[error("layer {0} holds no pixels to edit")]
    NotRaster(LayerId),
    #[error("a group cannot be moved inside itself")]
    CircularGroup,
    #[error("there is no saved path {0}")]
    NoSuchPath(usize),
    #[error("layer {0} is not a text layer")]
    NotText(LayerId),
    #[error("there is no guide {0}")]
    NoSuchGuide(usize),
    #[error("a guide needs a finite position")]
    BadGuide,
    #[error("{0}")]
    Invalid(String),
    #[error("nothing is selected")]
    EmptySelection,
    #[error("merging needs at least two visible layers")]
    NothingToMerge,
    #[error("no layer is hidden")]
    NoHiddenLayers,
    #[error("that history state is a different size, so it cannot be painted from")]
    SourceMismatch,
    #[error(transparent)]
    Seam(#[from] crate::seam::SeamError),
    #[error(
        "content-aware scale needs plain pixel layers; rasterize shape and smart layers first"
    )]
    NeedsRaster,
    #[error("content-aware fill failed: {0}")]
    Inpaint(#[from] crate::inpaint::InpaintError),
    #[error(transparent)]
    Pixmap(#[from] PixmapError),
}

/// A ruler guide: a line across the whole canvas that tools snap to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    /// A vertical guide sits at an x position, a horizontal one at a y.
    pub vertical: bool,
    pub position: f32,
}

/// A whole editing document. This type is pure data plus pure functions: it
/// does no file access and knows nothing about the UI, which is what lets the
/// GUI, the CLI and the tests drive exactly the same engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub width: u32,
    pub height: u32,
    /// Bottom layer first, matching the drawing order (the Layers panel shows
    /// this list reversed, as Photoshop does).
    pub layers: Vec<Layer>,
    pub active: LayerId,
    /// `None` means "everything is editable".
    pub selection: Option<Mask>,
    /// Saved paths, as the Paths panel lists them. A path is geometry the
    /// document keeps; it paints nothing until it is filled, stroked, turned
    /// into a selection, or made into a shape layer.
    #[serde(default)]
    pub paths: Vec<crate::path::Path>,
    /// Which saved path is selected in the Paths panel.
    #[serde(default)]
    pub active_path: Option<usize>,
    /// Ruler guides. They are part of the document and its history, as in
    /// Photoshop, but never part of the picture.
    #[serde(default)]
    pub guides: Vec<Guide>,
    /// Saved layer arrangements (Layer Comps).
    #[serde(default)]
    pub comps: Vec<crate::regions::LayerComp>,
    /// Named regions that export as separate images.
    #[serde(default)]
    pub artboards: Vec<crate::regions::Region>,
    #[serde(default)]
    pub slices: Vec<crate::regions::Region>,
    next_id: u64,
    /// Seeds the Dissolve blend mode so a document renders identically every
    /// time it is opened.
    pub dither_seed: u64,
}

impl Document {
    /// A new document with one background layer.
    pub fn new(width: u32, height: u32, background: Option<Rgba>) -> Result<Self, PixmapError> {
        let pixels = match background {
            Some(c) => Pixmap::filled(width, height, c)?,
            None => Pixmap::new(width, height)?,
        };
        let id = LayerId(1);
        Ok(Self {
            width,
            height,
            layers: vec![Layer::new(id, "Background", pixels)],
            active: id,
            selection: None,
            next_id: 2,
            dither_seed: 0x5EED,
            paths: Vec::new(),
            active_path: None,
            guides: Vec::new(),
            comps: Vec::new(),
            artboards: Vec::new(),
            slices: Vec::new(),
        })
    }

    pub fn from_pixmap(pixels: Pixmap, name: impl Into<String>) -> Self {
        let (width, height) = (pixels.width(), pixels.height());
        let id = LayerId(1);
        Self {
            width,
            height,
            layers: vec![Layer::new(id, name, pixels)],
            active: id,
            selection: None,
            next_id: 2,
            dither_seed: 0x5EED,
            paths: Vec::new(),
            active_path: None,
            guides: Vec::new(),
            comps: Vec::new(),
            artboards: Vec::new(),
            slices: Vec::new(),
        }
    }

    /// Rebuilds a document from parts, as a loader does.
    ///
    /// Validates what a file cannot be trusted to get right: there must be at
    /// least one layer, every layer must match the canvas, and the active id
    /// must exist (it falls back to the bottom layer rather than leaving the
    /// editor pointing at nothing). Layer ids are reseeded so later edits
    /// cannot collide with ids the file already used.
    pub fn from_parts(
        width: u32,
        height: u32,
        layers: Vec<Layer>,
        active: LayerId,
        selection: Option<Mask>,
        dither_seed: u64,
    ) -> Result<Self, DocError> {
        Pixmap::new(width, height)?;
        if layers.is_empty() {
            return Err(DocError::LastLayer);
        }
        // Only raster layers carry canvas-sized pixels. Groups and
        // adjustment layers hold a placeholder the compositor never reads,
        // so checking their size would reject every valid file.
        fn check(layers: &[Layer], width: u32, height: u32) -> Result<(), DocError> {
            for l in layers {
                if l.kind.has_pixels() && (l.width() != width || l.height() != height) {
                    return Err(DocError::Pixmap(PixmapError::BadSize {
                        w: l.width(),
                        h: l.height(),
                        max: width.max(height),
                    }));
                }
                if let Some(c) = l.children() {
                    check(c, width, height)?;
                }
            }
            Ok(())
        }
        check(&layers, width, height)?;
        let fallback = layers[0].id;
        let mut doc = Self {
            width,
            height,
            layers,
            active: fallback,
            selection,
            paths: Vec::new(),
            active_path: None,
            guides: Vec::new(),
            comps: Vec::new(),
            artboards: Vec::new(),
            slices: Vec::new(),
            next_id: 1,
            dither_seed,
        };
        if doc.index_of(active).is_some() {
            doc.active = active;
        }
        doc.reseed_ids();
        Ok(doc)
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn alloc_id(&mut self) -> LayerId {
        let id = LayerId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Repairs `next_id` after loading a file, so a hand-edited or corrupt
    /// project can never hand out an id that is already in use.
    pub fn reseed_ids(&mut self) {
        fn deepest(layers: &[Layer]) -> u64 {
            layers
                .iter()
                .map(|l| l.id.0.max(l.children().map_or(0, deepest)))
                .max()
                .unwrap_or(0)
        }
        let max = deepest(&self.layers);
        self.next_id = self.next_id.max(max + 1);
    }

    /// The index of a layer within its own container, not a global index.
    pub fn index_of(&self, id: LayerId) -> Option<usize> {
        self.path_to(id).and_then(|p| p.last().copied())
    }

    /// The chain of indices from the top level down to `id`.
    ///
    /// Insert, remove and reorder all navigate with this rather than holding
    /// a borrow across the recursion, which keeps the whole tree walk safe.
    fn path_to(&self, id: LayerId) -> Option<Vec<usize>> {
        fn walk(layers: &[Layer], id: LayerId, prefix: &mut Vec<usize>) -> bool {
            for (i, l) in layers.iter().enumerate() {
                prefix.push(i);
                if l.id == id {
                    return true;
                }
                if let Some(c) = l.children() {
                    if walk(c, id, prefix) {
                        return true;
                    }
                }
                prefix.pop();
            }
            false
        }
        let mut path = Vec::new();
        walk(&self.layers, id, &mut path).then_some(path)
    }

    /// The container a layer lives in, and its index inside it.
    fn container_mut(&mut self, id: LayerId) -> Option<(&mut Vec<Layer>, usize)> {
        let path = self.path_to(id)?;
        let (last, parents) = path.split_last()?;
        let mut here = &mut self.layers;
        for &i in parents {
            here = here.get_mut(i)?.children_mut()?;
        }
        Some((here, *last))
    }

    pub fn layer(&self, id: LayerId) -> Result<&Layer, DocError> {
        fn walk(layers: &[Layer], id: LayerId) -> Option<&Layer> {
            for l in layers {
                if l.id == id {
                    return Some(l);
                }
                if let Some(found) = l.children().and_then(|c| walk(c, id)) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.layers, id).ok_or(DocError::NoSuchLayer(id))
    }

    pub fn layer_mut(&mut self, id: LayerId) -> Result<&mut Layer, DocError> {
        let path = self.path_to(id).ok_or(DocError::NoSuchLayer(id))?;
        let (last, parents) = path.split_last().ok_or(DocError::NoSuchLayer(id))?;
        let mut here = &mut self.layers;
        for &i in parents {
            here = here
                .get_mut(i)
                .and_then(|l| l.children_mut())
                .ok_or(DocError::NoSuchLayer(id))?;
        }
        here.get_mut(*last).ok_or(DocError::NoSuchLayer(id))
    }

    /// Every layer with its nesting depth, top of the stack first: the order
    /// the Layers panel draws. Collapsed groups hide their contents.
    pub fn flattened(&self) -> Vec<(&Layer, usize)> {
        fn walk<'a>(layers: &'a [Layer], depth: usize, out: &mut Vec<(&'a Layer, usize)>) {
            for l in layers.iter().rev() {
                out.push((l, depth));
                let collapsed = matches!(
                    &l.kind,
                    LayerKind::Group {
                        collapsed: true,
                        ..
                    }
                );
                if !collapsed {
                    if let Some(c) = l.children() {
                        walk(c, depth + 1, out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.layers, 0, &mut out);
        out
    }

    /// Total number of layers, counting the contents of groups.
    pub fn layer_count(&self) -> usize {
        fn walk(layers: &[Layer]) -> usize {
            layers
                .iter()
                .map(|l| 1 + l.children().map_or(0, walk))
                .sum()
        }
        walk(&self.layers)
    }

    /// True when `ancestor` contains `id` somewhere below it.
    fn contains_layer(&self, ancestor: LayerId, id: LayerId) -> bool {
        fn walk(layers: &[Layer], id: LayerId) -> bool {
            layers
                .iter()
                .any(|l| l.id == id || l.children().is_some_and(|c| walk(c, id)))
        }
        self.layer(ancestor)
            .ok()
            .and_then(|l| l.children())
            .is_some_and(|c| walk(c, id))
    }

    /// The active layer, checked for the lock flag. Every destructive edit goes
    /// through this, so the lock is enforced in one place.
    pub fn active_layer_mut(&mut self) -> Result<&mut Layer, DocError> {
        let id = self.active;
        let l = self.layer_mut(id)?;
        if l.locked {
            return Err(DocError::Locked(id));
        }
        Ok(l)
    }

    pub fn active_layer(&self) -> Result<&Layer, DocError> {
        self.layer(self.active)
    }

    /// The active layer, checked for the lock *and* for actually holding
    /// pixels. Every painting operation goes through this, so a brush stroke
    /// aimed at an adjustment layer is refused rather than quietly writing
    /// into a placeholder buffer.
    pub fn active_raster_mut(&mut self) -> Result<&mut Layer, DocError> {
        let id = self.active;
        let l = self.layer_mut(id)?;
        if l.locked {
            return Err(DocError::Locked(id));
        }
        if !l.kind.has_pixels() {
            return Err(DocError::NotRaster(id));
        }
        Ok(l)
    }

    // --- layer stack ------------------------------------------------------

    /// Inserts a layer directly above `above` (or on top when `None`), makes it
    /// active and returns its id.
    pub fn add_layer(&mut self, mut layer: Layer, above: Option<LayerId>) -> LayerId {
        layer.id = self.alloc_id();
        let id = layer.id;
        match above.and_then(|a| self.container_mut(a)) {
            Some((container, i)) => container.insert(i + 1, layer),
            None => self.layers.push(layer),
        }
        self.active = id;
        id
    }

    pub fn add_empty_layer(&mut self, name: impl Into<String>) -> Result<LayerId, DocError> {
        let l = Layer::empty(LayerId(0), name, self.width, self.height)?;
        let above = self.active;
        Ok(self.add_layer(l, Some(above)))
    }

    /// Adds a non-destructive adjustment above the active layer.
    pub fn add_adjustment_layer(&mut self, adjustment: Adjustment) -> Result<LayerId, DocError> {
        let l = Layer::adjustment(LayerId(0), adjustment);
        let above = self.active;
        Ok(self.add_layer(l, Some(above)))
    }

    /// Turns a layer into a smart object, keeping its pixels as the source.
    ///
    /// Only a raster layer can become one: a group or an adjustment has no
    /// pixels of its own to keep, and a shape layer is already resolution
    /// independent.
    pub fn convert_to_smart(&mut self, id: LayerId) -> Result<(), DocError> {
        let layer = self.layer_mut(id)?;
        if layer.is_smart() {
            return Ok(());
        }
        if !layer.kind.has_pixels() {
            return Err(DocError::NotRaster(id));
        }
        let taken = std::mem::replace(layer, Layer::new(LayerId(0), "", Pixmap::new(1, 1)?));
        *layer = taken.into_smart();
        Ok(())
    }

    /// Adds a vector shape layer above the active layer.
    pub fn add_shape_layer(
        &mut self,
        name: impl Into<String>,
        path: crate::path::Path,
        fill: Option<Rgba>,
        stroke: Option<crate::layer::ShapeStroke>,
    ) -> Result<LayerId, DocError> {
        let l = Layer::shape(
            LayerId(0),
            name,
            path,
            fill,
            stroke,
            self.width,
            self.height,
        )?;
        let above = self.active;
        Ok(self.add_layer(l, Some(above)))
    }

    /// Saves a path under the Paths panel and selects it.
    pub fn add_path(&mut self, path: crate::path::Path) -> usize {
        self.paths.push(path);
        let i = self.paths.len() - 1;
        self.active_path = Some(i);
        i
    }

    /// Removes a saved path, keeping the selection pointing somewhere sane.
    pub fn remove_path(&mut self, index: usize) -> Result<crate::path::Path, DocError> {
        if index >= self.paths.len() {
            return Err(DocError::NoSuchPath(index));
        }
        let removed = self.paths.remove(index);
        self.active_path = if self.paths.is_empty() {
            None
        } else {
            Some(index.min(self.paths.len() - 1))
        };
        Ok(removed)
    }

    pub fn path_at(&self, index: usize) -> Result<&crate::path::Path, DocError> {
        self.paths.get(index).ok_or(DocError::NoSuchPath(index))
    }

    /// Replaces the document selection with the interior of a path.
    pub fn path_to_selection(&mut self, index: usize) -> Result<(), DocError> {
        let path = self.path_at(index)?.clone();
        let mask = path.fill_mask(self.width, self.height)?;
        self.selection = (!mask.is_empty()).then_some(mask);
        Ok(())
    }

    /// Fills a path's interior on the active raster layer.
    pub fn fill_path(&mut self, index: usize, colour: Rgba) -> Result<(), DocError> {
        let path = self.path_at(index)?.clone();
        let (w, h) = (self.width, self.height);
        let mask = path.fill_mask(w, h)?;
        self.paint_masked(&mask, colour)
    }

    /// Strokes a path on the active raster layer.
    pub fn stroke_path(&mut self, index: usize, colour: Rgba, width: f32) -> Result<(), DocError> {
        let path = self.path_at(index)?.clone();
        let (w, h) = (self.width, self.height);
        let mask = path.stroke_mask(w, h, width)?;
        self.paint_masked(&mask, colour)
    }

    /// Lays `colour` onto the active raster layer through `mask`, respecting
    /// the document selection.
    fn paint_masked(&mut self, mask: &Mask, colour: Rgba) -> Result<(), DocError> {
        let selection = self.selection.clone();
        let layer = self.active_raster_mut()?;
        let (w, h) = (layer.pixels.width() as i64, layer.pixels.height() as i64);
        for y in 0..h {
            for x in 0..w {
                let mut cover = mask.get(x, y) as u16;
                if cover == 0 {
                    continue;
                }
                if let Some(sel) = &selection {
                    cover = cover * sel.get(x, y) as u16 / 255;
                    if cover == 0 {
                        continue;
                    }
                }
                let mut src = colour;
                src.a = ((colour.a as u16 * cover) / 255) as u8;
                let under = layer.pixels.get(x, y);
                layer
                    .pixels
                    .set(x, y, crate::layer::source_over_pub(src, under));
            }
        }
        Ok(())
    }

    /// Adds an empty group above the active layer.
    pub fn add_group(&mut self, name: impl Into<String>) -> Result<LayerId, DocError> {
        let l = Layer::group(LayerId(0), name);
        let above = self.active;
        Ok(self.add_layer(l, Some(above)))
    }

    /// Moves a layer into a group, or back out to the top level.
    ///
    /// Refuses to put a group inside itself, which would make the tree
    /// unreachable and loop the compositor.
    pub fn move_to_group(&mut self, id: LayerId, group: Option<LayerId>) -> Result<(), DocError> {
        if let Some(g) = group {
            if g == id || self.contains_layer(id, g) {
                return Err(DocError::CircularGroup);
            }
            if !self.layer(g)?.is_group() {
                return Err(DocError::NoSuchLayer(g));
            }
        }
        let depth = self
            .path_to(id)
            .map(|p| p.len())
            .ok_or(DocError::NoSuchLayer(id))?;
        if depth == 1 && self.layers.len() <= 1 {
            return Err(DocError::LastLayer);
        }
        let (container, i) = self.container_mut(id).ok_or(DocError::NoSuchLayer(id))?;
        let layer = container.remove(i);
        match group {
            Some(g) => {
                let target = self.layer_mut(g)?;
                target
                    .children_mut()
                    .ok_or(DocError::NoSuchLayer(g))?
                    .push(layer);
            }
            None => self.layers.push(layer),
        }
        Ok(())
    }

    pub fn duplicate_layer(&mut self, id: LayerId) -> Result<LayerId, DocError> {
        let mut copy = self.layer(id)?.clone();
        copy.name = format!("{} copy", copy.name);
        Ok(self.add_layer(copy, Some(id)))
    }

    pub fn remove_layer(&mut self, id: LayerId) -> Result<Layer, DocError> {
        // A document must keep one layer at the top level. Emptying a group
        // is fine: the group itself is still there.
        let depth = self
            .path_to(id)
            .map(|p| p.len())
            .ok_or(DocError::NoSuchLayer(id))?;
        if depth == 1 && self.layers.len() <= 1 {
            return Err(DocError::LastLayer);
        }
        let (container, i) = self.container_mut(id).ok_or(DocError::NoSuchLayer(id))?;
        let removed = container.remove(i);
        if self.active == id {
            // Select a neighbour that still exists, preferring the one that
            // took this layer's place.
            self.active = self
                .flattened()
                .first()
                .map(|(l, _)| l.id)
                .unwrap_or(LayerId(0));
        }
        Ok(removed)
    }

    /// Moves a layer by `delta` places in the stack. Positive is up (towards
    /// the viewer). Clamps at the ends rather than failing.
    pub fn reorder_layer(&mut self, id: LayerId, delta: i32) -> Result<(), DocError> {
        let (container, i) = self.container_mut(id).ok_or(DocError::NoSuchLayer(id))?;
        let j = (i as i32 + delta).clamp(0, container.len() as i32 - 1) as usize;
        let l = container.remove(i);
        container.insert(j, l);
        Ok(())
    }

    /// Merges a layer into the one below it, respecting blend mode and opacity.
    pub fn merge_down(&mut self, id: LayerId) -> Result<(), DocError> {
        let i = self.index_of(id).ok_or(DocError::NoSuchLayer(id))?;
        if i == 0 {
            return Err(DocError::LastLayer);
        }
        if self.layers[i - 1].locked {
            return Err(DocError::Locked(self.layers[i - 1].id));
        }
        let top = self.layers.remove(i);
        let seed = self.dither_seed;
        let below = &mut self.layers[i - 1];
        if top.visible {
            for y in 0..self.height as i64 {
                for x in 0..self.width as i64 {
                    let s = top.composited_pixel(x, y);
                    let d = below.composited_pixel(x, y);
                    below
                        .pixels
                        .set(x, y, blend_pixel(top.blend, s, d, x, y, seed));
                }
            }
            // The blend above already applied the lower layer's mask and
            // opacity, so reset them to avoid applying them twice.
            below.mask = None;
            below.opacity = 1.0;
        }
        self.active = below.id;
        Ok(())
    }

    /// Adds a layer on top holding what is visible now, leaving every layer
    /// as it was. Photoshop's Stamp Visible.
    pub fn stamp_visible(&mut self) -> Result<LayerId, DocError> {
        let stamp = self.composite_with(None)?;
        let layer = Layer::new(LayerId(0), "Stamp", stamp);
        Ok(self.add_layer(layer, None))
    }

    /// Joins every visible top-level layer into one, at the lowest of their
    /// places, and leaves hidden layers alone.
    pub fn merge_visible(&mut self) -> Result<(), DocError> {
        let visible: Vec<usize> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.visible)
            .map(|(i, _)| i)
            .collect();
        if visible.len() < 2 {
            return Err(DocError::NothingToMerge);
        }
        let merged = self.composite_with(None)?;
        let id = self.alloc_id();
        for &i in visible.iter().rev() {
            self.layers.remove(i);
        }
        self.layers
            .insert(visible[0], Layer::new(id, "Merged", merged));
        self.active = id;
        Ok(())
    }

    /// Removes every hidden top-level layer. Refuses when that would leave
    /// the document with none.
    pub fn delete_hidden_layers(&mut self) -> Result<(), DocError> {
        let hidden = self.layers.iter().filter(|l| !l.visible).count();
        if hidden == 0 {
            return Err(DocError::NoHiddenLayers);
        }
        if hidden == self.layers.len() {
            return Err(DocError::LastLayer);
        }
        self.layers.retain(|l| l.visible);
        if self.layer(self.active).is_err() {
            self.active = self.layers.last().map(|l| l.id).unwrap_or(LayerId(0));
        }
        Ok(())
    }

    /// Puts the selected pixels of the active layer on a new layer above it.
    /// With `cut`, they are also removed from the original.
    pub fn layer_via_selection(&mut self, cut: bool) -> Result<LayerId, DocError> {
        let sel = self.selection.clone().ok_or(DocError::EmptySelection)?;
        let src_id = self.active;
        let src = self.layer(src_id)?;
        if !matches!(src.kind, crate::layer::LayerKind::Raster) {
            return Err(DocError::NotRaster(src_id));
        }
        if cut && src.locked {
            return Err(DocError::Locked(src_id));
        }
        let b = sel.bounds().ok_or(DocError::EmptySelection)?;
        let mut lifted = Pixmap::new(self.width, self.height)?;
        for y in b.y..b.bottom() {
            for x in b.x..b.right() {
                let cov = sel.get(x, y) as u32;
                if cov == 0 {
                    continue;
                }
                let c = src.pixels.get(x, y);
                lifted.set(
                    x,
                    y,
                    Rgba {
                        a: (c.a as u32 * cov / 255) as u8,
                        ..c
                    },
                );
            }
        }
        let name = if cut {
            "Layer via Cut"
        } else {
            "Layer via Copy"
        };
        if cut {
            let layer = self.layer_mut(src_id)?;
            for y in b.y..b.bottom() {
                for x in b.x..b.right() {
                    let cov = sel.get(x, y) as u32;
                    if cov > 0 {
                        let c = layer.pixels.get(x, y);
                        layer.pixels.set(
                            x,
                            y,
                            Rgba {
                                a: (c.a as u32 * (255 - cov) / 255) as u8,
                                ..c
                            },
                        );
                    }
                }
            }
        }
        Ok(self.add_layer(Layer::new(LayerId(0), name, lifted), Some(src_id)))
    }

    /// Replaces the whole stack with a single flattened layer.
    pub fn flatten(&mut self, background: Option<Rgba>) -> Result<(), DocError> {
        let flat = self.composite_with(background)?;
        let id = self.alloc_id();
        self.layers = vec![Layer::new(id, "Background", flat)];
        self.active = id;
        Ok(())
    }

    // --- selection --------------------------------------------------------

    pub fn set_selection(&mut self, mask: Mask, op: SelectionOp) {
        match (&mut self.selection, op) {
            (Some(existing), op) if op != SelectionOp::Replace => existing.combine(&mask, op),
            _ => self.selection = Some(mask),
        }
        // A selection that ended up empty is the same as no selection, and
        // treating it as "everything" is what a user expects after a stray
        // click with the marquee.
        if self.selection.as_ref().is_some_and(|m| m.is_empty()) {
            self.selection = None;
        }
    }

    pub fn select_all(&mut self) -> Result<(), DocError> {
        self.selection = Some(Mask::new(self.width, self.height, 255)?);
        Ok(())
    }

    pub fn deselect(&mut self) {
        self.selection = None;
    }

    pub fn invert_selection(&mut self) -> Result<(), DocError> {
        match &mut self.selection {
            Some(m) => {
                m.invert();
                if m.is_empty() {
                    self.selection = None;
                }
            }
            // Inverting "everything" gives nothing, which is a no-op worth
            // reporting rather than silently clearing the canvas.
            None => return Err(DocError::EmptySelection),
        }
        Ok(())
    }

    /// Coverage at a pixel: 1.0 when nothing is selected.
    #[inline]
    pub fn coverage(&self, x: i64, y: i64) -> f32 {
        match &self.selection {
            None => 1.0,
            Some(m) => m.get(x, y) as f32 / 255.0,
        }
    }

    /// The region an edit can touch: the selection's bounds, or the whole
    /// canvas. Tools use this to avoid walking every pixel.
    pub fn edit_bounds(&self) -> Rect {
        self.selection
            .as_ref()
            .and_then(|m| m.bounds())
            .map(|b| b.intersect(&self.bounds()))
            .unwrap_or_else(|| self.bounds())
    }

    // --- compositing ------------------------------------------------------

    /// Flattens every visible layer to one pixmap over transparency.
    pub fn composite(&self) -> Result<Pixmap, DocError> {
        self.composite_with(None)
    }

    /// Flattens over an optional opaque background (used for JPEG export,
    /// which has no alpha channel).
    pub fn composite_with(&self, background: Option<Rgba>) -> Result<Pixmap, DocError> {
        let base = match background {
            Some(c) => Pixmap::filled(self.width, self.height, c)?,
            None => Pixmap::new(self.width, self.height)?,
        };
        self.composite_stack(&self.layers, base)
    }

    /// Composites one list of layers over `out`, bottom first.
    ///
    /// Groups recurse into their own buffer so their blend mode and opacity
    /// apply to the group as a whole, and adjustment layers re-colour what
    /// has accumulated beneath them rather than drawing anything.
    fn composite_stack(&self, layers: &[Layer], mut out: Pixmap) -> Result<Pixmap, DocError> {
        for (i, layer) in layers.iter().enumerate() {
            if !layer.visible || layer.opacity <= 0.0 {
                continue;
            }
            let opacity = layer.opacity.clamp(0.0, 1.0);
            // A clipped layer only acts where its base layer has alpha. The
            // base is the nearest sibling below that is not itself clipped.
            let clip = if layer.clipped {
                Self::clip_base(layers, i).map(|b| layers[b].rendered())
            } else {
                None
            };

            match &layer.kind {
                LayerKind::Adjustment { adjustment } => {
                    let mask = layer.combined_mask(self.width, self.height);
                    let mask = mask.as_deref();
                    adjustment.apply_masked(&mut out, |x, y| {
                        let m = mask.map_or(1.0, |m| m.get(x, y) as f32 / 255.0);
                        let c = clip.as_ref().map_or(1.0, |b| b.get(x, y).a as f32 / 255.0);
                        m * opacity * c
                    });
                }
                LayerKind::Group { children, .. } => {
                    let inner =
                        self.composite_stack(children, Pixmap::new(self.width, self.height)?)?;
                    // The group's own mask and opacity apply to the result.
                    let mask = layer.combined_mask(self.width, self.height);
                    let mask = mask.as_deref();
                    for y in 0..self.height as i64 {
                        for x in 0..self.width as i64 {
                            let mut s = inner.get(x, y);
                            if s.a == 0 {
                                continue;
                            }
                            let m = mask.map_or(1.0, |m| m.get(x, y) as f32 / 255.0);
                            let c = clip.as_ref().map_or(1.0, |b| b.get(x, y).a as f32 / 255.0);
                            s.a = crate::color::to_u8(s.a as f32 * m * opacity * c);
                            if s.a == 0 {
                                continue;
                            }
                            let d = out.get(x, y);
                            out.set(x, y, blend_pixel(layer.blend, s, d, x, y, self.dither_seed));
                        }
                    }
                }
                // Shape and smart layers composite from their rendered
                // cache, so they behave exactly as a raster layer does from
                // here on.
                LayerKind::Raster | LayerKind::Shape { .. } | LayerKind::Smart { .. } => {
                    let rendered = layer.rendered();
                    let w = self.width as usize;
                    let (blend, seed) = (layer.blend, self.dither_seed);
                    let clip = clip.as_ref();
                    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
                        let y = y as i64;
                        for x in 0..w as i64 {
                            let mut s = rendered.get(x, y);
                            if s.a == 0 {
                                continue;
                            }
                            let c = clip.map_or(1.0, |b| b.get(x, y).a as f32 / 255.0);
                            if c <= 0.0 {
                                continue;
                            }
                            s.a = crate::color::to_u8(s.a as f32 * opacity * c);
                            if s.a == 0 {
                                continue;
                            }
                            let i = x as usize * 4;
                            let d = Rgba::new(row[i], row[i + 1], row[i + 2], row[i + 3]);
                            let px = blend_pixel(blend, s, d, x, y, seed);
                            row[i..i + 4].copy_from_slice(&px.to_array());
                        }
                    });
                }
            }
        }
        Ok(out)
    }

    fn clip_base(layers: &[Layer], i: usize) -> Option<usize> {
        (0..i).rev().find(|&j| !layers[j].clipped)
    }

    /// Composites a thumbnail at most `max_side` across. Panels call this
    /// rather than scaling a full-size composite.
    pub fn thumbnail(&self, max_side: u32) -> Result<Pixmap, DocError> {
        let flat = self.composite()?;
        let scale = (max_side as f32 / self.width.max(self.height) as f32).min(1.0);
        let w = ((self.width as f32 * scale).round() as u32).max(1);
        let h = ((self.height as f32 * scale).round() as u32).max(1);
        Ok(flat.resized(w, h)?)
    }

    // --- whole-document transforms ----------------------------------------

    /// Resamples the document and every layer.
    pub fn resize(&mut self, w: u32, h: u32) -> Result<(), DocError> {
        Pixmap::new(w, h)?; // validate before mutating anything
        fn walk(layers: &mut [Layer], w: u32, h: u32) -> Result<(), PixmapError> {
            for l in layers.iter_mut() {
                if l.kind.has_pixels() {
                    l.resize_to(w, h)?;
                } else if let Some(c) = l.children_mut() {
                    walk(c, w, h)?;
                }
            }
            Ok(())
        }
        walk(&mut self.layers, w, h)?;
        self.width = w;
        self.height = h;
        self.selection = None;
        Ok(())
    }

    /// Changes the canvas size without resampling. `offset` positions the old
    /// content inside the new canvas.
    pub fn resize_canvas(&mut self, w: u32, h: u32, offset: (i64, i64)) -> Result<(), DocError> {
        Pixmap::new(w, h)?;
        fn walk(
            layers: &mut [Layer],
            w: u32,
            h: u32,
            offset: (i64, i64),
        ) -> Result<(), PixmapError> {
            for l in layers.iter_mut() {
                if l.kind.has_pixels() {
                    let mut np = Pixmap::new(w, h)?;
                    np.draw_over(&l.pixels, offset.0, offset.1, 1.0);
                    l.pixels = np;
                }
                if let Some(m) = &l.mask {
                    let mut nm = Mask::new(w, h, 0)?;
                    for y in 0..m.height() as i64 {
                        for x in 0..m.width() as i64 {
                            nm.set(x + offset.0, y + offset.1, m.get(x, y));
                        }
                    }
                    l.mask = Some(nm);
                }
                if let Some(c) = l.children_mut() {
                    walk(c, w, h, offset)?;
                }
            }
            Ok(())
        }
        walk(&mut self.layers, w, h, offset)?;
        self.width = w;
        self.height = h;
        self.selection = None;
        Ok(())
    }

    pub fn crop(&mut self, r: Rect) -> Result<(), DocError> {
        let r = r.intersect(&self.bounds());
        if r.is_empty() {
            return Err(DocError::Pixmap(PixmapError::BadSize {
                w: r.w,
                h: r.h,
                max: 0,
            }));
        }
        self.resize_canvas(r.w, r.h, (-r.x, -r.y))
    }

    /// The box around everything that differs from the corner pixel of the
    /// flattened image: what Image > Trim keeps. `None` when the image is one
    /// flat colour, where there is nothing to keep.
    pub fn content_bounds(&self) -> Option<crate::selection::Rect> {
        let flat = self.composite().ok()?;
        let edge = flat.get(0, 0);
        let (w, h) = (flat.width() as i64, flat.height() as i64);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1i64, -1i64);
        for y in 0..h {
            for x in 0..w {
                if flat.get(x, y) != edge {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x1 >= 0).then(|| {
            crate::selection::Rect::new(x0, y0, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32)
        })
    }

    /// Content-aware scale: shrinks to `w` x `h` by removing the least
    /// interesting seams of the flattened picture from every layer alike, so
    /// the layers stay registered with one another.
    pub fn content_aware_scale(&mut self, w: u32, h: u32) -> Result<(), DocError> {
        use crate::seam;
        if w == 0 || h == 0 {
            return Err(seam::SeamError::Empty.into());
        }
        if w > self.width || h > self.height {
            return Err(seam::SeamError::CannotGrow.into());
        }
        fn only_raster(layers: &[Layer]) -> bool {
            layers.iter().all(|l| {
                let own = matches!(
                    l.kind,
                    LayerKind::Raster | LayerKind::Group { .. } | LayerKind::Adjustment { .. }
                );
                own && l.children().is_none_or(only_raster)
            })
        }
        if !only_raster(&self.layers) {
            return Err(DocError::NeedsRaster);
        }
        // Work on a copy so a failure part way leaves the document untouched.
        let mut work = self.clone();
        let transpose = |work: &mut Document| -> Result<(), DocError> {
            fn walk(layers: &mut [Layer]) {
                for l in layers.iter_mut() {
                    if l.kind.has_pixels() {
                        let mut t = Pixmap::new(l.pixels.height(), l.pixels.width()).unwrap();
                        for y in 0..l.pixels.height() as i64 {
                            for x in 0..l.pixels.width() as i64 {
                                t.set(y, x, l.pixels.get(x, y));
                            }
                        }
                        l.pixels = t;
                    }
                    if let Some(m) = &l.mask {
                        let mut t = Mask::new(m.height(), m.width(), 0).unwrap();
                        for y in 0..m.height() as i64 {
                            for x in 0..m.width() as i64 {
                                t.set(y, x, m.get(x, y));
                            }
                        }
                        l.mask = Some(t);
                    }
                    if let Some(c) = l.children_mut() {
                        walk(c);
                    }
                }
            }
            walk(&mut work.layers);
            std::mem::swap(&mut work.width, &mut work.height);
            Ok(())
        };
        let strip = |work: &mut Document| -> Result<(), DocError> {
            let flat = work.composite()?;
            let seam = seam::vertical_seam(&flat);
            fn walk(layers: &mut [Layer], seam: &[u32]) {
                for l in layers.iter_mut() {
                    if l.kind.has_pixels() {
                        l.pixels = seam::remove_vertical_seam(&l.pixels, seam);
                    }
                    if let Some(m) = &l.mask {
                        let (mw, mh) = (m.width(), m.height());
                        if mw > 1 && seam.len() == mh as usize {
                            let mut nm = Mask::new(mw - 1, mh, 0).unwrap();
                            for y in 0..mh as i64 {
                                let cut = i64::from(seam[y as usize]).min(i64::from(mw) - 1);
                                for x in 0..i64::from(mw) - 1 {
                                    let sx = if x >= cut { x + 1 } else { x };
                                    nm.set(x, y, m.get(sx, y));
                                }
                            }
                            l.mask = Some(nm);
                        }
                    }
                    if let Some(c) = l.children_mut() {
                        walk(c, seam);
                    }
                }
            }
            walk(&mut work.layers, &seam);
            work.width -= 1;
            Ok(())
        };
        while work.width > w {
            strip(&mut work)?;
        }
        if work.height > h {
            transpose(&mut work)?;
            while work.width > h {
                strip(&mut work)?;
            }
            transpose(&mut work)?;
        }
        work.selection = None;
        *self = work;
        Ok(())
    }

    /// Moves a point onto the nearest guide on each axis, if one is within
    /// `tolerance` document pixels.
    pub fn snap_point(&self, p: (f32, f32), tolerance: f32) -> (f32, f32) {
        let near = |vertical: bool, v: f32| {
            self.guides
                .iter()
                .filter(|g| g.vertical == vertical && (g.position - v).abs() <= tolerance)
                .min_by(|a, b| (a.position - v).abs().total_cmp(&(b.position - v).abs()))
                .map_or(v, |g| g.position)
        };
        (near(true, p.0), near(false, p.1))
    }

    /// Crops to the current selection's bounding box.
    pub fn crop_to_selection(&mut self) -> Result<(), DocError> {
        let b = self
            .selection
            .as_ref()
            .and_then(|m| m.bounds())
            .ok_or(DocError::EmptySelection)?;
        self.crop(b)
    }

    pub fn flip(&mut self, horizontal: bool) {
        fn walk(layers: &mut [Layer], horizontal: bool) {
            for l in layers.iter_mut() {
                if l.kind.has_pixels() {
                    l.pixels = if horizontal {
                        l.pixels.flipped_horizontal()
                    } else {
                        l.pixels.flipped_vertical()
                    };
                }
                if let Some(c) = l.children_mut() {
                    walk(c, horizontal);
                }
            }
        }
        walk(&mut self.layers, horizontal);
        self.selection = None;
    }

    pub fn rotate_quarter(&mut self, turns: i32) {
        fn walk(layers: &mut [Layer], turns: i32) {
            for l in layers.iter_mut() {
                if l.kind.has_pixels() {
                    l.pixels = l.pixels.rotated_quarter(turns);
                }
                // A mask would need the same rotation; dropping it beats
                // leaving it out of step with the pixels it masks.
                l.mask = None;
                if let Some(c) = l.children_mut() {
                    walk(c, turns);
                }
            }
        }
        walk(&mut self.layers, turns);
        if turns.rem_euclid(2) == 1 {
            std::mem::swap(&mut self.width, &mut self.height);
        }
        self.selection = None;
    }

    // --- pixel edits ------------------------------------------------------

    /// Fills the selection (or the whole layer) on the active layer.
    pub fn fill(&mut self, color: Rgba) -> Result<(), DocError> {
        let bounds = self.edit_bounds();
        let cov: Vec<f32> = self.coverage_rows(&bounds);
        let layer = self.active_raster_mut()?;
        let mut i = 0;
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                let c = cov[i];
                i += 1;
                if c <= 0.0 {
                    continue;
                }
                let mut src = color;
                src.a = crate::color::to_u8(color.a as f32 * c);
                let d = layer.pixels.get(x, y);
                layer.pixels.set(x, y, source_over(src, d));
            }
        }
        Ok(())
    }

    /// Clears the selection (or the whole layer) to transparency.
    pub fn clear(&mut self) -> Result<(), DocError> {
        let bounds = self.edit_bounds();
        let cov = self.coverage_rows(&bounds);
        let layer = self.active_raster_mut()?;
        let mut i = 0;
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                let c = cov[i];
                i += 1;
                if c <= 0.0 {
                    continue;
                }
                let mut p = layer.pixels.get(x, y);
                p.a = crate::color::to_u8(p.a as f32 * (1.0 - c));
                layer.pixels.set(x, y, p);
            }
        }
        Ok(())
    }

    /// Copies the selected pixels of the active layer, with the selection used
    /// as alpha. Returns the patch and where it came from.
    pub fn copy_selection(&self) -> Result<(Pixmap, Rect), DocError> {
        let layer = self.active_layer()?;
        let b = self.edit_bounds();
        if b.is_empty() {
            return Err(DocError::EmptySelection);
        }
        let mut out = Pixmap::new(b.w, b.h)?;
        for y in 0..b.h as i64 {
            for x in 0..b.w as i64 {
                let (sx, sy) = (b.x + x, b.y + y);
                let mut p = layer.pixels.get(sx, sy);
                p.a = crate::color::to_u8(p.a as f32 * self.coverage(sx, sy));
                out.set(x, y, p);
            }
        }
        Ok((out, b))
    }

    /// Pastes a patch as a new layer.
    pub fn paste_as_layer(&mut self, patch: &Pixmap, at: (i64, i64)) -> Result<LayerId, DocError> {
        let mut px = Pixmap::new(self.width, self.height)?;
        px.draw_over(patch, at.0, at.1, 1.0);
        let l = Layer::new(LayerId(0), "Pasted", px);
        let above = self.active;
        Ok(self.add_layer(l, Some(above)))
    }

    /// Moves the active layer's pixels by `(dx, dy)`.
    ///
    /// With a selection active only the selected pixels move, and the area
    /// they came from is cleared, which is what the move tool does in every
    /// editor. The selection travels with them.
    pub fn translate_active(&mut self, dx: i64, dy: i64) -> Result<(), DocError> {
        if dx == 0 && dy == 0 {
            return Ok(());
        }
        let (w, h) = (self.width, self.height);
        let has_selection = self.selection.is_some();
        let cut = if has_selection {
            // Lift the selected pixels before the layer is borrowed mutably.
            let layer = self.active_layer()?;
            let mut patch = Pixmap::new(w, h)?;
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let c = self.coverage(x, y);
                    if c <= 0.0 {
                        continue;
                    }
                    let mut p = layer.pixels.get(x, y);
                    p.a = crate::color::to_u8(p.a as f32 * c);
                    patch.set(x, y, p);
                }
            }
            Some(patch)
        } else {
            None
        };

        match cut {
            None => {
                let layer = self.active_layer_mut()?;
                let mut moved = Pixmap::new(w, h)?;
                moved.draw_over(&layer.pixels, dx, dy, 1.0);
                layer.pixels = moved;
            }
            Some(patch) => {
                self.clear()?; // respects the lock and the selection
                let layer = self.active_layer_mut()?;
                layer.pixels.draw_over(&patch, dx, dy, 1.0);
            }
        }

        if let Some(m) = &self.selection {
            let mut nm = Mask::new(w, h, 0)?;
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let v = m.get(x, y);
                    if v > 0 {
                        nm.set(x + dx, y + dy, v);
                    }
                }
            }
            self.selection = if nm.is_empty() { None } else { Some(nm) };
        }
        Ok(())
    }

    /// Applies a free transform to the active layer.
    ///
    /// With a selection active only the selected pixels are transformed, and
    /// the area they came from is cleared, which is what Free Transform does
    /// to a floating selection.
    pub fn transform_active(&mut self, t: &crate::transform::Transform) -> Result<(), DocError> {
        if t.is_identity() {
            return Ok(());
        }
        let (w, h) = (self.width, self.height);
        let has_selection = self.selection.is_some();

        let patch = if has_selection {
            let layer = self.active_layer()?;
            let mut p = Pixmap::new(w, h)?;
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let c = self.coverage(x, y);
                    if c <= 0.0 {
                        continue;
                    }
                    let mut px = layer.pixels.get(x, y);
                    px.a = crate::color::to_u8(px.a as f32 * c);
                    p.set(x, y, px);
                }
            }
            Some(p)
        } else {
            None
        };

        match patch {
            None => {
                let layer = self.active_layer_mut()?;
                // A smart object re-renders from its untouched source, so
                // this transform composes with the ones before it rather
                // than resampling an already-resampled image.
                if layer.transform_smart(&t.matrix()) {
                    layer.mask = None;
                    return Ok(());
                }
                layer.pixels = crate::transform::transform_pixmap(&layer.pixels, t);
                // A mask would need the same transform; dropping it is better
                // than leaving it out of step with the pixels it masks.
                layer.mask = None;
            }
            Some(p) => {
                self.clear()?;
                let moved = crate::transform::transform_pixmap(&p, t);
                let layer = self.active_layer_mut()?;
                layer.pixels.draw_over(&moved, 0, 0, 1.0);
                // The old selection no longer describes where the pixels are.
                self.selection = None;
            }
        }
        Ok(())
    }

    /// Places a prepared image as a new layer at `at`.
    ///
    /// Pasting and the type tool both land here: the caller prepares pixels
    /// (from the clipboard, or from rasterised glyphs) and the document only
    /// has to put them somewhere.
    pub fn place_image(
        &mut self,
        pixels: &Pixmap,
        at: (i64, i64),
        name: impl Into<String>,
    ) -> Result<LayerId, DocError> {
        let mut canvas = Pixmap::new(self.width, self.height)?;
        canvas.draw_over(pixels, at.0, at.1, 1.0);
        let layer = Layer::new(LayerId(0), name, canvas);
        let above = self.active;
        Ok(self.add_layer(layer, Some(above)))
    }

    /// Precomputes coverage for a rectangle so the hot loops do not re-check
    /// `Option` on every pixel.
    fn coverage_rows(&self, b: &Rect) -> Vec<f32> {
        let mut v = Vec::with_capacity(b.w as usize * b.h as usize);
        for y in b.y..b.bottom() {
            for x in b.x..b.right() {
                v.push(self.coverage(x, y));
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn content_bounds_ignore_a_uniform_border_and_a_flat_image() {
        let mut d = Document::new(10, 8, Some(Rgba::WHITE)).unwrap();
        assert!(d.content_bounds().is_none());
        d.layers[0].pixels.set(3, 2, Rgba::BLACK);
        d.layers[0].pixels.set(6, 5, Rgba::BLACK);
        assert_eq!(
            d.content_bounds(),
            Some(crate::selection::Rect::new(3, 2, 4, 4))
        );
    }

    /// A document with fine detail: a one-pixel checkerboard, which any
    /// resampling blurs away.
    fn detailed(size: u32) -> Document {
        let mut doc = Document::new(size, size, Some(Rgba::WHITE)).unwrap();
        let px = &mut doc.layers[0].pixels;
        for y in 0..size as i64 {
            for x in 0..size as i64 {
                if (x + y) % 2 == 0 {
                    px.set(x, y, Rgba::BLACK);
                }
            }
        }
        doc
    }

    /// How much contrast is left: the mean absolute difference from mid grey.
    fn detail(doc: &Document) -> f32 {
        let px = &doc.layers[0].pixels;
        let mut total = 0.0;
        let mut n = 0.0;
        for y in 0..px.height() as i64 {
            for x in 0..px.width() as i64 {
                let p = px.get(x, y);
                total += (p.r as f32 - 127.5).abs();
                n += 1.0;
            }
        }
        total / n
    }

    fn scale(factor: f32, size: u32) -> crate::transform::Transform {
        crate::transform::Transform {
            pivot: (size as f32 / 2.0, size as f32 / 2.0),
            scale: (factor, factor),
            rotation: 0.0,
            skew: (0.0, 0.0),
            translate: (0.0, 0.0),
        }
    }

    #[test]
    fn a_smart_object_survives_scaling_down_and_back_up() {
        // The whole point of a smart object. A raster layer resamples the
        // already-resampled pixels and loses the detail for good; a smart
        // object re-renders from the source, so it comes back.
        const N: u32 = 64;

        let mut raster = detailed(N);
        raster.transform_active(&scale(0.25, N)).unwrap();
        raster.transform_active(&scale(4.0, N)).unwrap();

        let mut smart = detailed(N);
        let id = smart.active;
        smart.convert_to_smart(id).unwrap();
        smart.transform_active(&scale(0.25, N)).unwrap();
        smart.transform_active(&scale(4.0, N)).unwrap();

        let original = detail(&detailed(N));
        assert!(
            detail(&smart) > detail(&raster) * 2.0,
            "smart {:.1} should hold far more detail than raster {:.1}",
            detail(&smart),
            detail(&raster)
        );
        assert!(
            detail(&smart) > original * 0.9,
            "smart {:.1} should be close to the original {:.1}",
            detail(&smart),
            original
        );
    }

    #[test]
    fn converting_keeps_what_was_on_the_layer() {
        let mut doc = detailed(16);
        let before = doc.layers[0].pixels.data().to_vec();
        let id = doc.active;
        doc.convert_to_smart(id).unwrap();
        assert!(doc.layer(id).unwrap().is_smart());
        assert_eq!(doc.layers[0].pixels.data(), &before[..]);
    }

    #[test]
    fn converting_twice_is_harmless() {
        // The second call must not take the already-transformed render as
        // the new source, which would bake in the transform.
        let mut doc = detailed(16);
        let id = doc.active;
        doc.convert_to_smart(id).unwrap();
        doc.transform_active(&scale(0.5, 16)).unwrap();
        let after_first = doc.layers[0].pixels.data().to_vec();
        doc.convert_to_smart(id).unwrap();
        assert_eq!(doc.layers[0].pixels.data(), &after_first[..]);
    }

    #[test]
    fn a_group_cannot_become_a_smart_object() {
        let mut doc = Document::new(8, 8, None).unwrap();
        let g = doc.add_group("G").unwrap();
        assert!(matches!(
            doc.convert_to_smart(g),
            Err(DocError::NotRaster(_))
        ));
    }

    #[test]
    fn a_smart_object_refuses_pixel_edits() {
        // Painting on the render would be thrown away the next time the
        // layer was transformed, so it is refused rather than lost.
        let mut doc = detailed(8);
        let id = doc.active;
        doc.convert_to_smart(id).unwrap();
        assert!(matches!(
            doc.active_raster_mut(),
            Err(DocError::NotRaster(_))
        ));
    }

    #[test]
    fn a_smart_object_composites_like_any_other_layer() {
        let mut doc = Document::new(8, 8, Some(Rgba::rgb(10, 20, 30))).unwrap();
        let id = doc.active;
        doc.convert_to_smart(id).unwrap();
        assert_eq!(doc.composite().unwrap().get(4, 4), Rgba::rgb(10, 20, 30));
    }

    #[test]
    fn a_shape_layer_rasterises_its_geometry() {
        let mut doc = Document::new(20, 20, Some(Rgba::WHITE)).unwrap();
        let path = crate::path::Path::rect("r", 4.0, 4.0, 8.0, 8.0);
        let id = doc
            .add_shape_layer("Rect", path, Some(Rgba::rgb(255, 0, 0)), None)
            .unwrap();
        let layer = doc.layer(id).unwrap();
        assert!(layer.is_shape());
        assert_eq!(layer.pixels.get(8, 8).r, 255);
        assert_eq!(layer.pixels.get(1, 1).a, 0);
    }

    #[test]
    fn a_shape_layer_composites_like_any_other() {
        let mut doc = Document::new(20, 20, Some(Rgba::WHITE)).unwrap();
        let path = crate::path::Path::rect("r", 0.0, 0.0, 20.0, 20.0);
        doc.add_shape_layer("Fill", path, Some(Rgba::rgb(0, 0, 255)), None)
            .unwrap();
        let flat = doc.composite().unwrap();
        assert_eq!(flat.get(10, 10), Rgba::rgb(0, 0, 255));
    }

    #[test]
    fn a_shape_layer_refuses_pixel_edits() {
        // It has pixels, but they are a cache of the geometry: painting on
        // them would be silently thrown away on the next rebuild.
        let mut doc = Document::new(8, 8, None).unwrap();
        let path = crate::path::Path::rect("r", 1.0, 1.0, 4.0, 4.0);
        doc.add_shape_layer("S", path, Some(Rgba::BLACK), None)
            .unwrap();
        assert!(matches!(
            doc.active_raster_mut(),
            Err(DocError::NotRaster(_))
        ));
    }

    #[test]
    fn rebuilding_a_shape_follows_its_new_geometry() {
        let mut doc = Document::new(20, 20, None).unwrap();
        let id = doc
            .add_shape_layer(
                "S",
                crate::path::Path::rect("r", 0.0, 0.0, 4.0, 4.0),
                Some(Rgba::BLACK),
                None,
            )
            .unwrap();
        let layer = doc.layer_mut(id).unwrap();
        if let crate::layer::LayerKind::Shape { path, .. } = &mut layer.kind {
            path.translate(10.0, 10.0);
        }
        layer.rebuild_shape().unwrap();
        let layer = doc.layer(id).unwrap();
        assert_eq!(layer.pixels.get(2, 2).a, 0, "the old position is clear");
        assert_eq!(layer.pixels.get(12, 12).a, 255, "the new position is inked");
    }

    #[test]
    fn a_path_becomes_a_selection() {
        let mut doc = Document::new(20, 20, None).unwrap();
        doc.add_path(crate::path::Path::rect("r", 5.0, 5.0, 6.0, 6.0));
        doc.path_to_selection(0).unwrap();
        let sel = doc.selection.as_ref().expect("a selection was made");
        assert_eq!(sel.get(8, 8), 255);
        assert_eq!(sel.get(1, 1), 0);
    }

    #[test]
    fn filling_a_path_respects_the_selection() {
        // Fill is an ordinary paint operation, so an active selection has to
        // clip it the same way it clips the brush.
        let mut doc = Document::new(20, 20, None).unwrap();
        doc.add_path(crate::path::Path::rect("r", 0.0, 0.0, 20.0, 20.0));
        let mut sel = Mask::new(20, 20, 0).unwrap();
        for y in 0..10 {
            for x in 0..20 {
                sel.set(x, y, 255);
            }
        }
        doc.selection = Some(sel);
        doc.fill_path(0, Rgba::rgb(255, 0, 0)).unwrap();
        let px = &doc.layers[0].pixels;
        assert_eq!(px.get(10, 5).a, 255, "inside the selection is filled");
        assert_eq!(px.get(10, 15).a, 0, "outside the selection is untouched");
    }

    #[test]
    fn stroking_a_path_inks_the_outline_only() {
        let mut doc = Document::new(24, 24, None).unwrap();
        doc.add_path(crate::path::Path::rect("r", 6.0, 6.0, 12.0, 12.0));
        doc.stroke_path(0, Rgba::BLACK, 3.0).unwrap();
        let px = &doc.layers[0].pixels;
        assert!(px.get(12, 6).a > 200, "the edge is inked");
        assert_eq!(px.get(12, 12).a, 0, "the interior is not");
    }

    #[test]
    fn removing_a_path_keeps_the_selection_in_range() {
        let mut doc = Document::new(8, 8, None).unwrap();
        for i in 0..3 {
            doc.add_path(crate::path::Path::rect(format!("p{i}"), 0.0, 0.0, 2.0, 2.0));
        }
        assert_eq!(doc.active_path, Some(2));
        doc.remove_path(2).unwrap();
        assert_eq!(doc.active_path, Some(1), "selection must stay in range");
        doc.remove_path(0).unwrap();
        doc.remove_path(0).unwrap();
        assert_eq!(doc.active_path, None, "no paths left to select");
    }

    #[test]
    fn asking_for_a_path_that_is_not_there_is_an_error() {
        let mut doc = Document::new(8, 8, None).unwrap();
        assert!(matches!(doc.path_at(0), Err(DocError::NoSuchPath(0))));
        assert!(matches!(doc.remove_path(4), Err(DocError::NoSuchPath(4))));
        assert!(matches!(
            doc.path_to_selection(1),
            Err(DocError::NoSuchPath(1))
        ));
    }
    use super::*;
    use crate::blend::BlendMode;

    fn doc() -> Document {
        Document::new(8, 6, Some(Rgba::WHITE)).unwrap()
    }

    #[test]
    fn new_document_has_one_active_background() {
        let d = doc();
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.active, d.layers[0].id);
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn layer_ids_are_unique_and_survive_reordering() {
        let mut d = doc();
        let a = d.add_empty_layer("A").unwrap();
        let b = d.add_empty_layer("B").unwrap();
        assert_ne!(a, b);
        d.reorder_layer(b, -5).unwrap();
        assert_eq!(d.index_of(b), Some(0));
        assert!(d.layer(a).is_ok(), "ids stay valid after a move");
    }

    #[test]
    fn reorder_clamps_instead_of_panicking() {
        let mut d = doc();
        let a = d.add_empty_layer("A").unwrap();
        d.reorder_layer(a, 99).unwrap();
        assert_eq!(d.index_of(a), Some(d.layers.len() - 1));
        d.reorder_layer(a, -99).unwrap();
        assert_eq!(d.index_of(a), Some(0));
    }

    #[test]
    fn cannot_remove_the_last_layer() {
        let mut d = doc();
        let id = d.active;
        assert_eq!(d.remove_layer(id), Err(DocError::LastLayer));
    }

    #[test]
    fn removing_the_active_layer_picks_a_neighbour() {
        let mut d = doc();
        let a = d.add_empty_layer("A").unwrap();
        d.remove_layer(a).unwrap();
        assert!(d.layer(d.active).is_ok(), "active must still exist");
        assert_eq!(d.layers.len(), 1);
    }

    #[test]
    fn locked_layers_reject_edits() {
        let mut d = doc();
        d.layer_mut(d.active).unwrap().locked = true;
        assert!(matches!(d.fill(Rgba::BLACK), Err(DocError::Locked(_))));
        assert!(matches!(d.clear(), Err(DocError::Locked(_))));
    }

    #[test]
    fn fill_respects_the_selection() {
        let mut d = doc();
        let m = Mask::rect(8, 6, Rect::new(1, 1, 2, 2)).unwrap();
        d.set_selection(m, SelectionOp::Replace);
        d.fill(Rgba::BLACK).unwrap();
        let flat = d.composite().unwrap();
        assert_eq!(flat.get(1, 1), Rgba::BLACK);
        assert_eq!(
            flat.get(0, 0),
            Rgba::WHITE,
            "outside the selection is untouched"
        );
    }

    #[test]
    fn an_empty_selection_becomes_no_selection() {
        let mut d = doc();
        d.set_selection(Mask::new(8, 6, 0).unwrap(), SelectionOp::Replace);
        assert!(d.selection.is_none());
        // ...so a fill now covers the whole layer.
        d.fill(Rgba::BLACK).unwrap();
        assert_eq!(d.composite().unwrap().get(7, 5), Rgba::BLACK);
    }

    #[test]
    fn clear_punches_alpha_through() {
        let mut d = doc();
        d.set_selection(
            Mask::rect(8, 6, Rect::new(0, 0, 4, 4)).unwrap(),
            SelectionOp::Replace,
        );
        d.clear().unwrap();
        assert_eq!(d.composite().unwrap().get(0, 0).a, 0);
        assert_eq!(d.composite().unwrap().get(7, 5), Rgba::WHITE);
    }

    #[test]
    fn invert_with_no_selection_is_an_error_not_a_wipe() {
        let mut d = doc();
        assert_eq!(d.invert_selection(), Err(DocError::EmptySelection));
        assert!(d.selection.is_none());
    }

    #[test]
    fn copy_then_paste_reproduces_the_pixels() {
        let mut d = doc();
        d.fill(Rgba::rgb(200, 30, 10)).unwrap();
        d.set_selection(
            Mask::rect(8, 6, Rect::new(2, 2, 3, 3)).unwrap(),
            SelectionOp::Replace,
        );
        let (patch, from) = d.copy_selection().unwrap();
        assert_eq!((patch.width(), patch.height()), (3, 3));
        d.deselect();
        let id = d.paste_as_layer(&patch, (from.x, from.y)).unwrap();
        assert_eq!(
            d.layer(id).unwrap().pixels.get(2, 2),
            Rgba::rgb(200, 30, 10)
        );
        assert_eq!(d.layer(id).unwrap().pixels.get(0, 0).a, 0);
    }

    #[test]
    fn merge_down_applies_the_blend_mode() {
        let mut d = Document::new(2, 2, Some(Rgba::WHITE)).unwrap();
        let top = d.add_empty_layer("Top").unwrap();
        d.layer_mut(top)
            .unwrap()
            .pixels
            .fill(Rgba::rgb(128, 128, 128));
        d.layer_mut(top).unwrap().blend = BlendMode::Multiply;
        d.merge_down(top).unwrap();
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::rgb(128, 128, 128));
    }

    #[test]
    fn merge_down_on_the_bottom_layer_fails() {
        let mut d = doc();
        let bottom = d.layers[0].id;
        assert_eq!(d.merge_down(bottom), Err(DocError::LastLayer));
    }

    #[test]
    fn hidden_layers_do_not_composite() {
        let mut d = doc();
        let top = d.add_empty_layer("Top").unwrap();
        d.layer_mut(top).unwrap().pixels.fill(Rgba::BLACK);
        d.layer_mut(top).unwrap().visible = false;
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn layer_opacity_is_honoured() {
        let mut d = doc();
        let top = d.add_empty_layer("Top").unwrap();
        d.layer_mut(top).unwrap().pixels.fill(Rgba::BLACK);
        d.layer_mut(top).unwrap().opacity = 0.5;
        let p = d.composite().unwrap().get(0, 0);
        assert!(
            (p.r as i32 - 127).abs() <= 2,
            "expected mid grey, got {p:?}"
        );
    }

    #[test]
    fn an_adjustment_layer_recolours_what_is_below_it() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        d.add_adjustment_layer(Adjustment::Invert).unwrap();
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::BLACK);
        // And it is non-destructive: the pixels underneath are untouched.
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn hiding_an_adjustment_layer_removes_its_effect() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let id = d.add_adjustment_layer(Adjustment::Invert).unwrap();
        d.layer_mut(id).unwrap().visible = false;
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn an_adjustment_layer_is_limited_by_its_mask_and_opacity() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let id = d.add_adjustment_layer(Adjustment::Invert).unwrap();
        d.layer_mut(id).unwrap().add_mask().unwrap();
        for y in 0..8i64 {
            for x in 4..8i64 {
                d.layer_mut(id).unwrap().mask.as_mut().unwrap().set(x, y, 0);
            }
        }
        let flat = d.composite().unwrap();
        assert_eq!(flat.get(0, 0), Rgba::BLACK, "inside the mask");
        assert_eq!(flat.get(6, 0), Rgba::WHITE, "outside it");

        d.layer_mut(id).unwrap().mask = None;
        d.layer_mut(id).unwrap().opacity = 0.5;
        let half = d.composite().unwrap().get(0, 0);
        assert!(
            (half.r as i32 - 128).abs() <= 3,
            "half strength, got {half:?}"
        );
    }

    #[test]
    fn an_adjustment_layer_only_affects_layers_beneath_it() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        d.add_adjustment_layer(Adjustment::Invert).unwrap();
        // A layer added above the adjustment is not affected by it.
        let top = d.add_empty_layer("Top").unwrap();
        d.layer_mut(top)
            .unwrap()
            .pixels
            .fill(Rgba::rgb(200, 100, 50));
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::rgb(200, 100, 50));
    }

    #[test]
    fn painting_on_an_adjustment_layer_is_refused() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        d.add_adjustment_layer(Adjustment::Invert).unwrap();
        assert!(matches!(d.fill(Rgba::BLACK), Err(DocError::NotRaster(_))));
        assert!(matches!(d.clear(), Err(DocError::NotRaster(_))));
    }

    #[test]
    fn a_group_composites_its_children_as_a_unit() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("A").unwrap();
        d.layer_mut(a).unwrap().pixels.fill(Rgba::BLACK);
        d.move_to_group(a, Some(g)).unwrap();

        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::BLACK);
        // The group's opacity applies to the whole group, not per child.
        d.layer_mut(g).unwrap().opacity = 0.5;
        let p = d.composite().unwrap().get(0, 0);
        assert!(
            (p.r as i32 - 128).abs() <= 3,
            "expected half strength, got {p:?}"
        );

        d.layer_mut(g).unwrap().visible = false;
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn a_group_cannot_be_moved_inside_itself() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let outer = d.add_group("Outer").unwrap();
        let inner = d.add_group("Inner").unwrap();
        d.move_to_group(inner, Some(outer)).unwrap();
        assert_eq!(
            d.move_to_group(outer, Some(inner)),
            Err(DocError::CircularGroup)
        );
        assert_eq!(
            d.move_to_group(outer, Some(outer)),
            Err(DocError::CircularGroup)
        );
    }

    #[test]
    fn layers_inside_groups_are_found_and_edited() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("Inner").unwrap();
        d.move_to_group(a, Some(g)).unwrap();

        assert_eq!(d.layer(a).unwrap().name, "Inner");
        d.layer_mut(a).unwrap().name = "Renamed".into();
        assert_eq!(d.layer(a).unwrap().name, "Renamed");
        assert_eq!(d.layer_count(), 3, "background, group and its child");
    }

    #[test]
    fn document_transforms_reach_inside_groups() {
        let mut d = Document::new(8, 4, None).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("Inner").unwrap();
        d.layer_mut(a).unwrap().pixels.set(0, 0, Rgba::WHITE);
        d.move_to_group(a, Some(g)).unwrap();

        d.flip(true);
        assert_eq!(
            d.layer(a).unwrap().pixels.get(7, 0),
            Rgba::WHITE,
            "the child flipped too"
        );

        d.resize(16, 8).unwrap();
        assert_eq!(
            (d.layer(a).unwrap().width(), d.layer(a).unwrap().height()),
            (16, 8)
        );
    }

    #[test]
    fn the_flattened_view_lists_depth_top_first() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("Inner").unwrap();
        d.move_to_group(a, Some(g)).unwrap();

        let flat: Vec<(String, usize)> = d
            .flattened()
            .iter()
            .map(|(l, dep)| (l.name.clone(), *dep))
            .collect();
        assert_eq!(flat[0].0, "Group");
        assert_eq!(flat[0].1, 0);
        assert_eq!(flat[1].0, "Inner");
        assert_eq!(flat[1].1, 1, "a child is one level deeper");
    }

    #[test]
    fn a_collapsed_group_hides_its_children_from_the_list() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("Inner").unwrap();
        d.move_to_group(a, Some(g)).unwrap();
        if let crate::layer::LayerKind::Group { collapsed, .. } = &mut d.layer_mut(g).unwrap().kind
        {
            *collapsed = true;
        }
        assert!(d.flattened().iter().all(|(l, _)| l.name != "Inner"));
        assert_eq!(
            d.layer_count(),
            3,
            "it is hidden from the list, not removed"
        );
    }

    #[test]
    fn emptying_a_group_is_allowed_but_the_last_top_level_layer_is_not() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        let g = d.add_group("Group").unwrap();
        let a = d.add_empty_layer("Inner").unwrap();
        d.move_to_group(a, Some(g)).unwrap();
        assert!(d.remove_layer(a).is_ok(), "a group may be emptied");

        d.remove_layer(g).unwrap();
        let last = d.layers[0].id;
        assert_eq!(d.remove_layer(last), Err(DocError::LastLayer));
    }

    #[test]
    fn layer_styles_are_composited_non_destructively() {
        use crate::style::{DropShadow, LayerStyle};
        let mut d = Document::new(48, 48, None).unwrap();
        for y in 16..32i64 {
            for x in 16..32i64 {
                d.layers[0].pixels.set(x, y, Rgba::rgb(60, 120, 220));
            }
        }
        let before = d.layers[0].pixels.clone();
        d.layers[0].style = LayerStyle {
            drop_shadow: Some(DropShadow {
                offset: (8.0, 8.0),
                blur: 2.0,
                opacity: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let flat = d.composite().unwrap();
        assert!(flat.get(36, 36).a > 60, "the shadow should composite");
        assert_eq!(
            d.layers[0].pixels, before,
            "the layer's own pixels are untouched"
        );

        d.layers[0].style = LayerStyle::default();
        assert_eq!(
            d.composite().unwrap().get(36, 36).a,
            0,
            "turning the style off removes it"
        );
    }

    #[test]
    fn a_layer_mask_shapes_the_style_too() {
        use crate::style::{DropShadow, LayerStyle};
        let mut d = Document::new(40, 40, None).unwrap();
        for y in 10..30i64 {
            for x in 10..30i64 {
                d.layers[0].pixels.set(x, y, Rgba::WHITE);
            }
        }
        d.layers[0].add_mask().unwrap();
        // Hide the right half of the square.
        for y in 0..40i64 {
            for x in 20..40i64 {
                d.layers[0].mask.as_mut().unwrap().set(x, y, 0);
            }
        }
        d.layers[0].style = LayerStyle {
            drop_shadow: Some(DropShadow {
                offset: (6.0, 0.0),
                blur: 1.0,
                opacity: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let flat = d.composite().unwrap();
        assert!(flat.get(24, 20).a > 40, "the masked edge casts a shadow");
        assert_eq!(flat.get(34, 20).a, 0, "no shadow from the hidden half");
    }

    #[test]
    fn a_clipped_layer_only_shows_over_its_base() {
        let mut d = Document::new(4, 1, None).unwrap();
        // Base: left half opaque.
        d.layers[0].pixels.set(0, 0, Rgba::WHITE);
        d.layers[0].pixels.set(1, 0, Rgba::WHITE);
        let top = d.add_empty_layer("Clipped").unwrap();
        d.layer_mut(top).unwrap().pixels.fill(Rgba::rgb(255, 0, 0));
        d.layer_mut(top).unwrap().clipped = true;
        let flat = d.composite().unwrap();
        assert_eq!(flat.get(0, 0), Rgba::rgb(255, 0, 0), "shows over the base");
        assert_eq!(flat.get(3, 0).a, 0, "hidden where the base is empty");
    }

    #[test]
    fn crop_moves_the_origin_and_resizes() {
        let mut d = Document::new(10, 10, Some(Rgba::WHITE)).unwrap();
        d.layers[0].pixels.set(5, 5, Rgba::BLACK);
        d.crop(Rect::new(4, 4, 3, 3)).unwrap();
        assert_eq!((d.width, d.height), (3, 3));
        assert_eq!(d.composite().unwrap().get(1, 1), Rgba::BLACK);
    }

    #[test]
    fn crop_clamps_to_the_canvas() {
        let mut d = doc();
        d.crop(Rect::new(-10, -10, 100, 100)).unwrap();
        assert_eq!((d.width, d.height), (8, 6));
    }

    #[test]
    fn rotating_four_times_restores_the_document() {
        let mut d = Document::new(5, 3, Some(Rgba::WHITE)).unwrap();
        d.layers[0].pixels.set(0, 0, Rgba::BLACK);
        let before = d.composite().unwrap();
        for _ in 0..4 {
            d.rotate_quarter(1);
        }
        assert_eq!((d.width, d.height), (5, 3));
        assert_eq!(d.composite().unwrap(), before);
    }

    #[test]
    fn resize_canvas_keeps_pixels_at_the_offset() {
        let mut d = Document::new(2, 2, Some(Rgba::BLACK)).unwrap();
        d.resize_canvas(6, 6, (2, 2)).unwrap();
        assert_eq!(d.composite().unwrap().get(2, 2), Rgba::BLACK);
        assert_eq!(
            d.composite().unwrap().get(0, 0).a,
            0,
            "new space is transparent"
        );
    }

    #[test]
    fn from_parts_validates_what_a_file_cannot_be_trusted_about() {
        let good = Layer::filled(LayerId(5), "A", 4, 4, Rgba::WHITE).unwrap();
        let d = Document::from_parts(4, 4, vec![good.clone()], LayerId(999), None, 1).unwrap();
        assert_eq!(d.active, LayerId(5), "an unknown active id falls back");

        assert_eq!(
            Document::from_parts(4, 4, vec![], LayerId(1), None, 1),
            Err(DocError::LastLayer)
        );

        let wrong = Layer::filled(LayerId(1), "B", 2, 2, Rgba::WHITE).unwrap();
        assert!(Document::from_parts(4, 4, vec![wrong], LayerId(1), None, 1).is_err());

        // Ids must not collide after loading.
        let mut d = Document::from_parts(4, 4, vec![good], LayerId(5), None, 1).unwrap();
        assert!(d.add_empty_layer("new").unwrap().0 > 5);
    }

    #[test]
    fn reseed_ids_prevents_collisions_after_loading() {
        let mut d = doc();
        d.layers[0].id = LayerId(900);
        d.active = LayerId(900);
        d.reseed_ids();
        let new = d.add_empty_layer("A").unwrap();
        assert!(new.0 > 900);
    }

    #[test]
    fn transform_scales_the_whole_layer_when_nothing_is_selected() {
        use crate::transform::Transform;
        let mut d = Document::new(32, 32, None).unwrap();
        for y in 12..20i64 {
            for x in 12..20i64 {
                d.layers[0].pixels.set(x, y, Rgba::WHITE);
            }
        }
        d.transform_active(&Transform {
            pivot: (16.0, 16.0),
            scale: (2.0, 2.0),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            d.layers[0].pixels.get(10, 16).a,
            255,
            "the square should have grown"
        );
        assert_eq!(d.layers[0].pixels.get(2, 2).a, 0, "but not to the corners");
    }

    #[test]
    fn an_identity_transform_is_a_no_op() {
        use crate::transform::Transform;
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let before = d.clone();
        d.transform_active(&Transform::default()).unwrap();
        assert_eq!(d, before);
    }

    #[test]
    fn transforming_a_locked_layer_is_refused() {
        use crate::transform::Transform;
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        d.layers[0].locked = true;
        let t = Transform {
            scale: (2.0, 2.0),
            ..Default::default()
        };
        assert!(matches!(d.transform_active(&t), Err(DocError::Locked(_))));
    }

    #[test]
    fn place_image_adds_a_layer_at_the_offset() {
        let mut d = Document::new(16, 16, None).unwrap();
        let patch = Pixmap::filled(4, 4, Rgba::BLACK).unwrap();
        let id = d.place_image(&patch, (6, 6), "Pasted").unwrap();
        assert_eq!(d.layer(id).unwrap().name, "Pasted");
        assert_eq!(d.layer(id).unwrap().pixels.get(7, 7), Rgba::BLACK);
        assert_eq!(d.layer(id).unwrap().pixels.get(0, 0).a, 0);
    }

    #[test]
    fn translate_moves_a_whole_layer_when_nothing_is_selected() {
        let mut d = Document::new(8, 8, None).unwrap();
        d.layers[0].pixels.set(1, 1, Rgba::WHITE);
        d.translate_active(3, 2).unwrap();
        assert_eq!(d.layers[0].pixels.get(4, 3), Rgba::WHITE);
        assert_eq!(d.layers[0].pixels.get(1, 1).a, 0);
    }

    #[test]
    fn translate_moves_only_the_selection_and_takes_it_along() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        d.layers[0].pixels.set(1, 1, Rgba::BLACK);
        d.set_selection(
            Mask::rect(8, 8, Rect::new(1, 1, 1, 1)).unwrap(),
            SelectionOp::Replace,
        );
        d.translate_active(4, 0).unwrap();
        assert_eq!(d.layers[0].pixels.get(5, 1), Rgba::BLACK, "the pixel moved");
        assert_eq!(
            d.layers[0].pixels.get(1, 1).a,
            0,
            "its old home was cleared"
        );
        assert_eq!(
            d.layers[0].pixels.get(0, 0),
            Rgba::WHITE,
            "the rest is untouched"
        );
        let b = d.selection.as_ref().unwrap().bounds().unwrap();
        assert_eq!((b.x, b.y), (5, 1), "the selection followed the pixels");
    }

    #[test]
    fn translating_a_locked_layer_is_refused() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        d.layers[0].locked = true;
        assert!(matches!(d.translate_active(1, 1), Err(DocError::Locked(_))));
    }

    #[test]
    fn translating_by_nothing_is_a_no_op() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        let before = d.clone();
        d.translate_active(0, 0).unwrap();
        assert_eq!(d, before);
    }

    #[test]
    fn flatten_produces_one_layer_matching_the_composite() {
        let mut d = doc();
        let top = d.add_empty_layer("Top").unwrap();
        d.layer_mut(top)
            .unwrap()
            .pixels
            .fill(Rgba::new(255, 0, 0, 128));
        let before = d.composite().unwrap();
        d.flatten(None).unwrap();
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.composite().unwrap(), before);
    }
}
