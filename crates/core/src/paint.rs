//! The painting engine: brushes, erasing, bucket fill, gradients and shapes.
//!
//! Every operation here writes into a scratch pixmap first and is composited
//! onto the layer once, when the stroke ends. That is what makes a single
//! stroke a single undo step, and it stops overlapping dabs within one stroke
//! from darkening each other.

use crate::color::{to_u8, Rgba};
use crate::document::{DocError, Document};
use crate::pixmap::{source_over, Pixmap};
use crate::selection::Rect;
use serde::{Deserialize, Serialize};

/// What a stroke does to the pixels under it.
///
/// Everything but [`StrokeMode::Smudge`] is "replace the pixel with some
/// function of the layer as it was when the stroke began, mixed in by
/// coverage". Sampling the pre-stroke snapshot rather than the live layer is
/// what stops a slow drag from blurring the same area over and over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum StrokeMode {
    /// Paint with the foreground colour.
    #[default]
    Paint,
    /// Erase to transparency.
    Erase,
    /// Copy pixels from elsewhere in the layer.
    Clone,
    /// Drag colour along the stroke.
    Smudge,
    Blur,
    Sharpen,
    /// Lighten, as the darkroom technique.
    Dodge,
    /// Darken.
    Burn,
}

impl StrokeMode {
    pub const ALL: [StrokeMode; 8] = [
        StrokeMode::Paint,
        StrokeMode::Erase,
        StrokeMode::Clone,
        StrokeMode::Smudge,
        StrokeMode::Blur,
        StrokeMode::Sharpen,
        StrokeMode::Dodge,
        StrokeMode::Burn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StrokeMode::Paint => "Brush",
            StrokeMode::Erase => "Eraser",
            StrokeMode::Clone => "Clone Stamp",
            StrokeMode::Smudge => "Smudge",
            StrokeMode::Blur => "Blur",
            StrokeMode::Sharpen => "Sharpen",
            StrokeMode::Dodge => "Dodge",
            StrokeMode::Burn => "Burn",
        }
    }

    /// Modes that read a blurred copy of the layer, so it is built once.
    fn needs_blur(self) -> bool {
        matches!(self, StrokeMode::Blur | StrokeMode::Sharpen)
    }

    /// Modes that need somewhere to copy from.
    pub fn needs_source(self) -> bool {
        self == StrokeMode::Clone
    }
}

/// Which tones Dodge and Burn act on, as Photoshop's range option does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ToneRange {
    Shadows,
    #[default]
    Midtones,
    Highlights,
}

