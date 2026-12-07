//! The Blur Gallery: blurs whose strength varies across the picture.
//!
//! Field, Iris and Tilt-Shift decide how much to blur each pixel, then blend
//! between a few pre-blurred copies; Spin and Path smear along a direction
//! instead. Everything is rendered from the untouched source.

use crate::color::Rgba;
use crate::document::DocError;
use crate::filter::gaussian_blur;
use crate::pixmap::Pixmap;
use crate::transform::sample_bilinear;
use serde::{Deserialize, Serialize};

type Pt = (f32, f32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "blur", rename_all = "kebab-case")]
pub enum BlurSpec {
    /// Pins `(x, y, blur radius)`; the blur between them is interpolated.
    /// `radius` is the strongest blur any pin may ask for.
    Field {
        pins: Vec<(f32, f32, f32)>,
        radius: f32,
    },
    /// A sharp ellipse that falls away to blur; `feather` is how far, as a
    /// fraction of the ellipse's size.
    Iris {
        center: Pt,
        rx: f32,
        ry: f32,
        angle: f32,
        feather: f32,
        radius: f32,
    },
    /// A sharp band, `focus` pixels wide, falling away over `feather` pixels.
    TiltShift {
        center: Pt,
        angle: f32,
        focus: f32,
        feather: f32,
        radius: f32,
    },
    /// Rotational blur through `angle` degrees about `center`.
    Spin { center: Pt, angle: f32 },
    /// Blur along the direction of the nearest part of a path, `speed`
    /// pixels long.
    Path { points: Vec<Pt>, speed: f32 },
}

fn invalid(what: &str) -> DocError {
    DocError::Invalid(what.to_string())
}

fn ok(v: f32) -> bool {
    v.is_finite() && v.abs() < 1.0e6
}

fn ok2(p: Pt) -> bool {
    ok(p.0) && ok(p.1)
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    if hi <= lo {
        return if x >= hi { 1.0 } else { 0.0 };
    }
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blurs `src` as `spec` describes.
pub fn render(src: &Pixmap, spec: &BlurSpec) -> Result<Pixmap, DocError> {
    match spec {
        BlurSpec::Field { pins, radius } => {
            if pins.is_empty() || pins.len() > 64 {
                return Err(invalid("a field blur needs 1 to 64 pins"));
            }
            if !ok(*radius) || pins.iter().any(|p| !(ok(p.0) && ok(p.1) && ok(p.2))) {
                return Err(invalid("a pin is not a finite value"));
            }
            let max = radius.clamp(0.0, 200.0).max(1e-3);
            Ok(variable(src, max, |x, y| {
                let (mut num, mut den) = (0.0f32, 0.0f32);
                for &(px, py, r) in pins {
                    let w = 1.0 / ((px - x).powi(2) + (py - y).powi(2) + 1.0);
                    num += w * r.clamp(0.0, max);
                    den += w;
                }
                (num / den / max).clamp(0.0, 1.0)
            }))
        }
        BlurSpec::Iris {
            center,
            rx,
            ry,
            angle,
            feather,
            radius,
        } => {
            if !(ok2(*center) && ok(*rx) && ok(*ry) && ok(*angle) && ok(*feather) && ok(*radius)) {
                return Err(invalid("the iris has a value that is not finite"));
            }
            let (rx, ry) = (rx.abs().max(1.0), ry.abs().max(1.0));
            let (s, c) = angle.to_radians().sin_cos();
            let feather = feather.clamp(0.01, 10.0);
            let max = radius.clamp(0.0, 200.0);
            Ok(variable(src, max, move |x, y| {
                let (dx, dy) = (x - center.0, y - center.1);
                let (u, v) = (dx * c + dy * s, -dx * s + dy * c);
                let d = ((u / rx).powi(2) + (v / ry).powi(2)).sqrt();
                smoothstep(1.0, 1.0 + feather, d)
            }))
        }
        BlurSpec::TiltShift {
            center,
            angle,
            focus,
            feather,
            radius,
        } => {
            if !(ok2(*center) && ok(*angle) && ok(*focus) && ok(*feather) && ok(*radius)) {
                return Err(invalid("the tilt-shift has a value that is not finite"));
            }
            let (s, c) = angle.to_radians().sin_cos();
            let half = focus.abs() / 2.0;
            let feather = feather.abs().max(1.0);
            let max = radius.clamp(0.0, 200.0);
            Ok(variable(src, max, move |x, y| {
                // Distance from the focus line, which runs along `angle`.
                let dist = ((x - center.0) * -s + (y - center.1) * c).abs();
                smoothstep(half, half + feather, dist)
            }))
        }
        BlurSpec::Spin { center, angle } => {
            if !(ok2(*center) && ok(*angle)) {
                return Err(invalid("the spin has a value that is not finite"));
            }
            Ok(spin(src, *center, angle.clamp(-360.0, 360.0)))
        }
        BlurSpec::Path { points, speed } => {
            if points.len() < 2 || points.len() > 256 {
                return Err(invalid("a path blur needs 2 to 256 points"));
            }
            if !ok(*speed) || !points.iter().all(|&p| ok2(p)) {
                return Err(invalid("the path has a value that is not finite"));
            }
            Ok(along_path(src, points, speed.clamp(0.0, 300.0)))
        }
    }
}

const LEVELS: usize = 6;

/// Blends between copies blurred at 0..`max` according to `amount(x, y)`
/// in 0..=1.
fn variable(src: &Pixmap, max: f32, amount: impl Fn(f32, f32) -> f32) -> Pixmap {
    let copies: Vec<Pixmap> = (0..LEVELS)
        .map(|k| {
            if k == 0 || max <= 0.0 {
                src.clone()
            } else {
                gaussian_blur(src, max * k as f32 / (LEVELS - 1) as f32)
            }
        })
        .collect();
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let a = amount(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let pos = a * (LEVELS - 1) as f32;
            let k = (pos.floor() as usize).min(LEVELS - 2);
            let t = pos - k as f32;
            let (p, q) = (copies[k].get(x, y), copies[k + 1].get(x, y));
            let m = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t).round() as u8;
            out.set(
                x,
                y,
                Rgba::new(m(p.r, q.r), m(p.g, q.g), m(p.b, q.b), m(p.a, q.a)),
            );
        }
    }
    out
}

