//! Layers: the unit a document is built from.

use crate::adjust::Adjustment;
use crate::blend::BlendMode;
use crate::color::Rgba;
use crate::pixmap::{Pixmap, PixmapError};
use crate::selection::Mask;
use crate::style::LayerStyle;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// How a shape layer's outline is painted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeStroke {
    pub color: Rgba,
    pub width: f32,
}

impl Default for ShapeStroke {
    fn default() -> Self {
        Self {
            color: Rgba::BLACK,
            width: 2.0,
        }
    }
}

/// A stable layer identifier. Indices shift when layers are reordered, so
/// commands and the UI refer to layers by id instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayerId(pub u64);

impl std::fmt::Display for LayerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// What a layer is made of.
///
/// Raster layers hold pixels. Adjustment layers hold no pixels at all: they
/// re-colour whatever has been composited beneath them, so the change can be
/// re-tuned or removed at any time. Groups hold other layers and composite
/// them as a unit, which is what makes their blend mode and opacity apply to
/// the group as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum LayerKind {
    #[default]
    Raster,
    /// A non-destructive adjustment applied to the layers below it.
    Adjustment { adjustment: Adjustment },
    /// A vector shape: geometry plus how it is painted.
    ///
    /// The path is the layer's real content, so scaling re-rasterises the
    /// curve instead of resampling pixels and the edge stays sharp at any
    /// size. The pixmap is a cache, rebuilt whenever the geometry changes.
    Shape {
        path: crate::path::Path,
        fill: Option<Rgba>,
        stroke: Option<ShapeStroke>,
    },
    /// A layer that keeps its original pixels and a transform applied to
    /// them.
    ///
    /// Every transform re-renders from the untouched source rather than from
    /// the last result, so scaling a layer down and back up returns the
    /// detail instead of compounding the blur.
    Smart {
        source: Pixmap,
        /// Accumulated transform, from source space to canvas space.
        transform: crate::transform::Matrix,
        /// Filters kept live on top of the source, bottom first. Each can be
        /// switched off or removed at any time, because the render always
        /// starts again from `source`.
        #[serde(default)]
        filters: Vec<SmartFilter>,
    },
    /// A container. Children are stored bottom-first, as the top level is.
    Group {
        children: Vec<Layer>,
        /// Collapsed in the Layers panel. Purely a view state, but it belongs
        /// with the document so it survives saving.
        #[serde(default)]
        collapsed: bool,
    },
}

/// A filter applied to a smart object without changing its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SmartFilter {
    pub filter: crate::filter::Filter,
    pub enabled: bool,
}

impl LayerKind {
    pub fn is_group(&self) -> bool {
        matches!(self, LayerKind::Group { .. })
    }

    pub fn is_adjustment(&self) -> bool {
        matches!(self, LayerKind::Adjustment { .. })
    }

    /// Whether this kind owns editable pixels.
    pub fn has_pixels(&self) -> bool {
        matches!(self, LayerKind::Raster)
    }

    pub fn is_shape(&self) -> bool {
        matches!(self, LayerKind::Shape { .. })
    }

    pub fn is_smart(&self) -> bool {
        matches!(self, LayerKind::Smart { .. })
    }

    pub fn label(&self) -> &'static str {
        match self {
            LayerKind::Raster => "Layer",
            LayerKind::Shape { .. } => "Shape",
            LayerKind::Smart { .. } => "Smart Object",
            LayerKind::Adjustment { .. } => "Adjustment",
            LayerKind::Group { .. } => "Group",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    pub pixels: Pixmap,
    /// Optional layer mask. Where the mask is 0 the layer is hidden; the mask
    /// is non-destructive, so clearing it brings the pixels back.
    pub mask: Option<Mask>,
    /// 0.0 to 1.0.
    pub opacity: f32,
    pub blend: BlendMode,
    pub visible: bool,
    /// Locked layers reject edits. The UI greys the tools out; the command
    /// engine refuses the edit, so the CLI and the control channel are bound
    /// by the lock too.
    pub locked: bool,
    /// Clips to the layer below, as Photoshop's clipping mask does.
    pub clipped: bool,
    /// Non-destructive effects drawn from the layer's shape.
    #[serde(default)]
    pub style: LayerStyle,
    /// Pixels, an adjustment, or a group of other layers.
    #[serde(default)]
    pub kind: LayerKind,
    /// Set on a live text layer: what it says and how it is set, so it can
    /// be edited again. The pixels are a cache of this.
    #[serde(default)]
    pub text: Option<crate::text::TextLayer>,
    /// A path that clips the layer: only what is inside it shows. It works
    /// alongside the raster mask, and stays sharp at any size because it is
    /// geometry rather than pixels.
    #[serde(default)]
    pub vector_mask: Option<crate::path::Path>,
}

impl Layer {
    pub fn new(id: LayerId, name: impl Into<String>, pixels: Pixmap) -> Self {
        Self {
            id,
            name: name.into(),
            pixels,
            mask: None,
            opacity: 1.0,
            blend: BlendMode::Normal,
            visible: true,
            locked: false,
            clipped: false,
            style: LayerStyle::default(),
            kind: LayerKind::Raster,
            text: None,
            vector_mask: None,
        }
    }