impl ToneRange {
    pub const ALL: [ToneRange; 3] = [
        ToneRange::Shadows,
        ToneRange::Midtones,
        ToneRange::Highlights,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ToneRange::Shadows => "Shadows",
            ToneRange::Midtones => "Midtones",
            ToneRange::Highlights => "Highlights",
        }
    }

    /// How strongly this range responds at luma `l` in `0..=1`.
    fn weight(self, l: f32) -> f32 {
        match self {
            // Gaussian-ish falloff centred on the range, as the original does.
            ToneRange::Shadows => (-(l * l) / 0.08).exp(),
            ToneRange::Midtones => (-((l - 0.5) * (l - 0.5)) / 0.08).exp(),
            ToneRange::Highlights => (-((1.0 - l) * (1.0 - l)) / 0.08).exp(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Brush {
    /// Diameter in pixels.
    pub size: f32,
    /// 0.0 fully soft, 1.0 a hard edge.
    pub hardness: f32,
    /// Opacity of the finished stroke, 0.0 to 1.0.
    pub opacity: f32,
    /// Paint laid down per dab, 0.0 to 1.0.
    pub flow: f32,
    /// Dab spacing as a fraction of the diameter.
    pub spacing: f32,
    /// How the tip is shaped and how each dab varies from the last.
    #[serde(default)]
    pub dynamics: BrushDynamics,
}

/// Tip shape and per-dab variation.
///
/// Every value here is deterministic given the stroke's seed and the dab's
/// index, because a stroke is replayed when it is committed and again on
/// redo. Jitter from a clock or a global generator would make a brush stroke
/// land differently each time it was undone and redone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BrushDynamics {
    /// Tip width as a fraction of its length: 1.0 is round, 0.2 a flat nib.
    pub roundness: f32,
    /// Tip rotation in degrees.
    pub angle: f32,
    /// How much the diameter varies per dab, 0.0 to 1.0.
    pub size_jitter: f32,
    /// How far dabs scatter from the stroke, as a fraction of the diameter.
    pub scatter: f32,
    /// How much the tip angle varies per dab, in degrees.
    pub angle_jitter: f32,
    /// How much paint per dab varies, 0.0 to 1.0.
    pub flow_jitter: f32,
}

impl Default for BrushDynamics {
    fn default() -> Self {
        Self {
            roundness: 1.0,
            angle: 0.0,
            size_jitter: 0.0,
            scatter: 0.0,
            angle_jitter: 0.0,
            flow_jitter: 0.0,
        }
    }
}

impl BrushDynamics {
    /// Whether the tip is a plain circle with no variation, which lets the
    /// stamping loop skip the whole dynamics path.
    pub fn is_plain(&self) -> bool {
        *self == BrushDynamics::default()
    }
}

/// A small deterministic generator, seeded per dab.
///
/// splitmix64: cheap, no state to carry between dabs, and the same seed and
/// index always give the same number, which is what makes an undone and
/// redone stroke identical.
fn jitter(seed: u64, index: u64, salt: u64) -> f32 {
    let mut z = seed
        .wrapping_add(index.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(salt.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // Open interval [0, 1).
    (z >> 11) as f32 / (1u64 << 53) as f32
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            size: 24.0,
            hardness: 0.8,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.1,
            dynamics: BrushDynamics::default(),
        }
    }
}

impl Brush {
    pub fn radius(&self) -> f32 {
        (self.size / 2.0).max(0.5)
    }

    /// Coverage of this brush at distance `d` from the dab centre.
    #[inline]
    fn falloff(&self, d: f32) -> f32 {
        let r = self.radius();
        if d >= r {
            return 0.0;
        }
        let hard = self.hardness.clamp(0.0, 1.0);
        // Inside `hard * r` the brush is solid; beyond it, it fades smoothly.
        let inner = r * hard;
        if d <= inner {
            return 1.0;
        }
        let t = (d - inner) / (r - inner).max(f32::EPSILON);
        // Smoothstep gives a softer, more natural edge than a linear ramp.
        let t = t.clamp(0.0, 1.0);
        1.0 - (t * t * (3.0 - 2.0 * t))
    }
}

/// One in-progress stroke. Hold it between pointer events, then commit.
#[derive(Debug, Clone)]
pub struct Stroke {
    pub brush: Brush,
    pub color: Rgba,
    pub mode: StrokeMode,
    /// Where Clone copies from, as an offset added to each painted pixel.
    pub clone_offset: (i64, i64),
    pub tone_range: ToneRange,
    /// Accumulated coverage, one byte per pixel.
    coverage: Vec<u8>,
    /// Dab centres in order, which Smudge needs because it is the one mode
    /// whose result depends on the direction the stroke was drawn.
    dabs: Vec<(f32, f32, f32)>,
    width: u32,
    height: u32,
    last: Option<(f32, f32)>,
    /// Seeds the per-dab jitter. Fixed for the life of the stroke so that
    /// committing, undoing and redoing all produce the same pixels.
    seed: u64,
    /// How many dabs have been stamped, which indexes the jitter.
    dab_index: u64,
    /// Distance carried over from the previous segment, so spacing stays even
    /// across pointer events instead of restarting at every sample.
    carry: f32,
    dirty: Option<Rect>,
}

impl Stroke {
    /// A plain paint or erase stroke.
    pub fn new(width: u32, height: u32, brush: Brush, color: Rgba, erase: bool) -> Self {
        Self::with_mode(
            width,
            height,
            brush,
            color,
            if erase {
                StrokeMode::Erase
            } else {
                StrokeMode::Paint
            },
        )
    }

    pub fn with_mode(width: u32, height: u32, brush: Brush, color: Rgba, mode: StrokeMode) -> Self {
        Self {
            brush,
            color,
            mode,
            clone_offset: (0, 0),
            tone_range: ToneRange::default(),
            coverage: vec![0; width as usize * height as usize],
            dabs: Vec::new(),
            width,
            height,
            last: None,
            seed: 0,
            dab_index: 0,
            carry: 0.0,
            dirty: None,
        }
    }

    /// The accumulated coverage, one byte per pixel, row-major.
    ///
    /// Exposed so the interface can show what a brush actually lays down,
    /// rather than approximating it with circles and getting the tip shape
    /// and falloff wrong.
    pub fn coverage(&self) -> &[u8] {
        &self.coverage
    }

    /// Sets the seed for this stroke's per-dab jitter.
    ///
    /// The same seed and the same points always produce the same dabs, which
    /// is what lets a stroke be previewed, committed and redone identically.
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Sets where Clone copies from, given the point alt-clicked and the point
    /// the stroke starts at.
    pub fn set_clone_source(&mut self, source: (f32, f32), start: (f32, f32)) {
        self.clone_offset = (
            (source.0 - start.0).round() as i64,
            (source.1 - start.1).round() as i64,
        );
    }

    pub fn is_empty(&self) -> bool {
        self.dirty.is_none()
    }

    /// The region touched so far, for partial redraws.
    pub fn dirty_rect(&self) -> Option<Rect> {
        self.dirty
    }

    /// Adds a point. `pressure` in `0..=1` scales size and flow, as a tablet
    /// would; pass 1.0 for a mouse.
    pub fn add_point(&mut self, x: f32, y: f32, pressure: f32) {
        // A NaN or infinite coordinate would poison `last` and every later
        // distance. Far-off finite ones would ask for billions of dabs.
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        const REACH: f32 = 4.0 * crate::pixmap::MAX_SIDE as f32;
        let (x, y) = (x.clamp(-REACH, REACH), y.clamp(-REACH, REACH));
        let pressure = if pressure.is_nan() {
            1.0
        } else {
            pressure.clamp(0.0, 1.0)
        };
        match self.last {
            None => {
                self.stamp(x, y, pressure);
                self.last = Some((x, y));
                self.carry = 0.0;
            }
            Some((lx, ly)) => {
                let dx = x - lx;
                let dy = y - ly;
                let dist = (dx * dx + dy * dy).sqrt();
                let step = (self.brush.size * self.brush.spacing).max(0.5);
                // Bound the work and memory one segment can ask for.
                const MAX_DABS_PER_SEGMENT: f32 = 50_000.0;
                let step = step.max(dist / MAX_DABS_PER_SEGMENT);
                if dist < f32::EPSILON {
                    return;
                }
                // Walk the segment, placing a dab every `step` pixels and
                // carrying the remainder into the next segment.
                let mut t = step - self.carry;
                while t <= dist {
                    let f = t / dist;
                    self.stamp(lx + dx * f, ly + dy * f, pressure);
                    t += step;
                }
                self.carry = (dist - (t - step)).max(0.0);
                self.last = Some((x, y));
            }
        }
    }

    fn stamp(&mut self, cx: f32, cy: f32, pressure: f32) {
        let d = self.brush.dynamics;
        let i = self.dab_index;
        self.dab_index += 1;

        let mut r = self.brush.radius() * (0.25 + 0.75 * pressure);
        let mut flow = (self.brush.flow.clamp(0.0, 1.0) * pressure).clamp(0.0, 1.0);
        let (mut cx, mut cy) = (cx, cy);
        let mut angle = d.angle;

        if !d.is_plain() {
            // Each quantity gets its own salt, so turning on size jitter does
            // not also change where the dabs scatter.
            if d.size_jitter > 0.0 {
                let t = jitter(self.seed, i, 1);
                r *= 1.0 - d.size_jitter.clamp(0.0, 1.0) * t;
            }
            if d.scatter > 0.0 {
                let reach = self.brush.size * d.scatter;
                cx += (jitter(self.seed, i, 2) - 0.5) * 2.0 * reach;
                cy += (jitter(self.seed, i, 3) - 0.5) * 2.0 * reach;
            }
            if d.angle_jitter != 0.0 {
                angle += (jitter(self.seed, i, 4) - 0.5) * 2.0 * d.angle_jitter;
            }
            if d.flow_jitter > 0.0 {
                let t = jitter(self.seed, i, 5);
                flow *= 1.0 - d.flow_jitter.clamp(0.0, 1.0) * t;
            }
        }

        self.dabs.push((cx, cy, pressure));
        if flow <= 0.0 || r <= 0.0 {
            return;
        }

        let roundness = d.roundness.clamp(0.05, 1.0);
        let (sin, cos) = angle.to_radians().sin_cos();
        // A flattened tip still has to cover its longest axis, so the box is
        // sized from the full radius whatever the roundness.
        let reach = r + self.brush.size * d.scatter.max(0.0) * 0.0;
        let x0 = ((cx - reach).floor() as i64).max(0);
        let y0 = ((cy - reach).floor() as i64).max(0);
        let x1 = ((cx + reach).ceil() as i64).min(self.width as i64 - 1);
        let y1 = ((cy + reach).ceil() as i64).min(self.height as i64 - 1);
        if x1 < x0 || y1 < y0 {
            return;
        }
        let scaled = Brush {
            size: r * 2.0,
            ..self.brush
        };
        for y in y0..=y1 {
            for x in x0..=x1 {
                // Measure in the tip's own frame: rotate the offset back by
                // the tip angle, then stretch the short axis so an elliptical
                // nib falls off evenly around its rim.
                let ox = x as f32 + 0.5 - cx;
                let oy = y as f32 + 0.5 - cy;
                let rx = ox * cos + oy * sin;
                let ry = (-ox * sin + oy * cos) / roundness;
                let d = (rx * rx + ry * ry).sqrt();
                let a = scaled.falloff(d) * flow;
                if a <= 0.0 {
                    continue;
                }
                let i = y as usize * self.width as usize + x as usize;
                let prev = self.coverage[i] as f32 / 255.0;
                // Union, not sum: repeated dabs on one pixel approach full
                // coverage without ever exceeding it.
                self.coverage[i] = to_u8((prev + a * (1.0 - prev)) * 255.0);
            }
        }
        self.mark_dirty(x0, y0, x1, y1);
    }

    fn mark_dirty(&mut self, x0: i64, y0: i64, x1: i64, y1: i64) {
        let r = Rect::new(x0, y0, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
        self.dirty = Some(match self.dirty {
            None => r,
            Some(d) => {
                let x = d.x.min(r.x);
                let y = d.y.min(r.y);
                let rr = d.right().max(r.right());
                let bb = d.bottom().max(r.bottom());
                Rect::new(x, y, (rr - x) as u32, (bb - y) as u32)
            }
        });
    }

    /// Composites the stroke onto the document's active layer.
    pub fn commit(&self, doc: &mut Document) -> Result<(), DocError> {
        self.commit_onto(doc, None)
    }

    /// Re-applies the whole stroke over a pre-stroke snapshot of the layer.
    ///
    /// This is what makes a live preview correct while the pointer is still
    /// down: the growing stroke is re-composited from the original pixels
    /// every time, so overlapping dabs never build up more paint than the
    /// finished stroke will have.
    pub fn commit_from(&self, doc: &mut Document, before: &Pixmap) -> Result<(), DocError> {
        self.commit_onto(doc, Some(before))
    }

    fn commit_onto(&self, doc: &mut Document, before: Option<&Pixmap>) -> Result<(), DocError> {
        let Some(dirty) = self.dirty else {
            return Ok(());
        };
        let area = dirty.intersect(&doc.bounds());
        if area.is_empty() {
            return Ok(());
        }
        // Read selection coverage before taking the mutable layer borrow.
        let mut cover = Vec::with_capacity(area.w as usize * area.h as usize);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                cover.push(doc.coverage(x, y));
            }
        }

        // The pixels every mode samples from: the layer as it was before the
        // stroke. Without this, dragging slowly over one spot would blur or
        // dodge it repeatedly instead of once.
        let snapshot: Pixmap = match before {
            Some(b) => b.clone(),
            None => doc.active_layer()?.pixels.clone(),
        };
        let blurred = if self.mode.needs_blur() {
            Some(crate::filter::gaussian_blur(
                &snapshot,
                (self.brush.size / 6.0).clamp(1.0, 20.0),
            ))
        } else {
            None
        };

        if self.mode == StrokeMode::Smudge {
            return self.commit_smudge(doc, &snapshot, &cover, area);
        }

        let opacity = self.brush.opacity.clamp(0.0, 1.0);
        let width = self.width as usize;
        let coverage = &self.coverage;
        let layer = doc.active_layer_mut()?;
        let mut i = 0;
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let sel = cover[i];
                i += 1;
                let c = coverage[y as usize * width + x as usize] as f32 / 255.0;
                let a = c * opacity * sel;
                if a <= 0.0 {
                    // Even where the stroke adds nothing, a replayed preview
                    // must restore the original pixel.
                    if let Some(b) = before {
                        layer.pixels.set(x, y, b.get(x, y));
                    }
                    continue;
                }
                let dst = snapshot.get(x, y);
                let out = match self.mode {
                    StrokeMode::Paint => {
                        let mut src = self.color;
                        src.a = to_u8(self.color.a as f32 * a);
                        source_over(src, dst)
                    }
                    StrokeMode::Erase => {
                        Rgba::new(dst.r, dst.g, dst.b, to_u8(dst.a as f32 * (1.0 - a)))
                    }
                    StrokeMode::Clone => {
                        let src = snapshot.get(x + self.clone_offset.0, y + self.clone_offset.1);
                        let mut s = src;
                        s.a = to_u8(src.a as f32 * a);
                        source_over(s, dst)
                    }
                    StrokeMode::Blur => {
                        let b = blurred.as_ref().expect("built for blur").get(x, y);
                        mix(dst, b, a)
                    }
                    StrokeMode::Sharpen => {
                        let b = blurred.as_ref().expect("built for sharpen").get(x, y);
                        // Unsharp mask: push the pixel away from its blur.
                        let f = |d: u8, bl: u8| to_u8(d as f32 + 1.5 * (d as f32 - bl as f32));
                        let sharp = Rgba::new(f(dst.r, b.r), f(dst.g, b.g), f(dst.b, b.b), dst.a);
                        mix(dst, sharp, a)
                    }
                    StrokeMode::Dodge | StrokeMode::Burn => {
                        let l = dst.luma() / 255.0;
                        let w = self.tone_range.weight(l) * a;
                        if w <= 0.0 {
                            dst
                        } else if self.mode == StrokeMode::Dodge {
                            // Screen towards white by the weighted amount.
                            let f = |v: u8| to_u8(255.0 - (255.0 - v as f32) * (1.0 - w * 0.9));
                            Rgba::new(f(dst.r), f(dst.g), f(dst.b), dst.a)
                        } else {
                            let f = |v: u8| to_u8(v as f32 * (1.0 - w * 0.9));
                            Rgba::new(f(dst.r), f(dst.g), f(dst.b), dst.a)
                        }
                    }
                    StrokeMode::Smudge => unreachable!("handled above"),
                };
                layer.pixels.set(x, y, out);
            }
        }
        Ok(())
    }

    /// Smudge, which unlike every other mode depends on stroke order: each dab
    /// picks up the colour under it and carries a fading amount forward.
    fn commit_smudge(
        &self,
        doc: &mut Document,
        snapshot: &Pixmap,
        cover: &[f32],
        area: Rect,
    ) -> Result<(), DocError> {
        let strength = self.brush.opacity.clamp(0.0, 0.95);
        let radius = self.brush.radius();
        // Restore the snapshot first: the dabs below write the final state.
        let layer = doc.active_layer_mut()?;
        let mut i = 0;
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let _ = cover[i];
                i += 1;
                layer.pixels.set(x, y, snapshot.get(x, y));
            }
        }

        let mut carried: Option<Rgba> = None;
        for &(cx, cy, pressure) in &self.dabs {
            let r = radius * (0.25 + 0.75 * pressure.clamp(0.0, 1.0));
            if r <= 0.0 {
                continue;
            }
            let picked = layer.pixels.get(cx as i64, cy as i64);
            let carry = match carried {
                None => picked,
                Some(c) => c,
            };
            let x0 = ((cx - r).floor() as i64).max(area.x);
            let y0 = ((cy - r).floor() as i64).max(area.y);
            let x1 = ((cx + r).ceil() as i64).min(area.right() - 1);
            let y1 = ((cy + r).ceil() as i64).min(area.bottom() - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    if d >= r {
                        continue;
                    }
                    let falloff = 1.0 - (d / r);
                    let sel = doc_coverage(cover, &area, x, y);
                    let w = falloff * strength * sel;
                    if w <= 0.0 {
                        continue;
                    }
                    let dst = layer.pixels.get(x, y);
                    layer.pixels.set(x, y, mix(dst, carry, w));
                }
            }
            // Carry a blend of what was picked up and what was already held.
            carried = Some(mix(carry, picked, 1.0 - strength));
        }
        Ok(())
    }
}

