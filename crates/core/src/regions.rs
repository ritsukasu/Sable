//! Layer comps, artboards and slices.
//!
//! A *comp* is a saved arrangement of the layers: which are visible, how
//! opaque, how blended and with which effects. An *artboard* or a *slice* is
//! a named rectangle of the canvas that exports as its own image. Layers are
//! canvas-sized in Sable, so an artboard is a region of one canvas rather than
//! a separate canvas of its own.

use crate::blend::BlendMode;
use crate::color::Rgba;
use crate::document::{DocError, Document};
use crate::layer::LayerId;
use crate::pixmap::Pixmap;
use crate::style::LayerStyle;
use serde::{Deserialize, Serialize};

/// The largest region we will render: keeps a typo from asking for gigabytes.
pub const MAX_REGION: u32 = 16_384;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompLayerState {
    pub id: LayerId,
    pub visible: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    pub style: LayerStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerComp {
    pub name: String,
    pub states: Vec<CompLayerState>,
}

/// Which list a region lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RegionKind {
    Artboard,
    Slice,
}

/// A named rectangle. `background` fills what is transparent when it is
/// exported (artboards use it; slices ignore it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub background: Option<Rgba>,
}

/// Which part of a region a drag has hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionHandle {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
    /// The whole rectangle.
    Move,
}

impl Region {
    /// The region after dragging `handle` by (`dx`, `dy`) image pixels. Edges
    /// the handle does not own stay put, the region keeps at least one pixel
    /// and stays inside a canvas of `bounds` (width, height).
    pub fn dragged(&self, handle: RegionHandle, dx: i32, dy: i32, bounds: (u32, u32)) -> Region {
        use RegionHandle::*;
        let (bw, bh) = (bounds.0 as i64, bounds.1 as i64);
        let (mut l, mut t) = (self.x as i64, self.y as i64);
        let (mut r, mut b) = (l + self.width as i64, t + self.height as i64);
        let (dx, dy) = (dx as i64, dy as i64);
        if handle == Move {
            let (w, h) = (r - l, b - t);
            l = (l + dx).clamp(0, (bw - w).max(0));
            t = (t + dy).clamp(0, (bh - h).max(0));
            r = l + w;
            b = t + h;
        } else {
            if matches!(handle, West | NorthWest | SouthWest) {
                l = (l + dx).clamp(0, r - 1);
            }
            if matches!(handle, East | NorthEast | SouthEast) {
                r = (r + dx).clamp(l + 1, bw.max(l + 1));
            }
            if matches!(handle, North | NorthEast | NorthWest) {
                t = (t + dy).clamp(0, b - 1);
            }
            if matches!(handle, South | SouthEast | SouthWest) {
                b = (b + dy).clamp(t + 1, bh.max(t + 1));
            }
        }
        Region {
            x: l as i32,
            y: t as i32,
            width: (r - l) as u32,
            height: (b - t) as u32,
            ..self.clone()
        }
    }

    /// Checks the region has a name, a size, and touches `doc`'s canvas.
    pub fn validate(&self, doc: &Document) -> Result<(), DocError> {
        if self.name.trim().is_empty() {
            return Err(DocError::Invalid("a region needs a name".into()));
        }
        if self.width == 0
            || self.height == 0
            || self.width > MAX_REGION
            || self.height > MAX_REGION
        {
            return Err(DocError::Invalid(format!(
                "a region must be 1 to {MAX_REGION} pixels each way"
            )));
        }
        let (x1, y1) = (
            self.x as i64 + self.width as i64,
            self.y as i64 + self.height as i64,
        );
        if x1 <= 0
            || y1 <= 0
            || self.x as i64 >= doc.width as i64
            || self.y as i64 >= doc.height as i64
        {
            return Err(DocError::Invalid("the region is outside the canvas".into()));
        }
        Ok(())
    }
}

impl Document {
    /// Saves the current layer arrangement under `name`.
    pub fn capture_comp(&self, name: &str) -> LayerComp {
        LayerComp {
            name: name.trim().to_string(),
            states: self
                .layers
                .iter()
                .map(|l| CompLayerState {
                    id: l.id,
                    visible: l.visible,
                    opacity: l.opacity,
                    blend: l.blend,
                    style: l.style,
                })
                .collect(),
        }
    }

    /// Puts layers back as a comp recorded them. Layers made or deleted since
    /// are left alone.
    pub fn restore_comp(&mut self, index: usize) -> Result<(), DocError> {
        let comp = self
            .comps
            .get(index)
            .cloned()
            .ok_or_else(|| DocError::Invalid(format!("there is no layer comp {index}")))?;
        for s in comp.states {
            if let Some(l) = self.layers.iter_mut().find(|l| l.id == s.id) {
                l.visible = s.visible;
                l.opacity = s.opacity;
                l.blend = s.blend;
                l.style = s.style;
            }
        }
        Ok(())
    }

    /// The flattened picture inside `region`. Anywhere the region leaves the
    /// canvas is transparent, or the region's background when it has one.
    pub fn render_region(&self, region: &Region) -> Result<Pixmap, DocError> {
        region.validate(self)?;
        let flat = self.composite()?;
        let mut out = match region.background {
            Some(c) => Pixmap::filled(region.width, region.height, c)?,
            None => Pixmap::new(region.width, region.height)?,
        };
        if let Some(part) = flat.crop(
            region.x as i64,
            region.y as i64,
            region.width,
            region.height,
        ) {
            let ox = (region.x as i64).max(0) - region.x as i64;
            let oy = (region.y as i64).max(0) - region.y as i64;
            out.draw_over(&part, ox, oy, 1.0);
        }
        Ok(out)
    }
}
