//! A rectangular buffer of straight-alpha RGBA8 pixels.

use crate::color::{to_u8, Rgba};
use serde::{Deserialize, Serialize};

/// Largest side we accept for a document or layer.
///
/// Guards the allocation maths: `MAX_SIDE * MAX_SIDE * 4` still fits in a
/// `usize` on 64-bit, and a hostile or corrupt file cannot ask us to reserve
/// terabytes before we notice.
pub const MAX_SIDE: u32 = 32_768;

/// The most pixels one pixmap may hold (100 megapixels, 400 MB). A side limit
/// alone still allows a 32768 x 32768 canvas, which is 4 GB for one layer and
/// takes the whole process down when someone types a size into a dialog.
pub const MAX_PIXELS: u64 = 100_000_000;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PixmapError {
    #[error("size {w}x{h} is out of range (1..={max} per side)")]
    BadSize { w: u32, h: u32, max: u32 },
    #[error("buffer holds {got} bytes but {w}x{h} needs {want}")]
    BadBufferLen {
        w: u32,
        h: u32,
        got: usize,
        want: usize,
    },
}

/// An image buffer. `data` is `width * height * 4` bytes, row-major, RGBA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pixmap {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Pixmap {
    /// A fully transparent pixmap.
    pub fn new(width: u32, height: u32) -> Result<Self, PixmapError> {
        Self::filled(width, height, Rgba::TRANSPARENT)
    }

    pub fn filled(width: u32, height: u32, color: Rgba) -> Result<Self, PixmapError> {
        Self::check_size(width, height)?;
        let px = color.to_array();
        let mut data = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..(width as usize * height as usize) {
            data.extend_from_slice(&px);
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    pub fn from_raw(width: u32, height: u32, data: Vec<u8>) -> Result<Self, PixmapError> {
        Self::check_size(width, height)?;
        let want = width as usize * height as usize * 4;
        if data.len() != want {
            return Err(PixmapError::BadBufferLen {
                w: width,
                h: height,
                got: data.len(),
                want,
            });
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    fn check_size(width: u32, height: u32) -> Result<(), PixmapError> {
        if width == 0
            || height == 0
            || width > MAX_SIDE
            || height > MAX_SIDE
            || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(PixmapError::BadSize {
                w: width,
                h: height,
                max: MAX_SIDE,
            });
        }
        Ok(())
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn into_data(self) -> Vec<u8> {
        self.data
    }

    #[inline]
    pub fn contains(&self, x: i64, y: i64) -> bool {
        x >= 0 && y >= 0 && (x as u64) < self.width as u64 && (y as u64) < self.height as u64
    }

    #[inline]
    fn index(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    /// `self` blended toward `other` by a per-pixel coverage in `0..=1`: how a
    /// selection limits an edit. Pixmaps of different sizes return `self`.
    pub fn mixed_toward(&self, other: &Pixmap, coverage: impl Fn(i64, i64) -> f32) -> Pixmap {
        if self.width != other.width || self.height != other.height {
            return self.clone();
        }
        let mut out = self.clone();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                let c = coverage(x, y);
                if c <= 0.0 {
                    continue;
                }
                let (a, b) = (self.get(x, y), other.get(x, y));
                out.set(
                    x,
                    y,
                    if c >= 1.0 {
                        b
                    } else {
                        Rgba::new(
                            crate::color::lerp_u8(a.r, b.r, c),
                            crate::color::lerp_u8(a.g, b.g, c),
                            crate::color::lerp_u8(a.b, b.b, c),
                            crate::color::lerp_u8(a.a, b.a, c),
                        )
                    },
                );
            }
        }
        out
    }

    /// Reads a pixel. Out-of-bounds reads give [`Rgba::TRANSPARENT`] so callers
    /// sampling a neighbourhood near an edge do not have to special-case it.
    #[inline]
    pub fn get(&self, x: i64, y: i64) -> Rgba {
        if !self.contains(x, y) {
            return Rgba::TRANSPARENT;
        }
        let i = self.index(x as u32, y as u32);
        Rgba::new(
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        )
    }

    /// Reads a pixel, clamping the coordinates to the edge. This is what blur
    /// and convolution kernels want: an edge pixel repeats rather than fading
    /// into transparency.
    #[inline]
    pub fn get_clamped(&self, x: i64, y: i64) -> Rgba {
        let x = x.clamp(0, self.width as i64 - 1);
        let y = y.clamp(0, self.height as i64 - 1);
        self.get(x, y)
    }

    /// Writes a pixel, ignoring out-of-bounds writes.
    #[inline]
    pub fn set(&mut self, x: i64, y: i64, c: Rgba) {
        if !self.contains(x, y) {
            return;
        }
        let i = self.index(x as u32, y as u32);
        self.data[i] = c.r;
        self.data[i + 1] = c.g;
        self.data[i + 2] = c.b;
        self.data[i + 3] = c.a;
    }

    pub fn fill(&mut self, c: Rgba) {
        let px = c.to_array();
        for chunk in self.data.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    /// Visits every pixel in place.
    pub fn map_pixels(&mut self, mut f: impl FnMut(Rgba) -> Rgba) {
        for chunk in self.data.chunks_exact_mut(4) {
            let out = f(Rgba::new(chunk[0], chunk[1], chunk[2], chunk[3])).to_array();
            chunk.copy_from_slice(&out);
        }
    }

    /// Copies a rectangle out. The rectangle is clipped to the pixmap; an empty
    /// intersection yields `None`.
    pub fn crop(&self, x: i64, y: i64, w: u32, h: u32) -> Option<Pixmap> {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w as i64).min(self.width as i64);
        let y1 = (y + h as i64).min(self.height as i64);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let mut out = Pixmap::new(cw, ch).ok()?;
        for row in 0..ch {
            let src = self.index(x0 as u32, y0 as u32 + row);
            let dst = out.index(0, row);
            out.data[dst..dst + cw as usize * 4]
                .copy_from_slice(&self.data[src..src + cw as usize * 4]);
        }
        Some(out)
    }

    /// Draws `src` at `(ox, oy)` with simple source-over alpha and a global
    /// `opacity` in `0..=1`. Used for layer moves and stamping.
    pub fn draw_over(&mut self, src: &Pixmap, ox: i64, oy: i64, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity == 0.0 {
            return;
        }
        for sy in 0..src.height as i64 {
            let dy = oy + sy;
            if dy < 0 || dy >= self.height as i64 {
                continue;
            }
            for sx in 0..src.width as i64 {
                let dx = ox + sx;
                if dx < 0 || dx >= self.width as i64 {
                    continue;
                }
                let mut s = src.get(sx, sy);
                s.a = to_u8(s.a as f32 * opacity);
                let d = self.get(dx, dy);
                self.set(dx, dy, source_over(s, d));
            }
        }
    }

    /// Bilinear resample to a new size.
    pub fn resized(&self, w: u32, h: u32) -> Result<Pixmap, PixmapError> {
        Self::check_size(w, h)?;
        let mut out = Pixmap::new(w, h)?;
        // Map destination centres back into source space so the result is not
        // shifted by half a pixel.
        let sx = self.width as f32 / w as f32;
        let sy = self.height as f32 / h as f32;
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * sy - 0.5).max(0.0);
            let y0 = fy.floor() as i64;
            let ty = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * sx - 0.5).max(0.0);
                let x0 = fx.floor() as i64;
                let tx = fx - x0 as f32;
                let p = bilinear(
                    self.get_clamped(x0, y0),
                    self.get_clamped(x0 + 1, y0),
                    self.get_clamped(x0, y0 + 1),
                    self.get_clamped(x0 + 1, y0 + 1),
                    tx,
                    ty,
                );
                out.set(x as i64, y as i64, p);
            }
        }
        Ok(out)
    }

    /// A small copy for a panel thumbnail, at most `max_side` across.
    ///
    /// Every destination pixel is the exact average of the source rectangle
    /// it covers. A fixed grid of samples is cheaper but aliases badly: a
    /// four-by-four grid over a two-pixel stripe pattern lands on the same
    /// phase every time and renders the whole image one flat colour. Reading
    /// the source once costs more, so callers cache the result rather than
    /// rebuilding it each frame.
    pub fn thumbnail(&self, max_side: u32) -> Result<Pixmap, PixmapError> {
        let max_side = max_side.max(1);
        let scale = (max_side as f32 / self.width.max(self.height) as f32).min(1.0);
        let w = ((self.width as f32 * scale).round() as u32).max(1);
        let h = ((self.height as f32 * scale).round() as u32).max(1);
        if w == self.width && h == self.height {
            return Ok(self.clone());
        }
        let mut out = Pixmap::new(w, h)?;
        for y in 0..h {
            // Half-open source rows for this destination row, so no source
            // pixel is counted twice and none is skipped.
            let y0 = (y as u64 * self.height as u64 / h as u64) as u32;
            let y1 = (((y + 1) as u64 * self.height as u64 / h as u64) as u32).max(y0 + 1);
            for x in 0..w {
                let x0 = (x as u64 * self.width as u64 / w as u64) as u32;
                let x1 = (((x + 1) as u64 * self.width as u64 / w as u64) as u32).max(x0 + 1);
                // Premultiplied accumulation, so transparent source pixels do
                // not drag the colour of solid ones towards black.
                let mut acc = [0.0f64; 4];
                let mut n = 0.0f64;
                for sy in y0..y1.min(self.height) {
                    for sx in x0..x1.min(self.width) {
                        let p = self.get(sx as i64, sy as i64);
                        let a = p.a as f64 / 255.0;
                        acc[0] += p.r as f64 * a;
                        acc[1] += p.g as f64 * a;
                        acc[2] += p.b as f64 * a;
                        acc[3] += a;
                        n += 1.0;
                    }
                }
                let px = if n == 0.0 || acc[3] <= 1e-9 {
                    Rgba::TRANSPARENT
                } else {
                    Rgba::new(
                        to_u8((acc[0] / acc[3]) as f32),
                        to_u8((acc[1] / acc[3]) as f32),
                        to_u8((acc[2] / acc[3]) as f32),
                        to_u8((acc[3] / n * 255.0) as f32),
                    )
                };
                out.set(x as i64, y as i64, px);
            }
        }
        Ok(out)
    }

    pub fn flipped_horizontal(&self) -> Pixmap {
        let mut out = self.clone();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                out.set(x, y, self.get(self.width as i64 - 1 - x, y));
            }
        }
        out
    }

    pub fn flipped_vertical(&self) -> Pixmap {
        let mut out = self.clone();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                out.set(x, y, self.get(x, self.height as i64 - 1 - y));
            }
        }
        out
    }

    /// Rotates by a quarter turn. `turns` counts clockwise quarter turns and
    /// wraps, so `-1` and `3` both mean one turn anticlockwise.
    pub fn rotated_quarter(&self, turns: i32) -> Pixmap {
        match turns.rem_euclid(4) {
            0 => self.clone(),
            1 => {
                let mut out = Pixmap::new(self.height, self.width).expect("swap of valid size");
                for y in 0..self.height as i64 {
                    for x in 0..self.width as i64 {
                        out.set(self.height as i64 - 1 - y, x, self.get(x, y));
                    }
                }
                out
            }
            2 => self.flipped_horizontal().flipped_vertical(),
            _ => {
                let mut out = Pixmap::new(self.height, self.width).expect("swap of valid size");
                for y in 0..self.height as i64 {
                    for x in 0..self.width as i64 {
                        out.set(y, self.width as i64 - 1 - x, self.get(x, y));
                    }
                }
                out
            }
        }
    }
}

