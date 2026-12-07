//! Distortion and render filters: Twirl, Ripple, Wave, High Pass, Halftone,
//! Solarize and Clouds. Every one accepts any number, including NaN and
//! infinity, and never panics on a tiny picture.

use crate::color::Rgba;
use crate::pixmap::Pixmap;
use crate::transform::sample_bilinear;

fn finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Builds a picture by asking, for each output pixel, where to read from.
/// Pixels whose source falls outside the picture keep their own value.
fn remap(src: &Pixmap, at: impl Fn(f32, f32) -> (f32, f32)) -> Pixmap {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (sx, sy) = at(x as f32 + 0.5, y as f32 + 0.5);
            if sx < 0.0 || sy < 0.0 || sx >= w || sy >= h {
                continue;
            }
            out.set(x, y, sample_bilinear(src, sx - 0.5, sy - 0.5));
        }
    }
    out
}

pub fn twirl(src: &Pixmap, angle: f32) -> Pixmap {
    let angle = finite(angle, -720.0, 720.0, 0.0).to_radians();
    if angle == 0.0 {
        return src.clone();
    }
    let (cx, cy) = (src.width() as f32 / 2.0, src.height() as f32 / 2.0);
    let radius = cx.min(cy).max(1.0);
    remap(src, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let d = (dx * dx + dy * dy).sqrt();
        if d >= radius {
            return (x, y);
        }
        let falloff = 1.0 - d / radius;
        let a = angle * falloff * falloff;
        let (s, c) = a.sin_cos();
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    })
}

pub fn ripple(src: &Pixmap, amount: f32, size: f32) -> Pixmap {
    let amount = finite(amount, -100.0, 100.0, 0.0);
    if amount == 0.0 {
        return src.clone();
    }
    let size = finite(size, 2.0, 400.0, 20.0);
    let (cx, cy) = (src.width() as f32 / 2.0, src.height() as f32 / 2.0);
    remap(src, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let d = (dx * dx + dy * dy).sqrt();
        if d < f32::EPSILON {
            return (x, y);
        }
        let push = amount * (d / size * std::f32::consts::TAU).sin();
        (x + dx / d * push, y + dy / d * push)
    })
}

pub fn wave(src: &Pixmap, amplitude: f32, wavelength: f32) -> Pixmap {
    let amplitude = finite(amplitude, -200.0, 200.0, 0.0);
    if amplitude == 0.0 {
        return src.clone();
    }
    let wavelength = finite(wavelength, 2.0, 2000.0, 40.0);
    remap(src, |x, y| {
        (
            x + amplitude * (y / wavelength * std::f32::consts::TAU).sin(),
            y,
        )
    })
}

pub fn solarize(src: &Pixmap) -> Pixmap {
    let mut out = src.clone();
    out.map_pixels(|p| {
        let f = |v: u8| if v > 128 { 255 - v } else { v };
        Rgba::new(f(p.r), f(p.g), f(p.b), p.a)
    });
    out
}

pub fn high_pass(src: &Pixmap, radius: f32) -> Pixmap {
    let radius = finite(radius, 0.1, 100.0, 3.0);
    let blurred = crate::filter::gaussian_blur(src, radius);
    let mut out = src.clone();
    for (o, b) in out
        .data_mut()
        .chunks_exact_mut(4)
        .zip(blurred.data().chunks_exact(4))
    {
        for i in 0..3 {
            o[i] = (o[i] as i32 - b[i] as i32 + 128).clamp(0, 255) as u8;
        }
    }
    out
}

pub fn halftone(src: &Pixmap, size: u32) -> Pixmap {
    let size = size.clamp(2, 64) as f32;
    let mut out = src.clone();
    let (sx, sy) = (src.width() as i64, src.height() as i64);
    for y in 0..sy {
        for x in 0..sx {
            let p = src.get(x, y);
            let luma = (0.299 * p.r as f32 + 0.587 * p.g as f32 + 0.114 * p.b as f32) / 255.0;
            // Dots sit on a grid turned 45 degrees, as in print.
            let (u, v) = (
                (x as f32 + y as f32) * std::f32::consts::FRAC_1_SQRT_2,
                (x as f32 - y as f32) * std::f32::consts::FRAC_1_SQRT_2,
            );
            let (fu, fv) = (u / size, v / size);
            let (du, dv) = (fu - fu.round(), fv - fv.round());
            let dist = (du * du + dv * dv).sqrt();
            // Darker areas get bigger dots; 0.7071 reaches the cell corners.
            let radius = (1.0 - luma).sqrt() * std::f32::consts::FRAC_1_SQRT_2;
            let ink = if dist <= radius { 0 } else { 255 };
            out.set(x, y, Rgba::new(ink, ink, ink, p.a));
        }
    }
    out
}

fn hash(x: i64, y: i64, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ seed.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32, seed: u64) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i64, dy: i64| hash(xi as i64 + dx, yi as i64 + dy, seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    top + (bottom - top) * sy
}

pub fn clouds(src: &Pixmap, scale: f32, seed: u64) -> Pixmap {
    let scale = finite(scale, 2.0, 2000.0, 60.0);
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (mut sum, mut amp, mut norm, mut freq) = (0.0_f32, 1.0_f32, 0.0_f32, 1.0_f32);
            for octave in 0..5_u64 {
                sum += amp
                    * value_noise(
                        x as f32 / scale * freq,
                        y as f32 / scale * freq,
                        seed.wrapping_add(octave),
                    );
                norm += amp;
                amp *= 0.5;
                freq *= 2.0;
            }
            let v = ((sum / norm - 0.15) * 1.4).clamp(0.0, 1.0);
            let g = (v * 255.0) as u8;
            out.set(x, y, Rgba::new(g, g, g, 255));
        }
    }
    out
}