    /// An adjustment layer. It carries a 1x1 placeholder pixmap so the rest
    /// of the model can treat every layer uniformly; the compositor never
    /// reads it.
    pub fn adjustment(id: LayerId, adjustment: Adjustment) -> Self {
        let name = adjustment.label().to_string();
        let mut l = Self::new(id, name, Pixmap::new(1, 1).expect("1x1 is valid"));
        l.kind = LayerKind::Adjustment { adjustment };
        l
    }

    /// An empty group.
    pub fn group(id: LayerId, name: impl Into<String>) -> Self {
        let mut l = Self::new(id, name, Pixmap::new(1, 1).expect("1x1 is valid"));
        l.kind = LayerKind::Group {
            children: Vec::new(),
            collapsed: false,
        };
        l
    }

    /// A vector shape layer, rasterised to `width` by `height`.
    pub fn shape(
        id: LayerId,
        name: impl Into<String>,
        path: crate::path::Path,
        fill: Option<Rgba>,
        stroke: Option<ShapeStroke>,
        width: u32,
        height: u32,
    ) -> Result<Self, PixmapError> {
        let mut l = Self::new(id, name, Pixmap::new(width, height)?);
        l.kind = LayerKind::Shape { path, fill, stroke };
        l.rebuild_shape()?;
        Ok(l)
    }

    /// Re-rasterises a shape layer's cached pixels from its geometry.
    ///
    /// Call this after any change to the path, the fill or the stroke. On a
    /// layer of any other kind it does nothing.
    pub fn rebuild_shape(&mut self) -> Result<(), PixmapError> {
        let LayerKind::Shape { path, fill, stroke } = &self.kind else {
            return Ok(());
        };
        let (w, h) = (self.pixels.width(), self.pixels.height());
        let mut out = Pixmap::new(w, h)?;

        if let Some(colour) = *fill {
            let mask = path.fill_mask(w, h)?;
            paint_through(&mut out, &mask, colour);
        }
        if let Some(s) = *stroke {
            let mask = path.stroke_mask(w, h, s.width)?;
            paint_through(&mut out, &mask, s.color);
        }

        self.pixels = out;
        Ok(())
    }