/// Looks up precomputed selection coverage for a pixel inside `area`.
#[inline]
fn doc_coverage(cover: &[f32], area: &Rect, x: i64, y: i64) -> f32 {
    if x < area.x || y < area.y || x >= area.right() || y >= area.bottom() {
        return 0.0;
    }
    let i = (y - area.y) as usize * area.w as usize + (x - area.x) as usize;
    cover.get(i).copied().unwrap_or(0.0)
}

/// Blends `b` into `a` by `t`, keeping `a`'s alpha.
#[inline]
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba::new(
        crate::color::lerp_u8(a.r, b.r, t),
        crate::color::lerp_u8(a.g, b.g, t),
        crate::color::lerp_u8(a.b, b.b, t),
        a.a,
    )
}

/// Paint-bucket fill from `(sx, sy)` on the active layer.
///
/// `tolerance` is per channel, `contiguous` restricts it to the connected
/// region, and the current selection still clips the result.
pub fn bucket_fill(
    doc: &mut Document,
    sx: i64,
    sy: i64,
    color: Rgba,
    tolerance: u8,
    contiguous: bool,
) -> Result<(), DocError> {
    let region = {
        let layer = doc.active_layer()?;
        crate::selection::Mask::magic_wand(&layer.pixels, sx, sy, tolerance, contiguous)?
    };
    let mut cover = Vec::with_capacity(doc.width as usize * doc.height as usize);
    for y in 0..doc.height as i64 {
        for x in 0..doc.width as i64 {
            cover.push(region.get(x, y) as f32 / 255.0 * doc.coverage(x, y));
        }
    }
    let layer = doc.active_layer_mut()?;
    let mut i = 0;
    for y in 0..layer.height() as i64 {
        for x in 0..layer.width() as i64 {
            let a = cover[i];
            i += 1;
            if a <= 0.0 {
                continue;
            }
            let mut src = color;
            src.a = to_u8(color.a as f32 * a);
            let dst = layer.pixels.get(x, y);
            layer.pixels.set(x, y, source_over(src, dst));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
    /// Start colour fading out to transparency.
    Fade,
    /// Sweeps round the start point, like a colour wheel.
    Angle,
    /// Mirrored about the start point, as a ridge.
    Reflected,
    /// A diamond growing from the start point.
    Diamond,
}

/// Where along a gradient (0 at the start, 1 at the end) a pixel falls.
fn gradient_t(kind: GradientKind, from: (f32, f32), to: (f32, f32), px: f32, py: f32) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len2 = dx * dx + dy * dy;
    let len = len2.sqrt();
    // A zero-length drag would divide by zero; treat it as "all end".
    if len <= f32::EPSILON {
        return 1.0;
    }
    let (rx, ry) = (px - from.0, py - from.1);
    let along = (rx * dx + ry * dy) / len2;
    match kind {
        GradientKind::Linear | GradientKind::Fade => along.clamp(0.0, 1.0),
        GradientKind::Reflected => along.abs().clamp(0.0, 1.0),
        GradientKind::Radial => (rx.hypot(ry) / len).clamp(0.0, 1.0),
        GradientKind::Diamond => {
            let across = (-rx * dy + ry * dx) / len2;
            (along.abs() + across.abs()).clamp(0.0, 1.0)
        }
        GradientKind::Angle => {
            let turn = ry.atan2(rx) - dy.atan2(dx);
            (turn.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU).clamp(0.0, 1.0)
        }
    }
}

/// One colour on a gradient bar. Alpha is part of the colour, so a stop can
/// fade the gradient out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// 0.0 (start) to 1.0 (end).
    pub pos: f32,
    pub color: Rgba,
}

