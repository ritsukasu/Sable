//! Liquify: pushing, bloating, pinching and twirling pixels with a brush.
//!
//! The brush never edits pixels directly. It edits a *displacement field*:
//! for every output pixel, how far away in the source to look. Pixels are
//! resampled once, at the end, from the untouched original, so a long session
//! of strokes does not blur the picture the way repeated resampling would,
//! and Reconstruct can walk the field back to nothing.

use crate::color::Rgba;
use crate::pixmap::Pixmap;
use serde::{Deserialize, Serialize};

/// What a stroke does to the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Drags pixels along with the brush (Forward Warp).
    Push,
    /// Swells the area under the brush outward (Bloat).
    Bloat,
    /// Pulls the area under the brush inward (Pucker).
    Pucker,
    TwirlClockwise,
    TwirlCounterClockwise,
    /// Eases the field back toward no distortion.
    Reconstruct,
}

impl Mode {
    pub const ALL: [Mode; 6] = [
        Mode::Push,
        Mode::Bloat,
        Mode::Pucker,
        Mode::TwirlClockwise,
        Mode::TwirlCounterClockwise,
        Mode::Reconstruct,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Push => "Forward Warp",
            Mode::Bloat => "Bloat",
            Mode::Pucker => "Pucker",
            Mode::TwirlClockwise => "Twirl Clockwise",
            Mode::TwirlCounterClockwise => "Twirl Counterclockwise",
            Mode::Reconstruct => "Reconstruct",
        }
    }
}

/// One brush gesture: a path (or a single spot held for `steps` dabs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub mode: Mode,
    pub points: Vec<(f32, f32)>,
    pub radius: f32,
    /// 0..=1.
    pub strength: f32,
    /// How many times a single-point stroke is applied, the "hold" of a
    /// mouse button. Ignored once the stroke has a path to follow.
    pub steps: u32,
}

impl Stroke {
    pub fn push(points: &[(f32, f32)], radius: f32, strength: f32) -> Self {
        Self {
            mode: Mode::Push,
            points: points.to_vec(),
            radius,
            strength,
            steps: 1,
        }
    }

    pub fn dab(mode: Mode, at: (f32, f32), radius: f32, strength: f32, steps: u32) -> Self {
        Self {
            mode,
            points: vec![at],
            radius,
            strength,
            steps,
        }
    }
}

const MAX_RADIUS: f32 = 500.0;
const MAX_DABS: f32 = 20_000.0;
/// Reconstruct snaps a displacement this small to exactly zero, so a fully
/// reconstructed picture is bit-identical to the original rather than 0.01 px
/// off it.
const SNAP: f32 = 0.02;

/// The displacement field: output pixel `(x, y)` shows the source at
/// `(x + dx, y + dy)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Warp {
    width: u32,
    height: u32,
    dx: Vec<f32>,
    dy: Vec<f32>,
    /// Per-pixel protection, 255 = fully frozen. Empty means nothing is.
    frozen: Vec<u8>,
}

fn falloff(d: f32, r: f32) -> f32 {
    if d >= r {
        return 0.0;
    }
    let t = 1.0 - (d / r) * (d / r);
    t * t
}

impl Warp {
    pub fn new(width: u32, height: u32) -> Self {
        let n = width as usize * height as usize;
        Self {
            width,
            height,
            dx: vec![0.0; n],
            dy: vec![0.0; n],
            frozen: Vec::new(),
        }
    }

    /// Protects pixels from every later stroke, the Freeze Mask. A map of the
    /// wrong size is ignored rather than indexed past.
    pub fn freeze(&mut self, frozen: &[u8]) {
        if frozen.len() == self.dx.len() && frozen.iter().any(|v| *v > 0) {
            self.frozen = frozen.to_vec();
        }
    }

    pub fn is_identity(&self) -> bool {
        self.dx.iter().chain(&self.dy).all(|v| *v == 0.0)
    }

    pub fn max_displacement(&self) -> f32 {
        self.dx
            .iter()
            .zip(&self.dy)
            .map(|(a, b)| (a * a + b * b).sqrt())
            .fold(0.0, f32::max)
    }