/// Averages premultiplied samples.
struct Mean {
    c: [f32; 4],
    n: f32,
}

impl Mean {
    fn new() -> Self {
        Mean {
            c: [0.0; 4],
            n: 0.0,
        }
    }
    fn add(&mut self, p: Rgba) {
        let a = p.a as f32 / 255.0;
        self.c[0] += p.r as f32 * a;
        self.c[1] += p.g as f32 * a;
        self.c[2] += p.b as f32 * a;
        self.c[3] += a;
        self.n += 1.0;
    }
    fn get(&self) -> Rgba {
        if self.c[3] <= 1e-6 || self.n == 0.0 {
            return Rgba::TRANSPARENT;
        }
        let q = |v: f32| (v / self.c[3]).round().clamp(0.0, 255.0) as u8;
        Rgba::new(
            q(self.c[0]),
            q(self.c[1]),
            q(self.c[2]),
            (self.c[3] / self.n * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }
}

fn spin(src: &Pixmap, c: Pt, degrees: f32) -> Pixmap {
    let mut out = src.clone();
    if degrees.abs() < 0.01 {
        return out;
    }
    let theta = degrees.to_radians();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (vx, vy) = (x as f32 + 0.5 - c.0, y as f32 + 0.5 - c.1);
            let r = vx.hypot(vy);
            let arc = r * theta.abs();
            if arc < 0.5 {
                continue;
            }
            let n = (arc.ceil() as usize).clamp(3, 64) | 1;
            let mut mean = Mean::new();
            for k in 0..n {
                let a = (k as f32 / (n - 1) as f32 - 0.5) * theta;
                let (s, co) = a.sin_cos();
                let (sx, sy) = (c.0 + vx * co - vy * s, c.1 + vx * s + vy * co);
                mean.add(sample_bilinear(src, sx - 0.5, sy - 0.5));
            }
            out.set(x, y, mean.get());
        }
    }
    out
}

fn along_path(src: &Pixmap, pts: &[Pt], speed: f32) -> Pixmap {
    let mut out = src.clone();
    if speed < 0.5 {
        return out;
    }
    let n = (speed.ceil() as usize).clamp(3, 301) | 1;
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Direction of the segment nearest this pixel.
            let mut best = (f32::INFINITY, (1.0f32, 0.0f32));
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                let len2 = ex * ex + ey * ey;
                if len2 < 1e-9 {
                    continue;
                }
                let t = (((px - a.0) * ex + (py - a.1) * ey) / len2).clamp(0.0, 1.0);
                let d = (a.0 + ex * t - px).powi(2) + (a.1 + ey * t - py).powi(2);
                if d < best.0 {
                    let l = len2.sqrt();
                    best = (d, (ex / l, ey / l));
                }
            }
            let (ux, uy) = best.1;
            let mut mean = Mean::new();
            for k in 0..n {
                let t = (k as f32 / (n - 1) as f32 - 0.5) * speed;
                mean.add(sample_bilinear(src, px + ux * t - 0.5, py + uy * t - 0.5));
            }
            out.set(x, y, mean.get());
        }
    }
    out
}