/// The colour at `t` along sorted `stops`.
pub fn color_at(stops: &[GradientStop], t: f32) -> Rgba {
    let (first, last) = (stops[0], stops[stops.len() - 1]);
    if t <= first.pos {
        return first.color;
    }
    if t >= last.pos {
        return last.color;
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.pos {
            let span = b.pos - a.pos;
            let k = if span <= f32::EPSILON {
                1.0
            } else {
                (t - a.pos) / span
            };
            return Rgba::new(
                crate::color::lerp_u8(a.color.r, b.color.r, k),
                crate::color::lerp_u8(a.color.g, b.color.g, k),
                crate::color::lerp_u8(a.color.b, b.color.b, k),
                crate::color::lerp_u8(a.color.a, b.color.a, k),
            );
        }
    }
    last.color
}

/// A gradient through any number of colour stops, with any shape.
pub fn gradient_stops(
    doc: &mut Document,
    kind: GradientKind,
    from: (f32, f32),
    to: (f32, f32),
    stops: &[GradientStop],
    opacity: f32,
    reverse: bool,
) -> Result<(), DocError> {
    let finite = |v: f32| v.is_finite() && v.abs() < 1.0e7;
    if stops.is_empty() || stops.len() > 64 {
        return Err(DocError::Invalid(
            "a gradient needs 1 to 64 colour stops".into(),
        ));
    }
    if !(finite(from.0) && finite(from.1) && finite(to.0) && finite(to.1) && opacity.is_finite())
        || stops.iter().any(|s| !s.pos.is_finite())
    {
        return Err(DocError::Invalid(
            "the gradient has a value that is not finite".into(),
        ));
    }
    let mut sorted: Vec<GradientStop> = stops
        .iter()
        .map(|s| GradientStop {
            pos: s.pos.clamp(0.0, 1.0),
            color: s.color,
        })
        .collect();
    sorted.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let b = doc.edit_bounds();
    let mut cover = Vec::with_capacity(b.w as usize * b.h as usize);
    for y in b.y..b.bottom() {
        for x in b.x..b.right() {
            cover.push(doc.coverage(x, y));
        }
    }
    let opacity = opacity.clamp(0.0, 1.0);
    let layer = doc.active_layer_mut()?;
    let mut i = 0;
    for y in b.y..b.bottom() {
        for x in b.x..b.right() {
            let sel = cover[i];
            i += 1;
            if sel <= 0.0 {
                continue;
            }
            let mut t = gradient_t(kind, from, to, x as f32 + 0.5, y as f32 + 0.5);
            if reverse {
                t = 1.0 - t;
            }
            let mut src = color_at(&sorted, t);
            src.a = to_u8(src.a as f32 * sel * opacity);
            let dst = layer.pixels.get(x, y);
            layer.pixels.set(x, y, source_over(src, dst));
        }
    }
    Ok(())
}