    /// Applies a stroke. A stroke with non-finite numbers is ignored whole,
    /// since one NaN in the field would smear into every later dab.
    pub fn stroke(&mut self, s: &Stroke) {
        if !s.radius.is_finite()
            || !s.strength.is_finite()
            || s.points
                .iter()
                .any(|p| !(p.0.is_finite() && p.1.is_finite()))
        {
            return;
        }
        let radius = s.radius.clamp(1.0, MAX_RADIUS);
        let strength = s.strength.clamp(0.0, 1.0);
        if strength == 0.0 || s.points.is_empty() {
            return;
        }
        let reach = 4.0 * crate::pixmap::MAX_SIDE as f32;
        let pts: Vec<(f32, f32)> = s
            .points
            .iter()
            .map(|p| (p.0.clamp(-reach, reach), p.1.clamp(-reach, reach)))
            .collect();

        if pts.len() == 1 {
            for _ in 0..s.steps.clamp(1, 200) {
                self.dab(s.mode, pts[0], (0.0, 0.0), radius, strength);
            }
            return;
        }
        let step = (radius * 0.15).max(1.0);
        for pair in pts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let len = (vx * vx + vy * vy).sqrt();
            if len < f32::EPSILON {
                continue;
            }
            let step = step.max(len / MAX_DABS);
            let n = (len / step).ceil().max(1.0) as u32;
            // Each dab drags by the distance it travelled, so a full-strength
            // push carries pixels along at the speed of the brush.
            let travel = len / n as f32;
            let dir = (vx / len * travel, vy / len * travel);
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let at = (a.0 + vx * t, a.1 + vy * t);
                self.dab(s.mode, at, dir, radius, strength);
            }
        }
    }

    fn dab(&mut self, mode: Mode, c: (f32, f32), dir: (f32, f32), r: f32, strength: f32) {
        let x0 = ((c.0 - r).floor() as i64).max(0);
        let y0 = ((c.1 - r).floor() as i64).max(0);
        let x1 = ((c.0 + r).ceil() as i64).min(self.width as i64 - 1);
        let y1 = ((c.1 + r).ceil() as i64).min(self.height as i64 - 1);
        let limit = (self.width + self.height) as f32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32, y as f32);
                let (ox, oy) = (px - c.0, py - c.1);
                let d = (ox * ox + oy * oy).sqrt();
                let k = falloff(d, r) * strength;
                if k <= 0.0 {
                    continue;
                }
                let i = y as usize * self.width as usize + x as usize;
                let k = match self.frozen.get(i) {
                    Some(f) => k * (1.0 - *f as f32 / 255.0),
                    None => k,
                };
                if k <= 0.0 {
                    continue;
                }
                let (ddx, ddy): (f32, f32);
                match mode {
                    Mode::Push => {
                        (ddx, ddy) = (-dir.0 * k, -dir.1 * k);
                    }
                    Mode::Bloat => {
                        (ddx, ddy) = (-ox * k * 0.08, -oy * k * 0.08);
                    }
                    Mode::Pucker => {
                        (ddx, ddy) = (ox * k * 0.08, oy * k * 0.08);
                    }
                    Mode::TwirlClockwise | Mode::TwirlCounterClockwise => {
                        let sign = if mode == Mode::TwirlClockwise {
                            -1.0
                        } else {
                            1.0
                        };
                        let a = sign * k * 0.12;
                        let (sn, cs) = a.sin_cos();
                        (ddx, ddy) = (ox * cs - oy * sn - ox, ox * sn + oy * cs - oy);
                    }
                    Mode::Reconstruct => {
                        self.dx[i] *= 1.0 - k;
                        self.dy[i] *= 1.0 - k;
                        if self.dx[i].abs() < SNAP && self.dy[i].abs() < SNAP {
                            self.dx[i] = 0.0;
                            self.dy[i] = 0.0;
                        }
                        continue;
                    }
                }
                self.dx[i] = (self.dx[i] + ddx).clamp(-limit, limit);
                self.dy[i] = (self.dy[i] + ddy).clamp(-limit, limit);
            }
        }
    }

    /// Resamples `src` through the field. Pixels with no displacement are
    /// copied exactly; the rest are bilinear, weighted by alpha so a soft edge
    /// does not pick up a dark fringe from its transparent neighbours.
    pub fn apply(&self, src: &Pixmap) -> Pixmap {
        if self.is_identity() || src.width() != self.width || src.height() != self.height {
            return src.clone();
        }
        let mut out = src.clone();
        for y in 0..self.height {
            for x in 0..self.width {
                let i = y as usize * self.width as usize + x as usize;
                if self.dx[i] == 0.0 && self.dy[i] == 0.0 {
                    continue;
                }
                let sx = (x as f32 + self.dx[i]).clamp(0.0, self.width as f32 - 1.0);
                let sy = (y as f32 + self.dy[i]).clamp(0.0, self.height as f32 - 1.0);
                out.set(i64::from(x), i64::from(y), bilinear(src, sx, sy));
            }
        }
        out
    }
}