    /// The path of a shape layer.
    pub fn path(&self) -> Option<&crate::path::Path> {
        match &self.kind {
            LayerKind::Shape { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn is_shape(&self) -> bool {
        self.kind.is_shape()
    }

    pub fn is_smart(&self) -> bool {
        self.kind.is_smart()
    }

    /// Turns a raster layer into a smart object, keeping its current pixels
    /// as the source.
    pub fn into_smart(mut self) -> Self {
        if self.is_smart() {
            return self;
        }
        self.kind = LayerKind::Smart {
            source: self.pixels.clone(),
            transform: crate::transform::Matrix::IDENTITY,
            filters: Vec::new(),
        };
        self
    }

    /// Adds `m` to a smart object's accumulated transform and re-renders.
    ///
    /// The render always starts from the stored source, which is what makes
    /// repeated transforms lossless.
    pub fn transform_smart(&mut self, m: &crate::transform::Matrix) -> bool {
        let LayerKind::Smart { transform, .. } = &mut self.kind else {
            return false;
        };
        *transform = transform.then(m);
        self.rebuild_smart();
        true
    }

    /// Re-renders a smart object from its source, its transform and then its
    /// enabled filters in order.
    pub fn rebuild_smart(&mut self) {
        if let LayerKind::Smart {
            source,
            transform,
            filters,
        } = &self.kind
        {
            let mut px = crate::transform::transform_pixmap_by(source, transform);
            for (i, f) in filters.iter().enumerate().filter(|(_, f)| f.enabled) {
                // A fixed seed per position keeps noise from shimmering as
                // the stack is edited.
                px = f.filter.apply(&px, 0x5AB1E + i as u64);
            }
            self.pixels = px;
        }
    }

    /// The raster mask and the vector mask together, as one mask over a
    /// `w` x `h` canvas, or `None` when the layer has neither.
    pub fn combined_mask(&self, w: u32, h: u32) -> Option<Cow<'_, Mask>> {
        let Some(path) = &self.vector_mask else {
            return self.mask.as_ref().map(Cow::Borrowed);
        };
        let Ok(mut vm) = path.fill_mask(w, h) else {
            return self.mask.as_ref().map(Cow::Borrowed);
        };
        if let Some(m) = &self.mask {
            for y in 0..h.min(m.height()) as i64 {
                for x in 0..w.min(m.width()) as i64 {
                    vm.set(
                        x,
                        y,
                        ((vm.get(x, y) as u16 * m.get(x, y) as u16) / 255) as u8,
                    );
                }
            }
        }
        Some(Cow::Owned(vm))
    }

    pub fn is_group(&self) -> bool {
        self.kind.is_group()
    }

    pub fn is_adjustment(&self) -> bool {
        self.kind.is_adjustment()
    }

    /// The children of a group, if this is one.
    pub fn children(&self) -> Option<&[Layer]> {
        match &self.kind {
            LayerKind::Group { children, .. } => Some(children),
            _ => None,
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.kind {
            LayerKind::Group { children, .. } => Some(children),
            _ => None,
        }
    }

    /// Walks this layer and everything inside it, deepest last.
    pub fn visit(&self, f: &mut impl FnMut(&Layer, usize), depth: usize) {
        f(self, depth);
        if let Some(children) = self.children() {
            for c in children {
                c.visit(f, depth + 1);
            }
        }
    }

    pub fn empty(
        id: LayerId,
        name: impl Into<String>,
        w: u32,
        h: u32,
    ) -> Result<Self, PixmapError> {
        Ok(Self::new(id, name, Pixmap::new(w, h)?))
    }

    pub fn filled(
        id: LayerId,
        name: impl Into<String>,
        w: u32,
        h: u32,
        color: Rgba,
    ) -> Result<Self, PixmapError> {
        Ok(Self::new(id, name, Pixmap::filled(w, h, color)?))
    }

    pub fn width(&self) -> u32 {
        self.pixels.width()
    }

    pub fn height(&self) -> u32 {
        self.pixels.height()
    }

    /// The pixels as the compositor sees them: the mask applied to the alpha,
    /// then the layer styles rendered from that shape.
    ///
    /// Masking before styling is what makes a drop shadow follow the *masked*
    /// outline rather than the hidden pixels behind it.
    pub fn rendered(&self) -> Cow<'_, Pixmap> {
        if self.mask.is_none() && self.vector_mask.is_none() && self.style.is_empty() {
            return Cow::Borrowed(&self.pixels);
        }
        let mut base = self.pixels.clone();
        if let Some(m) = self.combined_mask(base.width(), base.height()) {
            for y in 0..base.height() as i64 {
                for x in 0..base.width() as i64 {
                    let mut p = base.get(x, y);
                    if p.a == 0 {
                        continue;
                    }
                    p.a = ((p.a as u16 * m.get(x, y) as u16) / 255) as u8;
                    base.set(x, y, p);
                }
            }
        }
        if self.style.is_empty() {
            Cow::Owned(base)
        } else {
            Cow::Owned(self.style.render(&base))
        }
    }

    /// Effective alpha of one pixel: its own alpha, times the layer mask,
    /// times the layer opacity.
    #[inline]
    pub fn effective_alpha(&self, x: i64, y: i64) -> f32 {
        let a = self.pixels.get(x, y).a as f32 / 255.0;
        let m = self
            .mask
            .as_ref()
            .map_or(1.0, |m| m.get(x, y) as f32 / 255.0);
        a * m * self.opacity.clamp(0.0, 1.0)
    }

    /// The pixel as the compositor sees it, with mask and opacity folded in.
    #[inline]
    pub fn composited_pixel(&self, x: i64, y: i64) -> Rgba {
        let p = self.pixels.get(x, y);
        let a = self.effective_alpha(x, y);
        Rgba::new(p.r, p.g, p.b, crate::color::to_u8(a * 255.0))
    }

    /// Adds a mask that starts fully revealed.
    pub fn add_mask(&mut self) -> Result<(), PixmapError> {
        if self.mask.is_none() {
            self.mask = Some(Mask::new(self.width(), self.height(), 255)?);
        }
        Ok(())
    }

    /// Bakes the mask into the pixel alpha and drops it.
    pub fn apply_mask(&mut self) {
        let Some(mask) = self.mask.take() else { return };
        for y in 0..self.height() as i64 {
            for x in 0..self.width() as i64 {
                let mut p = self.pixels.get(x, y);
                p.a = ((p.a as u16 * mask.get(x, y) as u16) / 255) as u8;
                self.pixels.set(x, y, p);
            }
        }
    }

    /// Resizes the layer and any mask to a new document size.
    pub fn resize_to(&mut self, w: u32, h: u32) -> Result<(), PixmapError> {
        self.pixels = self.pixels.resized(w, h)?;
        if let Some(m) = &self.mask {
            // Masks resample through a pixmap so they share one code path.
            let as_px = Pixmap::from_raw(
                m.width(),
                m.height(),
                m.data().iter().flat_map(|&v| [v, v, v, 255]).collect(),
            )?;
            let scaled = as_px.resized(w, h)?;
            let gray: Vec<u8> = scaled.data().chunks_exact(4).map(|c| c[0]).collect();
            self.mask = Some(Mask::from_raw(w, h, gray)?);
        }
        Ok(())
    }
}

/// Straight-alpha source-over, exposed for the document's path painting.
pub(crate) fn source_over_pub(src: Rgba, dst: Rgba) -> Rgba {
    source_over(src, dst)
}

/// Straight-alpha source-over, for laying a fill and then a stroke into the
/// same buffer.
fn source_over(src: Rgba, dst: Rgba) -> Rgba {
    let sa = src.a as f32 / 255.0;
    let da = dst.a as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return Rgba::new(0, 0, 0, 0);
    }
    let ch = |s: u8, d: u8| {
        let v = (s as f32 * sa + d as f32 * da * (1.0 - sa)) / out_a;
        crate::color::to_u8(v)
    };
    Rgba::new(
        ch(src.r, dst.r),
        ch(src.g, dst.g),
        ch(src.b, dst.b),
        crate::color::to_u8(out_a * 255.0),
    )
}

/// Lays `colour` into `dst` wherever `mask` has coverage, compositing over
/// whatever is already there.
fn paint_through(dst: &mut Pixmap, mask: &Mask, colour: Rgba) {
    let (w, h) = (dst.width() as i64, dst.height() as i64);
    for y in 0..h {
        for x in 0..w {
            let cover = mask.get(x, y);
            if cover == 0 {
                continue;
            }
            let mut src = colour;
            src.a = ((colour.a as u16 * cover as u16) / 255) as u8;
            let under = dst.get(x, y);
            dst.set(x, y, source_over(src, under));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> Layer {
        Layer::filled(LayerId(1), "Test", 4, 4, Rgba::rgb(10, 20, 30)).unwrap()
    }

    #[test]
    fn effective_alpha_folds_in_mask_and_opacity() {
        let mut l = layer();
        assert_eq!(l.effective_alpha(0, 0), 1.0);

        l.opacity = 0.5;
        assert!((l.effective_alpha(0, 0) - 0.5).abs() < 1e-6);

        l.add_mask().unwrap();
        l.mask.as_mut().unwrap().set(0, 0, 0);
        assert_eq!(l.effective_alpha(0, 0), 0.0);
        assert!((l.effective_alpha(1, 1) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn apply_mask_bakes_alpha_and_removes_the_mask() {
        let mut l = layer();
        l.add_mask().unwrap();
        l.mask.as_mut().unwrap().set(2, 2, 0);
        l.apply_mask();
        assert!(l.mask.is_none());
        assert_eq!(l.pixels.get(2, 2).a, 0);
        assert_eq!(l.pixels.get(0, 0).a, 255);
    }

    #[test]
    fn adding_a_mask_twice_keeps_the_first() {
        let mut l = layer();
        l.add_mask().unwrap();
        l.mask.as_mut().unwrap().set(1, 1, 7);
        l.add_mask().unwrap();
        assert_eq!(l.mask.as_ref().unwrap().get(1, 1), 7);
    }

    #[test]
    fn resize_scales_pixels_and_mask_together() {
        let mut l = layer();
        l.add_mask().unwrap();
        l.resize_to(8, 8).unwrap();
        assert_eq!((l.width(), l.height()), (8, 8));
        let m = l.mask.as_ref().unwrap();
        assert_eq!((m.width(), m.height()), (8, 8));
        assert_eq!(m.get(4, 4), 255);
    }
}