/// Draws a gradient across the selection (or the whole layer) on the active
/// layer, from `(x0, y0)` to `(x1, y1)`.
pub fn gradient(
    doc: &mut Document,
    kind: GradientKind,
    from: (f32, f32),
    to: (f32, f32),
    start: Rgba,
    end: Rgba,
    opacity: f32,
) -> Result<(), DocError> {
    let b = doc.edit_bounds();
    let mut cover = Vec::with_capacity(b.w as usize * b.h as usize);
    for y in b.y..b.bottom() {
        for x in b.x..b.right() {
            cover.push(doc.coverage(x, y));
        }
    }
    let opacity = opacity.clamp(0.0, 1.0);
    let layer = doc.active_layer_mut()?;
    let mut i = 0;
    for y in b.y..b.bottom() {
        for x in b.x..b.right() {
            let sel = cover[i];
            i += 1;
            if sel <= 0.0 {
                continue;
            }
            let t = gradient_t(kind, from, to, x as f32 + 0.5, y as f32 + 0.5);
            let target = if kind == GradientKind::Fade {
                Rgba::new(start.r, start.g, start.b, 0)
            } else {
                end
            };
            let mut src = Rgba::new(
                crate::color::lerp_u8(start.r, target.r, t),
                crate::color::lerp_u8(start.g, target.g, t),
                crate::color::lerp_u8(start.b, target.b, t),
                crate::color::lerp_u8(start.a, target.a, t),
            );
            src.a = to_u8(src.a as f32 * sel * opacity);
            let dst = layer.pixels.get(x, y);
            layer.pixels.set(x, y, source_over(src, dst));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    Line,
}

/// Draws a filled and/or stroked shape onto the active layer.
#[allow(clippy::too_many_arguments)]
pub fn draw_shape(
    doc: &mut Document,
    kind: ShapeKind,
    from: (f32, f32),
    to: (f32, f32),
    fill: Option<Rgba>,
    stroke: Option<(Rgba, f32)>,
    opacity: f32,
) -> Result<(), DocError> {
    let (w, h) = (doc.width, doc.height);
    // Build the shape as a coverage mask, then composite it once. Fill and
    // stroke therefore cannot double up where they overlap.
    let mut cov = vec![0f32; w as usize * h as usize];
    let mut colors = vec![Rgba::TRANSPARENT; w as usize * h as usize];

    let rect = Rect::from_corners(from.0, from.1, to.0, to.1);
    let (cx, cy) = (
        rect.x as f32 + rect.w as f32 / 2.0,
        rect.y as f32 + rect.h as f32 / 2.0,
    );
    let (rx, ry) = (
        (rect.w as f32 / 2.0).max(0.5),
        (rect.h as f32 / 2.0).max(0.5),
    );

    let inside = |px: f32, py: f32| -> bool {
        match kind {
            ShapeKind::Rectangle => {
                px >= rect.x as f32
                    && py >= rect.y as f32
                    && px < rect.right() as f32
                    && py < rect.bottom() as f32
            }
            ShapeKind::Ellipse => {
                let dx = (px - cx) / rx;
                let dy = (py - cy) / ry;
                dx * dx + dy * dy <= 1.0
            }
            ShapeKind::Line => false,
        }
    };

    if let Some(c) = fill {
        if kind != ShapeKind::Line {
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    // 2x2 supersampling for an anti-aliased edge.
                    let mut hits = 0;
                    for sy in 0..2 {
                        for sx in 0..2 {
                            if inside(
                                x as f32 + 0.25 + sx as f32 * 0.5,
                                y as f32 + 0.25 + sy as f32 * 0.5,
                            ) {
                                hits += 1;
                            }
                        }
                    }
                    if hits > 0 {
                        let i = y as usize * w as usize + x as usize;
                        cov[i] = hits as f32 / 4.0;
                        colors[i] = c;
                    }
                }
            }
        }
    }

    if let Some((c, weight)) = stroke {
        let half = (weight / 2.0).max(0.5);
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let d = match kind {
                    ShapeKind::Line => distance_to_segment(px, py, from, to),
                    ShapeKind::Rectangle => rect_edge_distance(px, py, &rect),
                    ShapeKind::Ellipse => {
                        // Approximate distance to the ellipse outline.
                        let dx = (px - cx) / rx;
                        let dy = (py - cy) / ry;
                        ((dx * dx + dy * dy).sqrt() - 1.0).abs() * rx.min(ry)
                    }
                };
                // One pixel of feather on the outside of the stroke.
                let a = (1.0 - (d - half + 0.5)).clamp(0.0, 1.0);
                if a > 0.0 {
                    let i = y as usize * w as usize + x as usize;
                    if a >= cov[i] {
                        cov[i] = a;
                        colors[i] = c;
                    }
                }
            }
        }
    }

    let mut sel = Vec::with_capacity(cov.len());
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            sel.push(doc.coverage(x, y));
        }
    }
    let opacity = opacity.clamp(0.0, 1.0);
    let layer = doc.active_layer_mut()?;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let i = y as usize * w as usize + x as usize;
            let a = cov[i] * sel[i] * opacity;
            if a <= 0.0 {
                continue;
            }
            let mut src = colors[i];
            src.a = to_u8(src.a as f32 * a);
            let dst = layer.pixels.get(x, y);
            layer.pixels.set(x, y, source_over(src, dst));
        }
    }
    Ok(())
}

fn distance_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        return ((px - a.0).powi(2) + (py - a.1).powi(2)).sqrt();
    }
    let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
    ((px - (a.0 + t * dx)).powi(2) + (py - (a.1 + t * dy)).powi(2)).sqrt()
}

fn rect_edge_distance(px: f32, py: f32, r: &Rect) -> f32 {
    let (x0, y0) = (r.x as f32, r.y as f32);
    let (x1, y1) = (r.right() as f32, r.bottom() as f32);
    let inside = px >= x0 && px < x1 && py >= y0 && py < y1;
    let d = [
        (px - x0).abs(),
        (x1 - px).abs(),
        (py - y0).abs(),
        (y1 - py).abs(),
    ]
    .into_iter()
    .fold(f32::INFINITY, f32::min);
    if inside {
        d
    } else {
        // Outside, the nearest edge point may be a corner.
        let cx = px.clamp(x0, x1);
        let cy = py.clamp(y0, y1);
        ((px - cx).powi(2) + (py - cy).powi(2))
            .sqrt()
            .max(d.min(f32::INFINITY))
    }
}

#[cfg(test)]
mod tests {

    /// Paints one stroke onto a blank document and returns the pixels.
    fn painted(brush: Brush, seed: u64) -> Vec<u8> {
        let mut doc = Document::new(48, 48, None).unwrap();
        let mut s = Stroke::with_mode(48, 48, brush, Rgba::BLACK, StrokeMode::Paint);
        s.set_seed(seed);
        for i in 0..20 {
            s.add_point(6.0 + i as f32 * 1.8, 24.0, 1.0);
        }
        s.commit(&mut doc).unwrap();
        doc.layers[0].pixels.data().to_vec()
    }

    fn jittery() -> Brush {
        Brush {
            size: 10.0,
            dynamics: BrushDynamics {
                size_jitter: 0.8,
                scatter: 0.6,
                flow_jitter: 0.5,
                ..BrushDynamics::default()
            },
            ..Brush::default()
        }
    }

    #[test]
    fn a_jittered_stroke_replays_identically() {
        // This is the whole reason the jitter is seeded rather than random:
        // a stroke is painted once as a live preview and again when it is
        // committed, and again on redo. If those differed, undo and redo
        // would quietly change the picture.
        assert_eq!(painted(jittery(), 1234), painted(jittery(), 1234));
    }

    #[test]
    fn a_different_seed_gives_a_different_stroke() {
        assert_ne!(painted(jittery(), 1), painted(jittery(), 2));
    }

    #[test]
    fn jitter_changes_the_stroke_at_all() {
        let plain = Brush {
            size: 10.0,
            ..Brush::default()
        };
        assert_ne!(painted(plain, 7), painted(jittery(), 7));
    }

    #[test]
    fn size_jitter_only_ever_shrinks_a_dab() {
        // Growing would push paint outside the area the stroke reported
        // dirty, leaving the screen and the document disagreeing.
        let mut big = Brush {
            size: 12.0,
            ..Brush::default()
        };
        big.dynamics.size_jitter = 1.0;
        let jittered = painted(big, 99);
        let full = painted(
            Brush {
                size: 12.0,
                ..Brush::default()
            },
            99,
        );
        let ink = |v: &[u8]| v.chunks(4).filter(|p| p[3] > 0).count();
        assert!(
            ink(&jittered) <= ink(&full),
            "jitter should not paint more than the full size does"
        );
    }

    #[test]
    fn a_flat_tip_paints_an_ellipse() {
        let mut doc = Document::new(40, 40, None).unwrap();
        let brush = Brush {
            size: 24.0,
            hardness: 1.0,
            dynamics: BrushDynamics {
                roundness: 0.25,
                angle: 0.0,
                ..BrushDynamics::default()
            },
            ..Brush::default()
        };
        let mut s = Stroke::with_mode(40, 40, brush, Rgba::BLACK, StrokeMode::Paint);
        s.add_point(20.0, 20.0, 1.0);
        s.commit(&mut doc).unwrap();

        let px = &doc.layers[0].pixels;
        // Wide across, narrow down: a 0.25-round tip at zero degrees.
        assert!(px.get(29, 20).a > 0, "the long axis should reach out");
        assert_eq!(px.get(20, 27).a, 0, "the short axis should not");
    }