fn bilinear(src: &Pixmap, x: f32, y: f32) -> Rgba {
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut acc = [0.0f32; 4];
    for (ox, oy, w) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        if w <= 0.0 {
            continue;
        }
        let c = src.get_clamped(x0 + ox, y0 + oy);
        let a = c.a as f32 / 255.0;
        acc[0] += c.r as f32 * a * w;
        acc[1] += c.g as f32 * a * w;
        acc[2] += c.b as f32 * a * w;
        acc[3] += a * w;
    }
    if acc[3] <= 0.0 {
        return Rgba::TRANSPARENT;
    }
    let u = |v: f32| (v / acc[3]).round().clamp(0.0, 255.0) as u8;
    Rgba::new(
        u(acc[0]),
        u(acc[1]),
        u(acc[2]),
        (acc[3] * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::pixmap::Pixmap;

    fn stripes() -> Pixmap {
        // Vertical stripes, so any horizontal movement is easy to see.
        let mut p = Pixmap::new(40, 40).unwrap();
        for y in 0..40 {
            for x in 0..40 {
                let c = if (x / 4) % 2 == 0 {
                    Rgba::BLACK
                } else {
                    Rgba::WHITE
                };
                p.set(x, y, c);
            }
        }
        p
    }

    #[test]
    fn an_untouched_warp_is_the_identity() {
        let src = stripes();
        let w = Warp::new(40, 40);
        assert!(w.is_identity());
        assert_eq!(w.apply(&src), src);
    }

    #[test]
    fn pushing_moves_pixels_in_the_stroke_direction() {
        let src = stripes();
        let mut w = Warp::new(40, 40);
        // Drag right across the middle: a pixel that was left of the brush
        // ends up to its right.
        w.stroke(&Stroke::push(&[(10.0, 20.0), (30.0, 20.0)], 8.0, 1.0));
        let out = w.apply(&src);
        assert_ne!(out, src);
        // Far from the stroke nothing changes.
        assert_eq!(out.get(5, 2), src.get(5, 2));
        assert_eq!(out.get(35, 38), src.get(35, 38));
    }

    #[test]
    fn bloat_pushes_out_and_pucker_pulls_in() {
        let mut p = Pixmap::filled(41, 41, Rgba::WHITE).unwrap();
        for y in 18..23 {
            for x in 18..23 {
                p.set(x, y, Rgba::BLACK);
            }
        }
        let dark = |m: &Pixmap| m.data().chunks_exact(4).filter(|c| c[0] < 128).count();
        let mut bloat = Warp::new(41, 41);
        bloat.stroke(&Stroke::dab(Mode::Bloat, (20.0, 20.0), 12.0, 1.0, 8));
        let mut pucker = Warp::new(41, 41);
        pucker.stroke(&Stroke::dab(Mode::Pucker, (20.0, 20.0), 12.0, 1.0, 8));
        assert!(dark(&bloat.apply(&p)) > dark(&p));
        assert!(dark(&pucker.apply(&p)) < dark(&p));
    }

    #[test]
    fn twirl_directions_are_opposites() {
        let src = stripes();
        let mut cw = Warp::new(40, 40);
        cw.stroke(&Stroke::dab(
            Mode::TwirlClockwise,
            (20.0, 20.0),
            14.0,
            1.0,
            6,
        ));
        let mut ccw = Warp::new(40, 40);
        ccw.stroke(&Stroke::dab(
            Mode::TwirlCounterClockwise,
            (20.0, 20.0),
            14.0,
            1.0,
            6,
        ));
        assert_ne!(cw.apply(&src), ccw.apply(&src));
    }

    #[test]
    fn reconstruct_undoes_a_push() {
        let src = stripes();
        let mut w = Warp::new(40, 40);
        w.stroke(&Stroke::push(&[(10.0, 20.0), (30.0, 20.0)], 8.0, 1.0));
        assert!(!w.is_identity());
        for _ in 0..40 {
            w.stroke(&Stroke::dab(Mode::Reconstruct, (20.0, 20.0), 40.0, 1.0, 1));
        }
        assert!(w.max_displacement() < 0.01, "{}", w.max_displacement());
        assert_eq!(w.apply(&src), src);
    }

    #[test]
    fn hostile_numbers_do_not_panic_or_poison_the_field() {
        let src = stripes();
        let mut w = Warp::new(40, 40);
        for v in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1.0e9] {
            w.stroke(&Stroke::push(&[(v, v), (20.0, v), (v, 20.0)], v, v));
            w.stroke(&Stroke::dab(Mode::Bloat, (v, v), v, v, 3));
        }
        let out = w.apply(&src);
        assert_eq!((out.width(), out.height()), (40, 40));
        assert!(w.max_displacement().is_finite());
    }

    #[test]
    fn pixels_beyond_the_edge_are_clamped_not_transparent() {
        let src = Pixmap::filled(20, 20, Rgba::rgb(200, 10, 10)).unwrap();
        let mut w = Warp::new(20, 20);
        w.stroke(&Stroke::push(&[(2.0, 10.0), (18.0, 10.0)], 10.0, 1.0));
        let out = w.apply(&src);
        // A solid layer stays solid: the field never samples outside it.
        assert!(out.data().chunks_exact(4).all(|c| c[3] == 255));
    }
}
