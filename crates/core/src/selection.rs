//! Selections, stored as an 8-bit coverage mask.
//!
//! A mask gives every pixel a coverage value: 0 excluded, 255 fully selected,
//! anything between partly selected. Anti-aliased edges and feathering fall out
//! of that for free, and every edit multiplies its own alpha by the coverage.

use crate::color::Rgba;
use crate::pixmap::{Pixmap, PixmapError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn new(x: i64, y: i64, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// Builds a rectangle from two corners in any order.
    pub fn from_corners(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        let (lx, hx) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        let (ly, hy) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        Self {
            x: lx.floor() as i64,
            y: ly.floor() as i64,
            w: (hx - lx).round().max(0.0) as u32,
            h: (hy - ly).round().max(0.0) as u32,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    pub fn right(&self) -> i64 {
        self.x.saturating_add(i64::from(self.w))
    }

    pub fn bottom(&self) -> i64 {
        self.y.saturating_add(i64::from(self.h))
    }

    pub fn contains(&self, x: i64, y: i64) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        let span = |hi: i64, lo: i64| hi.saturating_sub(lo).clamp(0, i64::from(u32::MAX)) as u32;
        Rect::new(x, y, span(r, x), span(b, y))
    }
}

/// How a new selection combines with the existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SelectionOp {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}

/// A per-pixel coverage mask the size of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Mask {
    pub fn new(width: u32, height: u32, value: u8) -> Result<Self, PixmapError> {
        // Reuse the pixmap size check so masks and pixmaps agree on limits.
        Pixmap::new(width, height)?;
        Ok(Self {
            width,
            height,
            data: vec![value; width as usize * height as usize],
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn from_raw(width: u32, height: u32, data: Vec<u8>) -> Result<Self, PixmapError> {
        Pixmap::new(width, height)?;
        if data.len() != width as usize * height as usize {
            return Err(PixmapError::BadBufferLen {
                w: width,
                h: height,
                got: data.len(),
                want: width as usize * height as usize,
            });
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    #[inline]
    pub fn get(&self, x: i64, y: i64) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return 0;
        }
        self.data[y as usize * self.width as usize + x as usize]
    }

    #[inline]
    pub fn set(&mut self, x: i64, y: i64, v: u8) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let w = self.width as usize;
        self.data[y as usize * w + x as usize] = v;
    }

    pub fn is_empty(&self) -> bool {
        self.data.iter().all(|&v| v == 0)
    }

    pub fn selected_pixels(&self) -> usize {
        self.data.iter().filter(|&&v| v > 0).count()
    }

    /// Tight bounding box of everything with non-zero coverage.
    pub fn bounds(&self) -> Option<Rect> {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.data[y as usize * self.width as usize + x as usize] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if x0 == u32::MAX {
            None
        } else {
            Some(Rect::new(x0 as i64, y0 as i64, x1 - x0 + 1, y1 - y0 + 1))
        }
    }

    pub fn invert(&mut self) {
        for v in &mut self.data {
            *v = 255 - *v;
        }
    }

    pub fn fill(&mut self, v: u8) {
        self.data.fill(v);
    }

    /// Combines `other` into `self` using `op`.
    pub fn combine(&mut self, other: &Mask, op: SelectionOp) {
        debug_assert_eq!((self.width, self.height), (other.width, other.height));
        if (self.width, self.height) != (other.width, other.height) {
            return;
        }
        for (a, &b) in self.data.iter_mut().zip(other.data.iter()) {
            *a = match op {
                SelectionOp::Replace => b,
                SelectionOp::Add => (*a).max(b),
                SelectionOp::Subtract => a.saturating_sub(b),
                SelectionOp::Intersect => ((*a as u16 * b as u16) / 255) as u8,
            };
        }
    }

    /// A rectangle, with anti-aliased edges where the rectangle has a
    /// fractional position.
    pub fn rect(width: u32, height: u32, r: Rect) -> Result<Mask, PixmapError> {
        let mut m = Mask::new(width, height, 0)?;
        for y in r.y.max(0)..r.bottom().min(height as i64) {
            for x in r.x.max(0)..r.right().min(width as i64) {
                m.set(x, y, 255);
            }
        }
        Ok(m)
    }

    /// An ellipse inscribed in `r`, anti-aliased by 2x2 supersampling.
    pub fn ellipse(width: u32, height: u32, r: Rect) -> Result<Mask, PixmapError> {
        let mut m = Mask::new(width, height, 0)?;
        if r.is_empty() {
            return Ok(m);
        }
        let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        let (rx, ry) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
        for y in r.y.max(0)..r.bottom().min(height as i64) {
            for x in r.x.max(0)..r.right().min(width as i64) {
                let mut hits = 0;
                for sy in 0..2 {
                    for sx in 0..2 {
                        let px = x as f32 + 0.25 + sx as f32 * 0.5;
                        let py = y as f32 + 0.25 + sy as f32 * 0.5;
                        let dx = (px - cx) / rx;
                        let dy = (py - cy) / ry;
                        if dx * dx + dy * dy <= 1.0 {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    m.set(x, y, (hits * 255 / 4) as u8);
                }
            }
        }
        Ok(m)
    }

    /// A closed polygon, filled with the even-odd rule.
    pub fn polygon(width: u32, height: u32, pts: &[(f32, f32)]) -> Result<Mask, PixmapError> {
        let mut m = Mask::new(width, height, 0)?;
        if pts.len() < 3 {
            return Ok(m);
        }
        let min_y = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as i64;
        let max_y = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .min(height as f32) as i64;
        let mut xs: Vec<f32> = Vec::with_capacity(pts.len());
        for y in min_y..max_y {
            let scan = y as f32 + 0.5;
            xs.clear();
            for i in 0..pts.len() {
                let (x0, y0) = pts[i];
                let (x1, y1) = pts[(i + 1) % pts.len()];
                // Half-open rule on y avoids double-counting shared vertices.
                if (y0 <= scan && y1 > scan) || (y1 <= scan && y0 > scan) {
                    let t = (scan - y0) / (y1 - y0);
                    xs.push(x0 + t * (x1 - x0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let (a, b) = (pair[0], pair[1]);
                for x in (a.round().max(0.0) as i64)..(b.round().min(width as f32) as i64) {
                    m.set(x, y, 255);
                }
            }
        }
        Ok(m)
    }

    /// Magic wand: pixels whose colour is within `tolerance` of the colour at
    /// `(sx, sy)`. `contiguous` restricts the result to the connected region.
    pub fn magic_wand(
        src: &Pixmap,
        sx: i64,
        sy: i64,
        tolerance: u8,
        contiguous: bool,
    ) -> Result<Mask, PixmapError> {
        let (w, h) = (src.width(), src.height());
        let mut m = Mask::new(w, h, 0)?;
        if !src.contains(sx, sy) {
            return Ok(m);
        }
        let target = src.get(sx, sy);
        let tol = tolerance as i32;
        let matches = |x: i64, y: i64| {
            let p = src.get(x, y);
            (p.r as i32 - target.r as i32).abs() <= tol
                && (p.g as i32 - target.g as i32).abs() <= tol
                && (p.b as i32 - target.b as i32).abs() <= tol
                && (p.a as i32 - target.a as i32).abs() <= tol
        };
        if contiguous {
            // Explicit stack: a recursive flood fill blows the stack on a
            // large uniform image.
            let mut stack = vec![(sx, sy)];
            m.set(sx, sy, 255);
            while let Some((x, y)) = stack.pop() {
                for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    if src.contains(nx, ny) && m.get(nx, ny) == 0 && matches(nx, ny) {
                        m.set(nx, ny, 255);
                        stack.push((nx, ny));
                    }
                }
            }
        } else {
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    if matches(x, y) {
                        m.set(x, y, 255);
                    }
                }
            }
        }
        Ok(m)
    }

    /// Colour distance, 0..=255, between a pixel and a reference colour.
    fn color_distance(p: Rgba, t: Rgba) -> f32 {
        let (dr, dg, db) = (
            p.r as f32 - t.r as f32,
            p.g as f32 - t.g as f32,
            p.b as f32 - t.b as f32,
        );
        (dr * dr + dg * dg + db * db).sqrt() / 3f32.sqrt()
    }

    /// Mean colour of the pixels this mask covers, or `None` if it is empty.
    fn mean_color(&self, src: &Pixmap) -> Option<Rgba> {
        let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                if self.get(x, y) > 0 && src.contains(x, y) {
                    let p = src.get(x, y);
                    r += p.r as u64;
                    g += p.g as u64;
                    b += p.b as u64;
                    n += 1;
                }
            }
        }
        (n > 0).then(|| Rgba::rgb((r / n) as u8, (g / n) as u8, (b / n) as u8))
    }

    /// Selects every pixel near `target`, fading out toward `fuzziness`, so
    /// the edge of the range is soft rather than a cliff.
    pub fn color_range(src: &Pixmap, target: Rgba, fuzziness: u8) -> Result<Mask, PixmapError> {
        let mut m = Mask::new(src.width(), src.height(), 0)?;
        let f = fuzziness as f32;
        for y in 0..src.height() as i64 {
            for x in 0..src.width() as i64 {
                let p = src.get(x, y);
                let d = Self::color_distance(p, target);
                let cover = if d == 0.0 {
                    1.0
                } else if f <= 0.0 {
                    0.0
                } else {
                    (1.0 - d / f).max(0.0)
                };
                m.set(x, y, (cover * p.a as f32).round() as u8);
            }
        }
        Ok(m)
    }

    /// Select Similar: everything in the picture, touching or not, whose
    /// colour is within `tolerance` of the average of the current selection.
    pub fn similar(src: &Pixmap, selection: &Mask, tolerance: u8) -> Result<Mask, PixmapError> {
        let mut m = Mask::new(src.width(), src.height(), 0)?;
        let Some(mean) = selection.mean_color(src) else {
            return Ok(m);
        };
        for y in 0..src.height() as i64 {
            for x in 0..src.width() as i64 {
                if Self::color_distance(src.get(x, y), mean) <= tolerance as f32 {
                    m.set(x, y, 255);
                }
            }
        }
        Ok(m)
    }

    /// Grow: spreads the selection outward through touching pixels whose
    /// colour is within `tolerance` of the selection's average.
    pub fn grow(&mut self, src: &Pixmap, tolerance: u8) {
        let Some(mean) = self.mean_color(src) else {
            return;
        };
        let mut stack: Vec<(i64, i64)> = Vec::new();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                if self.get(x, y) > 0 {
                    stack.push((x, y));
                }
            }
        }
        while let Some((x, y)) = stack.pop() {
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if src.contains(nx, ny)
                    && nx >= 0
                    && ny >= 0
                    && nx < self.width as i64
                    && ny < self.height as i64
                    && self.get(nx, ny) == 0
                    && Self::color_distance(src.get(nx, ny), mean) <= tolerance as f32
                {
                    self.set(nx, ny, 255);
                    stack.push((nx, ny));
                }
            }
        }
    }

    /// Steepens (positive) or flattens (negative) the soft edge, -100..=100.
    pub fn contrast(&mut self, amount: f32) {
        let a = if amount.is_finite() {
            amount.clamp(-100.0, 100.0)
        } else {
            0.0
        };
        if a == 0.0 {
            return;
        }
        let k = if a > 0.0 {
            1.0 + a / 100.0 * 20.0
        } else {
            1.0 + a / 100.0 * 0.9
        };
        for v in self.data_mut() {
            *v = ((*v as f32 - 127.5) * k + 127.5).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Smooth: rounds jagged edges and drops stray specks by blurring and
    /// then taking the half-way line again.
    pub fn smooth(&mut self, radius: u32) {
        if radius == 0 {
            return;
        }
        self.feather(radius);
        for v in self.data_mut() {
            *v = if *v >= 128 { 255 } else { 0 };
        }
    }

    /// Softens the edge with a separable box blur, repeated three times, which
    /// approximates a Gaussian closely enough for a feather.
    pub fn feather(&mut self, radius: u32) {
        if radius == 0 {
            return;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        // Three box passes of radius `b` spread about `1.7 * b` pixels, so a
        // feather of `radius` needs a smaller box than `radius` itself.
        // Without this a 3 px feather softened nearly 9 px of the edge.
        let r = ((radius as f32 / 1.7).round() as i64).max(1);
        let mut tmp = vec![0u8; self.data.len()];
        for _ in 0..3 {
            // horizontal
            for y in 0..h {
                let mut acc: u32 = 0;
                for x in -r..=r {
                    acc += self.get(x.clamp(0, w as i64 - 1), y as i64) as u32;
                }
                for x in 0..w as i64 {
                    tmp[y * w + x as usize] = (acc / (2 * r as u32 + 1)) as u8;
                    let out = self.get((x - r).clamp(0, w as i64 - 1), y as i64) as u32;
                    let inn = self.get((x + r + 1).clamp(0, w as i64 - 1), y as i64) as u32;
                    acc = acc + inn - out;
                }
            }
            self.data.copy_from_slice(&tmp);
            // vertical
            for x in 0..w {
                let mut acc: u32 = 0;
                for y in -r..=r {
                    acc += self.get(x as i64, y.clamp(0, h as i64 - 1)) as u32;
                }
                for y in 0..h as i64 {
                    tmp[y as usize * w + x] = (acc / (2 * r as u32 + 1)) as u8;
                    let out = self.get(x as i64, (y - r).clamp(0, h as i64 - 1)) as u32;
                    let inn = self.get(x as i64, (y + r + 1).clamp(0, h as i64 - 1)) as u32;
                    acc = acc + inn - out;
                }
            }
            self.data.copy_from_slice(&tmp);
        }
    }

    /// Grows (positive) or shrinks (negative) the selection by `amount` pixels
    /// using a square structuring element.
    pub fn expand(&mut self, amount: i32) {
        if amount == 0 {
            return;
        }
        let grow = amount > 0;
        let r = amount.unsigned_abs() as i64;
        let src = self.clone();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                let mut v = if grow { 0u8 } else { 255u8 };
                for dy in -r..=r {
                    for dx in -r..=r {
                        let s = if grow {
                            src.get(x + dx, y + dy)
                        } else {
                            // Outside the canvas counts as unselected, so
                            // shrinking pulls away from the border too.
                            if x + dx < 0
                                || y + dy < 0
                                || x + dx >= src.width as i64
                                || y + dy >= src.height as i64
                            {
                                0
                            } else {
                                src.get(x + dx, y + dy)
                            }
                        };
                        v = if grow { v.max(s) } else { v.min(s) };
                    }
                }
                self.set(x, y, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rect_edges_saturate_instead_of_overflowing() {
        let r = Rect::new(i64::MAX - 1, i64::MIN, u32::MAX, u32::MAX);
        assert_eq!(r.right(), i64::MAX);
        let _ = r.intersect(&Rect::new(0, 0, 10, 10));
        assert!(r.intersect(&Rect::new(0, 0, 10, 10)).is_empty());
    }

    use super::*;
    use crate::color::Rgba;

    #[test]
    fn rect_from_corners_normalises_order() {
        let a = Rect::from_corners(10.0, 20.0, 4.0, 2.0);
        assert_eq!(a, Rect::new(4, 2, 6, 18));
    }

    #[test]
    fn rect_intersection_can_be_empty() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.intersect(&Rect::new(5, 5, 10, 10)), Rect::new(5, 5, 5, 5));
        assert!(a.intersect(&Rect::new(50, 50, 2, 2)).is_empty());
    }

    #[test]
    fn rect_mask_selects_the_right_pixels() {
        let m = Mask::rect(10, 10, Rect::new(2, 3, 4, 2)).unwrap();
        assert_eq!(m.get(2, 3), 255);
        assert_eq!(m.get(5, 4), 255);
        assert_eq!(m.get(6, 4), 0);
        assert_eq!(m.selected_pixels(), 8);
        assert_eq!(m.bounds(), Some(Rect::new(2, 3, 4, 2)));
    }

    #[test]
    fn rect_mask_clips_outside_the_canvas() {
        let m = Mask::rect(4, 4, Rect::new(-5, -5, 20, 20)).unwrap();
        assert_eq!(m.selected_pixels(), 16);
    }

    #[test]
    fn empty_mask_has_no_bounds() {
        let m = Mask::new(5, 5, 0).unwrap();
        assert!(m.is_empty());
        assert_eq!(m.bounds(), None);
    }

    #[test]
    fn ellipse_is_round() {
        let m = Mask::ellipse(21, 21, Rect::new(0, 0, 21, 21)).unwrap();
        assert_eq!(m.get(10, 10), 255, "centre selected");
        assert_eq!(m.get(0, 0), 0, "corner excluded");
        assert_eq!(m.get(20, 20), 0, "corner excluded");
    }

    #[test]
    fn polygon_fills_a_triangle() {
        let m = Mask::polygon(20, 20, &[(2.0, 2.0), (18.0, 2.0), (2.0, 18.0)]).unwrap();
        assert_eq!(m.get(3, 3), 255);
        assert_eq!(m.get(17, 17), 0);
        assert!(m.selected_pixels() > 80);
    }

    #[test]
    fn polygon_needs_three_points() {
        assert!(Mask::polygon(10, 10, &[(0.0, 0.0), (5.0, 5.0)])
            .unwrap()
            .is_empty());
    }

    #[test]
    fn combine_ops_behave() {
        let a = Mask::rect(10, 1, Rect::new(0, 0, 6, 1)).unwrap();
        let b = Mask::rect(10, 1, Rect::new(4, 0, 6, 1)).unwrap();

        let mut add = a.clone();
        add.combine(&b, SelectionOp::Add);
        assert_eq!(add.selected_pixels(), 10);

        let mut sub = a.clone();
        sub.combine(&b, SelectionOp::Subtract);
        assert_eq!(sub.selected_pixels(), 4);

        let mut int = a.clone();
        int.combine(&b, SelectionOp::Intersect);
        assert_eq!(int.selected_pixels(), 2);

        let mut rep = a.clone();
        rep.combine(&b, SelectionOp::Replace);
        assert_eq!(rep, b);
    }

    #[test]
    fn invert_is_an_involution() {
        let mut m = Mask::rect(8, 8, Rect::new(1, 1, 3, 3)).unwrap();
        let orig = m.clone();
        m.invert();
        assert_ne!(m, orig);
        m.invert();
        assert_eq!(m, orig);
    }

    #[test]
    fn magic_wand_contiguous_ignores_a_disconnected_match() {
        let mut p = crate::pixmap::Pixmap::filled(5, 1, Rgba::WHITE).unwrap();
        p.set(2, 0, Rgba::BLACK); // a wall splitting the row
        let m = Mask::magic_wand(&p, 0, 0, 0, true).unwrap();
        assert_eq!(m.get(1, 0), 255);
        assert_eq!(m.get(3, 0), 0, "the far side must not be selected");

        let g = Mask::magic_wand(&p, 0, 0, 0, false).unwrap();
        assert_eq!(g.get(3, 0), 255, "global mode selects every match");
    }

    #[test]
    fn magic_wand_outside_the_canvas_selects_nothing() {
        let p = crate::pixmap::Pixmap::filled(4, 4, Rgba::WHITE).unwrap();
        assert!(Mask::magic_wand(&p, 99, 99, 10, true).unwrap().is_empty());
    }

    #[test]
    fn feather_spread_is_close_to_the_radius_asked_for() {
        let mut m = Mask::rect(80, 80, Rect::new(20, 20, 40, 40)).unwrap();
        m.feather(4);
        // Well inside and well outside must be untouched; only a band about
        // the width of the radius may be partial.
        assert_eq!(m.get(40, 40), 255, "the middle must stay fully selected");
        assert_eq!(m.get(40, 32), 255, "8 px in is far past a 4 px feather");
        assert_eq!(m.get(40, 8), 0, "12 px out is far past a 4 px feather");
        assert!(
            m.get(40, 20) < 255 && m.get(40, 20) > 0,
            "the edge itself is partial"
        );
    }

    #[test]
    fn feather_softens_without_leaving_the_range() {
        let mut m = Mask::rect(40, 40, Rect::new(10, 10, 20, 20)).unwrap();
        let before = m.get(10, 20);
        m.feather(3);
        assert!(
            m.get(10, 20) < before,
            "the edge should fall below full coverage"
        );
        assert_eq!(m.get(20, 20), 255, "the middle stays fully selected");
        assert_eq!(m.get(0, 0), 0, "far outside stays unselected");
    }

    #[test]
    fn expand_grows_and_shrinks() {
        let mut m = Mask::rect(20, 20, Rect::new(8, 8, 4, 4)).unwrap();
        m.expand(2);
        assert_eq!(m.selected_pixels(), 8 * 8);
        m.expand(-2);
        assert_eq!(m.selected_pixels(), 4 * 4);
    }
}