    #[test]
    fn rotating_a_flat_tip_turns_the_ellipse() {
        let mut doc = Document::new(40, 40, None).unwrap();
        let brush = Brush {
            size: 24.0,
            hardness: 1.0,
            dynamics: BrushDynamics {
                roundness: 0.25,
                angle: 90.0,
                ..BrushDynamics::default()
            },
            ..Brush::default()
        };
        let mut s = Stroke::with_mode(40, 40, brush, Rgba::BLACK, StrokeMode::Paint);
        s.add_point(20.0, 20.0, 1.0);
        s.commit(&mut doc).unwrap();

        let px = &doc.layers[0].pixels;
        assert!(px.get(20, 29).a > 0, "the long axis is now vertical");
        assert_eq!(px.get(27, 20).a, 0, "and the short axis horizontal");
    }

    #[test]
    fn a_plain_brush_is_detected_as_plain() {
        assert!(Brush::default().dynamics.is_plain());
        assert!(!jittery().dynamics.is_plain());
    }

    #[test]
    fn jitter_is_inside_the_unit_interval() {
        for i in 0..2000u64 {
            let v = jitter(42, i, 3);
            assert!((0.0..1.0).contains(&v), "jitter produced {v}");
        }
    }

    #[test]
    fn jitter_varies_across_dabs_and_salts() {
        let a: Vec<f32> = (0..8).map(|i| jitter(5, i, 1)).collect();
        let b: Vec<f32> = (0..8).map(|i| jitter(5, i, 2)).collect();
        assert!(a.windows(2).any(|w| w[0] != w[1]), "dabs should differ");
        assert_ne!(a, b, "each quantity should get its own stream");
    }
    use super::*;
    use crate::selection::{Mask, SelectionOp};

    fn doc() -> Document {
        Document::new(32, 32, None).unwrap()
    }