/// Straight-alpha source-over, the Porter-Duff "over" operator.
#[inline]
pub fn source_over(src: Rgba, dst: Rgba) -> Rgba {
    let sa = src.a as f32 / 255.0;
    if sa >= 1.0 {
        return src;
    }
    if sa <= 0.0 {
        return dst;
    }
    let da = dst.a as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return Rgba::TRANSPARENT;
    }
    let ch = |s: u8, d: u8| to_u8((s as f32 * sa + d as f32 * da * (1.0 - sa)) / oa);
    Rgba::new(
        ch(src.r, dst.r),
        ch(src.g, dst.g),
        ch(src.b, dst.b),
        to_u8(oa * 255.0),
    )
}

#[inline]
fn bilinear(p00: Rgba, p10: Rgba, p01: Rgba, p11: Rgba, tx: f32, ty: f32) -> Rgba {
    // Weight colour by alpha so a transparent neighbour does not drag the hue
    // of a solid pixel towards black.
    let w = |p: Rgba, f: f32| {
        let a = p.a as f32 / 255.0 * f;
        [p.r as f32 * a, p.g as f32 * a, p.b as f32 * a, a]
    };
    let c = [
        w(p00, (1.0 - tx) * (1.0 - ty)),
        w(p10, tx * (1.0 - ty)),
        w(p01, (1.0 - tx) * ty),
        w(p11, tx * ty),
    ];
    let mut acc = [0.0f32; 4];
    for v in c {
        for i in 0..4 {
            acc[i] += v[i];
        }
    }
    if acc[3] <= f32::EPSILON {
        return Rgba::TRANSPARENT;
    }
    Rgba::new(
        to_u8(acc[0] / acc[3]),
        to_u8(acc[1] / acc[3]),
        to_u8(acc[2] / acc[3]),
        to_u8(acc[3] * 255.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_degenerate_and_huge_sizes() {
        assert!(matches!(
            Pixmap::new(0, 10),
            Err(PixmapError::BadSize { .. })
        ));
        assert!(matches!(
            Pixmap::new(10, 0),
            Err(PixmapError::BadSize { .. })
        ));
        assert!(matches!(
            Pixmap::new(MAX_SIDE + 1, 1),
            Err(PixmapError::BadSize { .. })
        ));
        assert!(Pixmap::new(1, 1).is_ok());
    }

    #[test]
    fn a_huge_area_is_refused_before_it_is_allocated() {
        // Each side is legal; the area is 4 GB.
        assert!(matches!(
            Pixmap::new(MAX_SIDE, MAX_SIDE),
            Err(PixmapError::BadSize { .. })
        ));
        assert!(Pixmap::from_raw(MAX_SIDE, MAX_SIDE, Vec::new()).is_err());
    }

    #[test]
    fn rejects_mismatched_buffer() {
        let err = Pixmap::from_raw(2, 2, vec![0; 15]).unwrap_err();
        assert_eq!(
            err,
            PixmapError::BadBufferLen {
                w: 2,
                h: 2,
                got: 15,
                want: 16
            }
        );
    }

    #[test]
    fn out_of_bounds_access_is_safe() {
        let mut p = Pixmap::filled(2, 2, Rgba::WHITE).unwrap();
        assert_eq!(p.get(-1, 0), Rgba::TRANSPARENT);
        assert_eq!(p.get(99, 99), Rgba::TRANSPARENT);
        p.set(-1, -1, Rgba::BLACK); // must not panic or corrupt
        p.set(50, 0, Rgba::BLACK);
        assert_eq!(p.get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn clamped_reads_repeat_the_edge() {
        let mut p = Pixmap::new(2, 2).unwrap();
        p.set(0, 0, Rgba::rgb(10, 20, 30));
        assert_eq!(p.get_clamped(-5, -5), Rgba::rgb(10, 20, 30));
    }

    #[test]
    fn crop_clips_to_bounds() {
        let p = Pixmap::filled(4, 4, Rgba::WHITE).unwrap();
        let c = p.crop(2, 2, 10, 10).unwrap();
        assert_eq!((c.width(), c.height()), (2, 2));
        assert!(p.crop(10, 10, 4, 4).is_none());
        assert!(p.crop(-10, 0, 4, 4).is_none());
    }

    #[test]
    fn source_over_matches_known_values() {
        // Opaque over anything is the source.
        assert_eq!(
            source_over(Rgba::rgb(1, 2, 3), Rgba::WHITE),
            Rgba::rgb(1, 2, 3)
        );
        // Transparent over anything leaves the destination.
        assert_eq!(source_over(Rgba::TRANSPARENT, Rgba::WHITE), Rgba::WHITE);
        // Half-opaque black over white is mid grey.
        let m = source_over(Rgba::new(0, 0, 0, 128), Rgba::WHITE);
        assert!((m.r as i32 - 127).abs() <= 1, "got {m:?}");
        assert_eq!(m.a, 255);
    }

    #[test]
    fn resize_preserves_a_flat_colour() {
        let p = Pixmap::filled(7, 3, Rgba::rgb(40, 90, 200)).unwrap();
        let r = p.resized(20, 11).unwrap();
        assert_eq!((r.width(), r.height()), (20, 11));
        for c in r.data().chunks_exact(4) {
            assert_eq!(&c[..3], &[40, 90, 200]);
        }
    }

    #[test]
    fn a_thumbnail_fits_the_box_and_keeps_the_aspect_ratio() {
        let p = Pixmap::filled(400, 100, Rgba::rgb(10, 20, 30)).unwrap();
        let t = p.thumbnail(40).unwrap();
        assert_eq!((t.width(), t.height()), (40, 10));
        assert_eq!(
            t.get(20, 5),
            Rgba::rgb(10, 20, 30),
            "a flat colour must survive"
        );
    }

    #[test]
    fn a_thumbnail_never_enlarges() {
        let p = Pixmap::filled(8, 6, Rgba::WHITE).unwrap();
        assert_eq!(p.thumbnail(200).unwrap(), p);
    }

    #[test]
    fn a_thumbnail_averages_rather_than_point_sampling() {
        // Alternating black and white columns: averaging gives grey, while
        // point sampling would give whichever column happened to be hit.
        let mut p = Pixmap::new(256, 8).unwrap();
        for y in 0..8i64 {
            for x in 0..256i64 {
                p.set(x, y, if x % 2 == 0 { Rgba::BLACK } else { Rgba::WHITE });
            }
        }
        let t = p.thumbnail(16).unwrap();
        let v = t.get(8, 0).r;
        assert!((100..=155).contains(&v), "expected mid grey, got {v}");
    }

    #[test]
    fn a_thumbnail_of_a_transparent_image_stays_transparent() {
        let p = Pixmap::new(64, 64).unwrap();
        let t = p.thumbnail(16).unwrap();
        assert!(t.data().chunks_exact(4).all(|c| c[3] == 0));
    }

    #[test]
    fn four_quarter_turns_is_identity() {
        let mut p = Pixmap::new(3, 2).unwrap();
        p.set(0, 0, Rgba::rgb(9, 9, 9));
        p.set(2, 1, Rgba::rgb(7, 7, 7));
        let r = p
            .rotated_quarter(1)
            .rotated_quarter(1)
            .rotated_quarter(1)
            .rotated_quarter(1);
        assert_eq!(r, p);
        assert_eq!(p.rotated_quarter(-1), p.rotated_quarter(3));
        assert_eq!(
            (p.rotated_quarter(1).width(), p.rotated_quarter(1).height()),
            (2, 3)
        );
    }

    #[test]
    fn flips_are_involutions() {
        let mut p = Pixmap::new(4, 3).unwrap();
        p.set(0, 2, Rgba::WHITE);
        assert_eq!(p.flipped_horizontal().flipped_horizontal(), p);
        assert_eq!(p.flipped_vertical().flipped_vertical(), p);
    }

    #[test]
    fn draw_over_clips_at_the_edges() {
        let mut dst = Pixmap::filled(4, 4, Rgba::BLACK).unwrap();
        let src = Pixmap::filled(4, 4, Rgba::WHITE).unwrap();
        dst.draw_over(&src, 2, 2, 1.0);
        assert_eq!(dst.get(3, 3), Rgba::WHITE);
        assert_eq!(dst.get(1, 1), Rgba::BLACK);
    }
}