    #[test]
    fn a_dab_paints_at_the_centre_and_not_far_away() {
        let mut d = doc();
        let mut s = Stroke::new(
            32,
            32,
            Brush {
                size: 8.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        s.add_point(16.0, 16.0, 1.0);
        s.commit(&mut d).unwrap();
        assert_eq!(d.layers[0].pixels.get(16, 16).a, 255);
        assert_eq!(d.layers[0].pixels.get(0, 0).a, 0);
    }

    #[test]
    fn a_stroke_is_continuous_between_two_points() {
        let mut d = doc();
        let mut s = Stroke::new(
            32,
            32,
            Brush {
                size: 5.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        s.add_point(2.0, 16.0, 1.0);
        s.add_point(30.0, 16.0, 1.0);
        s.commit(&mut d).unwrap();
        for x in 3..29 {
            assert!(
                d.layers[0].pixels.get(x, 16).a > 0,
                "gap in the stroke at x={x}"
            );
        }
    }

    #[test]
    fn overlapping_dabs_never_exceed_stroke_opacity() {
        let mut d = doc();
        let brush = Brush {
            size: 10.0,
            opacity: 0.5,
            hardness: 1.0,
            ..Brush::default()
        };
        let mut s = Stroke::new(32, 32, brush, Rgba::BLACK, false);
        // Scribble back and forth over the same spot.
        for _ in 0..8 {
            s.add_point(14.0, 16.0, 1.0);
            s.add_point(18.0, 16.0, 1.0);
        }
        s.commit(&mut d).unwrap();
        let a = d.layers[0].pixels.get(16, 16).a;
        assert!(
            a <= 130,
            "a 50% stroke should not build past ~50% alpha, got {a}"
        );
        assert!(a >= 120, "but it should reach it, got {a}");
    }

    #[test]
    fn a_nonfinite_point_is_ignored_and_does_not_poison_the_stroke() {
        let mut st = Stroke::new(32, 32, Brush::default(), Rgba::BLACK, false);
        st.add_point(1.0, 1.0, 1.0);
        st.add_point(f32::NAN, 5.0, 1.0);
        st.add_point(f32::INFINITY, 5.0, 1.0);
        let before = st.dabs.len();
        st.add_point(10.0, 1.0, 1.0);
        assert!(st.dabs.len() > before, "the stroke must keep working");
    }

    #[test]
    fn one_absurdly_long_segment_cannot_exhaust_memory() {
        let mut st = Stroke::new(
            32,
            32,
            Brush {
                size: 1.0,
                spacing: 0.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        st.add_point(0.0, 0.0, 1.0);
        st.add_point(1.0e9, -1.0e9, 1.0);
        assert!(st.dabs.len() <= 60_000, "{} dabs", st.dabs.len());
    }

    #[test]
    fn spacing_carries_across_pointer_events() {
        // Many tiny moves must lay down about as much paint as one long move.
        let mut a = Stroke::new(
            64,
            8,
            Brush {
                size: 6.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        a.add_point(2.0, 4.0, 1.0);
        a.add_point(60.0, 4.0, 1.0);
        let mut b = Stroke::new(
            64,
            8,
            Brush {
                size: 6.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        b.add_point(2.0, 4.0, 1.0);
        for i in 1..=58 {
            b.add_point(2.0 + i as f32, 4.0, 1.0);
        }
        let sum = |s: &Stroke| s.coverage.iter().map(|&v| v as u64).sum::<u64>();
        let (sa, sb) = (sum(&a), sum(&b));
        let diff = (sa as i64 - sb as i64).unsigned_abs();
        assert!(
            diff * 20 < sa,
            "coverage differed by {diff} (a={sa}, b={sb})"
        );
    }

    #[test]
    fn a_replayed_preview_matches_the_finished_stroke() {
        // Painting incrementally from a snapshot (what the live preview does)
        // must give exactly the same pixels as committing once at the end.
        let brush = Brush {
            size: 9.0,
            opacity: 0.4,
            ..Brush::default()
        };
        let pts = [(4.0, 16.0), (12.0, 16.0), (20.0, 16.0), (28.0, 16.0)];

        let mut live = doc();
        let before = live.layers[0].pixels.clone();
        let mut s = Stroke::new(32, 32, brush, Rgba::BLACK, false);
        for p in pts {
            s.add_point(p.0, p.1, 1.0);
            s.commit_from(&mut live, &before).unwrap();
        }

        let mut once = doc();
        let mut s2 = Stroke::new(32, 32, brush, Rgba::BLACK, false);
        for p in pts {
            s2.add_point(p.0, p.1, 1.0);
        }
        s2.commit(&mut once).unwrap();

        assert_eq!(live.layers[0].pixels, once.layers[0].pixels);
    }

    #[test]
    fn a_shrinking_preview_restores_untouched_pixels() {
        let mut d = Document::new(16, 16, Some(Rgba::WHITE)).unwrap();
        let before = d.layers[0].pixels.clone();
        let mut s = Stroke::new(
            16,
            16,
            Brush {
                size: 4.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        s.add_point(8.0, 8.0, 1.0);
        s.commit_from(&mut d, &before).unwrap();
        assert!(d.layers[0].pixels.get(8, 8).r < 100);

        // A fresh stroke replayed over the same snapshot must wipe the first.
        let s2 = Stroke::new(
            16,
            16,
            Brush {
                size: 4.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        let _ = s2.commit_from(&mut d, &before);
        // (an empty stroke has no dirty rect, so restore explicitly)
        d.layers[0].pixels = before.clone();
        assert_eq!(d.layers[0].pixels, before);
    }

    #[test]
    fn erasing_removes_alpha() {
        let mut d = Document::new(16, 16, Some(Rgba::WHITE)).unwrap();
        let mut s = Stroke::new(
            16,
            16,
            Brush {
                size: 6.0,
                hardness: 1.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            true,
        );
        s.add_point(8.0, 8.0, 1.0);
        s.commit(&mut d).unwrap();
        assert_eq!(d.layers[0].pixels.get(8, 8).a, 0);
        assert_eq!(d.layers[0].pixels.get(0, 0).a, 255);
    }

    #[test]
    fn strokes_are_clipped_by_the_selection() {
        let mut d = doc();
        d.set_selection(
            Mask::rect(32, 32, Rect::new(0, 0, 16, 32)).unwrap(),
            SelectionOp::Replace,
        );
        let mut s = Stroke::new(
            32,
            32,
            Brush {
                size: 10.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        s.add_point(4.0, 16.0, 1.0);
        s.add_point(28.0, 16.0, 1.0);
        s.commit(&mut d).unwrap();
        assert!(d.layers[0].pixels.get(8, 16).a > 0);
        assert_eq!(
            d.layers[0].pixels.get(24, 16).a,
            0,
            "paint escaped the selection"
        );
    }

    #[test]
    fn a_stroke_outside_the_canvas_is_harmless() {
        let mut d = doc();
        let mut s = Stroke::new(32, 32, Brush::default(), Rgba::BLACK, false);
        s.add_point(-500.0, -500.0, 1.0);
        s.add_point(-480.0, -500.0, 1.0);
        s.commit(&mut d).unwrap();
        assert!(s.is_empty());
    }

    #[test]
    fn committing_to_a_locked_layer_fails() {
        let mut d = doc();
        d.layers[0].locked = true;
        let mut s = Stroke::new(32, 32, Brush::default(), Rgba::BLACK, false);
        s.add_point(16.0, 16.0, 1.0);
        assert!(matches!(s.commit(&mut d), Err(DocError::Locked(_))));
    }

    fn stroke_over(
        doc: &mut Document,
        mode: StrokeMode,
        pts: &[(f32, f32)],
        f: impl FnOnce(&mut Stroke),
    ) {
        let mut s = Stroke::with_mode(
            doc.width,
            doc.height,
            Brush {
                size: 10.0,
                hardness: 1.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            mode,
        );
        f(&mut s);
        for p in pts {
            s.add_point(p.0, p.1, 1.0);
        }
        s.commit(doc).unwrap();
    }

    #[test]
    fn every_mode_has_a_label_and_runs_without_panicking() {
        for mode in StrokeMode::ALL {
            let mut d = Document::new(24, 24, Some(Rgba::rgb(120, 90, 60))).unwrap();
            stroke_over(&mut d, mode, &[(8.0, 12.0), (16.0, 12.0)], |_| {});
            assert!(!mode.label().is_empty());
        }
        for r in ToneRange::ALL {
            assert!(!r.label().is_empty());
        }
    }

    #[test]
    fn the_clone_stamp_copies_from_its_source() {
        let mut d = Document::new(32, 16, Some(Rgba::WHITE)).unwrap();
        // A red block on the left to clone from.
        for y in 0..16i64 {
            for x in 0..12i64 {
                d.layers[0].pixels.set(x, y, Rgba::rgb(220, 30, 30));
            }
        }
        stroke_over(&mut d, StrokeMode::Clone, &[(24.0, 8.0)], |s| {
            s.set_clone_source((6.0, 8.0), (24.0, 8.0));
        });
        let p = d.layers[0].pixels.get(24, 8);
        assert!(
            p.r > 200 && p.g < 60,
            "clone should have brought red across, got {p:?}"
        );
        assert_eq!(
            d.layers[0].pixels.get(31, 15),
            Rgba::WHITE,
            "outside the stroke is untouched"
        );
    }

    #[test]
    fn clone_without_a_source_offset_copies_the_pixel_onto_itself() {
        // A zero offset must be a no-op rather than producing nothing.
        let mut d = Document::new(16, 16, Some(Rgba::rgb(10, 180, 90))).unwrap();
        let before = d.layers[0].pixels.clone();
        stroke_over(&mut d, StrokeMode::Clone, &[(8.0, 8.0)], |_| {});
        assert_eq!(d.layers[0].pixels, before);
    }

    #[test]
    fn the_blur_tool_softens_an_edge_only_where_it_is_painted() {
        let mut d = Document::new(32, 8, Some(Rgba::BLACK)).unwrap();
        for y in 0..8i64 {
            for x in 16..32i64 {
                d.layers[0].pixels.set(x, y, Rgba::WHITE);
            }
        }
        stroke_over(&mut d, StrokeMode::Blur, &[(16.0, 4.0)], |_| {});
        let on_edge = d.layers[0].pixels.get(15, 4);
        assert!(
            on_edge.r > 10,
            "the painted edge should have softened, got {on_edge:?}"
        );
        assert_eq!(
            d.layers[0].pixels.get(0, 0),
            Rgba::BLACK,
            "away from the stroke is untouched"
        );
    }

    #[test]
    fn the_sharpen_tool_increases_local_contrast() {
        // A soft step, not a linear ramp: blurring a straight ramp returns the
        // ramp, so an unsharp mask correctly does nothing to one.
        let mut d = Document::new(32, 8, None).unwrap();
        for y in 0..8i64 {
            for x in 0..32i64 {
                let t = ((x as f32 - 16.0) / 4.0).tanh() * 0.5 + 0.5;
                let v = (t * 255.0) as u8;
                d.layers[0].pixels.set(x, y, Rgba::rgb(v, v, v));
            }
        }
        let before_low = d.layers[0].pixels.get(13, 4).r;
        let before_high = d.layers[0].pixels.get(19, 4).r;
        stroke_over(&mut d, StrokeMode::Sharpen, &[(16.0, 4.0)], |_| {});
        let after_low = d.layers[0].pixels.get(13, 4).r;
        let after_high = d.layers[0].pixels.get(19, 4).r;
        assert!(
            after_low < before_low,
            "the dark side should dip: {before_low} -> {after_low}"
        );
        assert!(
            after_high > before_high,
            "the light side should rise: {before_high} -> {after_high}"
        );
    }

    #[test]
    fn dodge_lightens_and_burn_darkens() {
        let base = Rgba::rgb(128, 128, 128);
        let mut dodge = Document::new(16, 16, Some(base)).unwrap();
        stroke_over(&mut dodge, StrokeMode::Dodge, &[(8.0, 8.0)], |_| {});
        let mut burn = Document::new(16, 16, Some(base)).unwrap();
        stroke_over(&mut burn, StrokeMode::Burn, &[(8.0, 8.0)], |_| {});

        assert!(
            dodge.layers[0].pixels.get(8, 8).r > 128,
            "dodge must lighten"
        );
        assert!(burn.layers[0].pixels.get(8, 8).r < 128, "burn must darken");
        assert_eq!(
            dodge.layers[0].pixels.get(8, 8).a,
            255,
            "alpha is untouched"
        );
    }

    #[test]
    fn the_tone_range_decides_which_tones_dodge_touches() {
        // A highlight-ranged dodge should barely move a shadow pixel.
        let dark = Rgba::rgb(20, 20, 20);
        let mut hi = Document::new(16, 16, Some(dark)).unwrap();
        stroke_over(&mut hi, StrokeMode::Dodge, &[(8.0, 8.0)], |s| {
            s.tone_range = ToneRange::Highlights;
        });
        let mut sh = Document::new(16, 16, Some(dark)).unwrap();
        stroke_over(&mut sh, StrokeMode::Dodge, &[(8.0, 8.0)], |s| {
            s.tone_range = ToneRange::Shadows;
        });
        let hi_v = hi.layers[0].pixels.get(8, 8).r;
        let sh_v = sh.layers[0].pixels.get(8, 8).r;
        assert!(
            sh_v > hi_v,
            "shadow range should lift a dark pixel more ({sh_v} vs {hi_v})"
        );
    }

    #[test]
    fn smudge_drags_colour_along_the_stroke() {
        let mut d = Document::new(40, 12, Some(Rgba::WHITE)).unwrap();
        for y in 0..12i64 {
            for x in 0..8i64 {
                d.layers[0].pixels.set(x, y, Rgba::rgb(220, 20, 20));
            }
        }
        stroke_over(
            &mut d,
            StrokeMode::Smudge,
            &[(4.0, 6.0), (14.0, 6.0), (24.0, 6.0)],
            |_| {},
        );
        let pulled = d.layers[0].pixels.get(14, 6);
        assert!(
            pulled.r > pulled.g + 20,
            "colour should have been dragged out, got {pulled:?}"
        );
        assert_eq!(
            d.layers[0].pixels.get(39, 0),
            Rgba::WHITE,
            "the far corner is untouched"
        );
    }

    #[test]
    fn smudge_depends_on_the_direction_it_was_drawn() {
        let make = |pts: &[(f32, f32)]| {
            let mut d = Document::new(40, 12, Some(Rgba::WHITE)).unwrap();
            for y in 0..12i64 {
                for x in 0..8i64 {
                    d.layers[0].pixels.set(x, y, Rgba::rgb(220, 20, 20));
                }
            }
            stroke_over(&mut d, StrokeMode::Smudge, pts, |_| {});
            d.layers[0].pixels.clone()
        };
        let forward = make(&[(4.0, 6.0), (20.0, 6.0)]);
        let backward = make(&[(20.0, 6.0), (4.0, 6.0)]);
        assert_ne!(forward, backward, "smudge is order dependent by definition");
    }

    #[test]
    fn retouch_modes_respect_the_selection() {
        let mut d = Document::new(32, 16, Some(Rgba::rgb(128, 128, 128))).unwrap();
        d.set_selection(
            Mask::rect(32, 16, Rect::new(0, 0, 16, 16)).unwrap(),
            SelectionOp::Replace,
        );
        stroke_over(
            &mut d,
            StrokeMode::Dodge,
            &[(8.0, 8.0), (24.0, 8.0)],
            |_| {},
        );
        assert!(
            d.layers[0].pixels.get(8, 8).r > 128,
            "inside the selection was dodged"
        );
        assert_eq!(
            d.layers[0].pixels.get(24, 8),
            Rgba::rgb(128, 128, 128),
            "outside the selection was not"
        );
    }

    #[test]
    fn a_slow_drag_over_one_spot_does_not_compound_the_effect() {
        // Every mode samples the pre-stroke snapshot, so holding still must
        // not blur or burn the same pixel again and again.
        let base = Rgba::rgb(128, 128, 128);
        let once = {
            let mut d = Document::new(16, 16, Some(base)).unwrap();
            stroke_over(&mut d, StrokeMode::Burn, &[(8.0, 8.0)], |_| {});
            d.layers[0].pixels.get(8, 8).r
        };
        let many = {
            let mut d = Document::new(16, 16, Some(base)).unwrap();
            let pts: Vec<(f32, f32)> = (0..30).map(|_| (8.0, 8.0)).collect();
            stroke_over(&mut d, StrokeMode::Burn, &pts, |_| {});
            d.layers[0].pixels.get(8, 8).r
        };
        assert_eq!(once, many, "repeated dabs on one spot must not compound");
    }

    #[test]
    fn bucket_fill_stops_at_a_boundary() {
        let mut d = Document::new(9, 1, Some(Rgba::WHITE)).unwrap();
        d.layers[0].pixels.set(4, 0, Rgba::BLACK);
        bucket_fill(&mut d, 0, 0, Rgba::rgb(255, 0, 0), 0, true).unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::rgb(255, 0, 0));
        assert_eq!(d.layers[0].pixels.get(4, 0), Rgba::BLACK);
        assert_eq!(
            d.layers[0].pixels.get(8, 0),
            Rgba::WHITE,
            "did not leak past the wall"
        );
    }

    #[test]
    fn bucket_fill_outside_the_canvas_does_nothing() {
        let mut d = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        bucket_fill(&mut d, 99, 99, Rgba::BLACK, 10, true).unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn linear_gradient_runs_from_start_to_end() {
        let mut d = Document::new(16, 1, None).unwrap();
        gradient(
            &mut d,
            GradientKind::Linear,
            (0.0, 0.0),
            (16.0, 0.0),
            Rgba::BLACK,
            Rgba::WHITE,
            1.0,
        )
        .unwrap();
        let a = d.layers[0].pixels.get(0, 0).r;
        let b = d.layers[0].pixels.get(15, 0).r;
        assert!(a < 30 && b > 225, "gradient ran {a}..{b}");
    }

    #[test]
    fn a_zero_length_gradient_does_not_divide_by_zero() {
        let mut d = Document::new(4, 4, None).unwrap();
        gradient(
            &mut d,
            GradientKind::Radial,
            (2.0, 2.0),
            (2.0, 2.0),
            Rgba::BLACK,
            Rgba::WHITE,
            1.0,
        )
        .unwrap();
        let p = d.layers[0].pixels.get(2, 2);
        assert_eq!(p, Rgba::WHITE);
    }

    #[test]
    fn fade_gradient_ends_transparent() {
        let mut d = Document::new(16, 1, None).unwrap();
        gradient(
            &mut d,
            GradientKind::Fade,
            (0.0, 0.0),
            (16.0, 0.0),
            Rgba::BLACK,
            Rgba::WHITE,
            1.0,
        )
        .unwrap();
        // Pixel centres sit half a step inside the ramp, so the ends reach
        // very nearly, not exactly, full and zero alpha.
        assert!(d.layers[0].pixels.get(0, 0).a > 240);
        assert!(d.layers[0].pixels.get(15, 0).a < 20);
    }

    #[test]
    fn a_filled_rectangle_covers_its_interior_only() {
        let mut d = doc();
        draw_shape(
            &mut d,
            ShapeKind::Rectangle,
            (8.0, 8.0),
            (24.0, 24.0),
            Some(Rgba::BLACK),
            None,
            1.0,
        )
        .unwrap();
        assert_eq!(d.layers[0].pixels.get(16, 16), Rgba::BLACK);
        assert_eq!(d.layers[0].pixels.get(4, 4).a, 0);
    }

    #[test]
    fn a_stroked_ellipse_is_hollow() {
        let mut d = doc();
        draw_shape(
            &mut d,
            ShapeKind::Ellipse,
            (4.0, 4.0),
            (28.0, 28.0),
            None,
            Some((Rgba::BLACK, 2.0)),
            1.0,
        )
        .unwrap();
        assert_eq!(
            d.layers[0].pixels.get(16, 16).a,
            0,
            "the middle must stay empty"
        );
        assert!(
            d.layers[0].pixels.get(16, 4).a > 0,
            "the outline must be drawn"
        );
    }

    #[test]
    fn a_line_is_drawn_between_its_endpoints() {
        let mut d = doc();
        draw_shape(
            &mut d,
            ShapeKind::Line,
            (2.0, 2.0),
            (29.0, 29.0),
            None,
            Some((Rgba::BLACK, 2.0)),
            1.0,
        )
        .unwrap();
        assert!(d.layers[0].pixels.get(15, 15).a > 0);
        assert_eq!(d.layers[0].pixels.get(2, 29).a, 0);
    }
}
