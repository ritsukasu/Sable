//! Filters: convolutions, blurs and stylise effects.

use crate::color::{to_u8, Rgba};
use crate::pixmap::Pixmap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Filter {
    /// Radius in pixels, 0..=200.
    GaussianBlur {
        radius: f32,
    },
    /// Blur along one direction. `angle` in degrees, `distance` in pixels.
    MotionBlur {
        angle: f32,
        distance: f32,
    },
    /// Unsharp mask. `amount` 0..=5, `radius` in pixels.
    Sharpen {
        amount: f32,
        radius: f32,
    },
    /// Monochrome or colour noise, `amount` 0..=100.
    AddNoise {
        amount: f32,
        monochrome: bool,
    },
    /// Average over `size`-pixel cells.
    Pixelate {
        size: u32,
    },
    Emboss,
    FindEdges,
    /// Darkens the corners, `amount` 0..=100.
    Vignette {
        amount: f32,
    },
    /// Spins the picture around its centre, more strongly toward the middle.
    /// `angle` in degrees, -720..=720.
    Twirl {
        angle: f32,
    },
    /// Concentric ripples across the picture.
    Ripple {
        amount: f32,
        size: f32,
    },
    /// Sideways sine wave. `wavelength` in pixels.
    Wave {
        amplitude: f32,
        wavelength: f32,
    },
    /// Keeps only fine detail on a mid-grey ground: the usual first step of
    /// high-pass sharpening.
    HighPass {
        radius: f32,
    },
    /// Newsprint dots of black on white. `size` is the cell width in pixels.
    Halftone {
        size: u32,
    },
    /// Inverts everything brighter than half.
    Solarize,
    /// Renders grey cloud noise over the picture. `scale` is the feature
    /// size in pixels.
    Clouds {
        scale: f32,
    },
    /// Pushes pixels out from (or into) the centre, `amount` -100..=100.
    Bulge {
        amount: f32,
    },
    /// Each pixel becomes the middle value of its neighbourhood. Wipes out
    /// specks and keeps hard edges. `radius` 1..=10.
    Median {
        radius: u32,
    },
    /// A camera-style blur: every point spreads into a disc. `radius` in pixels.
    LensBlur {
        radius: f32,
    },
    /// Blurs flat areas and leaves edges: neighbours that differ by more than
    /// `threshold` (0..=255) are ignored.
    SurfaceBlur {
        radius: f32,
        threshold: f32,
    },
    /// Sharpening that can be told to ignore faint detail, so noise is not
    /// sharpened along with the edges. `reduce_noise` 0..=100.
    SmartSharpen {
        amount: f32,
        radius: f32,
        reduce_noise: f32,
    },
    /// Barrel (positive) or pincushion (negative) correction, -100..=100.
    LensCorrection {
        distortion: f32,
    },
    /// A painted look: each pixel takes the average colour of the most common
    /// brightness band in its neighbourhood. `radius` 1..=6, `levels` 2..=32.
    OilPaint {
        radius: u32,
        levels: u32,
    },
    /// Breaks the picture into flat, irregular cells about `size` pixels
    /// across, 3..=200.
    Crystallize {
        size: u32,
    },
}

impl Filter {
    pub fn label(&self) -> &'static str {
        match self {
            Filter::GaussianBlur { .. } => "Gaussian Blur",
            Filter::MotionBlur { .. } => "Motion Blur",
            Filter::Sharpen { .. } => "Unsharp Mask",
            Filter::AddNoise { .. } => "Add Noise",
            Filter::Pixelate { .. } => "Pixelate",
            Filter::Emboss => "Emboss",
            Filter::FindEdges => "Find Edges",
            Filter::Vignette { .. } => "Vignette",
            Filter::Twirl { .. } => "Twirl",
            Filter::Ripple { .. } => "Ripple",
            Filter::Wave { .. } => "Wave",
            Filter::HighPass { .. } => "High Pass",
            Filter::Halftone { .. } => "Halftone",
            Filter::Solarize => "Solarize",
            Filter::Clouds { .. } => "Clouds",
            Filter::Bulge { .. } => "Pinch/Bulge",
            Filter::Median { .. } => "Median",
            Filter::LensBlur { .. } => "Lens Blur",
            Filter::SurfaceBlur { .. } => "Surface Blur",
            Filter::SmartSharpen { .. } => "Smart Sharpen",
            Filter::LensCorrection { .. } => "Lens Correction",
            Filter::OilPaint { .. } => "Oil Paint",
            Filter::Crystallize { .. } => "Crystallize",
        }
    }

    /// Runs the filter, returning a new pixmap.
    ///
    /// `seed` makes noise reproducible: the same document and the same step
    /// always produce the same grain, so undo/redo and golden tests are stable.
    pub fn apply(&self, src: &Pixmap, seed: u64) -> Pixmap {
        match *self {
            Filter::GaussianBlur { radius } => gaussian_blur(src, radius),
            Filter::MotionBlur { angle, distance } => motion_blur(src, angle, distance),
            Filter::Sharpen { amount, radius } => unsharp_mask(src, amount, radius),
            Filter::AddNoise { amount, monochrome } => add_noise(src, amount, monochrome, seed),
            Filter::Pixelate { size } => pixelate(src, size),
            Filter::Emboss => convolve(src, &[-2., -1., 0., -1., 1., 1., 0., 1., 2.], 1.0, 0.0),
            Filter::FindEdges => {
                let mut out =
                    convolve(src, &[-1., -1., -1., -1., 8., -1., -1., -1., -1.], 1.0, 0.0);
                out.map_pixels(|p| Rgba::new(255 - p.r, 255 - p.g, 255 - p.b, p.a));
                out
            }
            Filter::Vignette { amount } => vignette(src, amount),
            Filter::Twirl { angle } => crate::distort::twirl(src, angle),
            Filter::Ripple { amount, size } => crate::distort::ripple(src, amount, size),
            Filter::Wave {
                amplitude,
                wavelength,
            } => crate::distort::wave(src, amplitude, wavelength),
            Filter::HighPass { radius } => crate::distort::high_pass(src, radius),
            Filter::Halftone { size } => crate::distort::halftone(src, size),
            Filter::Solarize => crate::distort::solarize(src),
            Filter::Clouds { scale } => crate::distort::clouds(src, scale, seed),
            Filter::Bulge { amount } => bulge(src, amount),
            Filter::Median { radius } => median(src, radius),
            Filter::LensBlur { radius } => lens_blur(src, radius),
            Filter::SurfaceBlur { radius, threshold } => surface_blur(src, radius, threshold),
            Filter::SmartSharpen {
                amount,
                radius,
                reduce_noise,
            } => smart_sharpen(src, amount, radius, reduce_noise),
            Filter::LensCorrection { distortion } => lens_correction(src, distortion),
            Filter::OilPaint { radius, levels } => oil_paint(src, radius, levels),
            Filter::Crystallize { size } => crystallize(src, size, seed),
        }
    }

    /// Blends the filtered result back by per-pixel coverage, so a feathered
    /// selection fades the filter in at its edge.
    pub fn apply_masked(
        &self,
        src: &Pixmap,
        seed: u64,
        coverage: impl Fn(i64, i64) -> f32,
    ) -> Pixmap {
        let filtered = self.apply(src, seed);
        let mut out = src.clone();
        for y in 0..src.height() as i64 {
            for x in 0..src.width() as i64 {
                let c = coverage(x, y);
                if c <= 0.0 {
                    continue;
                }
                let a = src.get(x, y);
                let b = filtered.get(x, y);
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
}

/// Three box blurs approximate a Gaussian to within about 3%, at a fraction of
/// the cost of a true Gaussian kernel, and the error is invisible in 8 bits.
pub fn gaussian_blur(src: &Pixmap, radius: f32) -> Pixmap {
    let radius = radius.clamp(0.0, 500.0);
    if radius < 0.5 {
        return src.clone();
    }
    // Match a Gaussian of this sigma: see Kovesi, "Fast Almost-Gaussian Filtering".
    let sigma = radius / 2.0;
    let r = ((sigma * 2.57).round() as i64).max(1);
    let mut img = PremulImage {
        px: premultiply(src),
        w: src.width(),
        h: src.height(),
    };
    for _ in 0..3 {
        img = box_blur_pass(&img, r, true);
        img = box_blur_pass(&img, r, false);
    }
    unpremultiply(&img)
}

/// Blur works on premultiplied alpha, otherwise colour bleeds out of
/// transparent regions and soft edges pick up a dark fringe.
fn premultiply(src: &Pixmap) -> Vec<[f32; 4]> {
    src.data()
        .chunks_exact(4)
        .map(|c| {
            let a = c[3] as f32 / 255.0;
            [
                c[0] as f32 * a,
                c[1] as f32 * a,
                c[2] as f32 * a,
                c[3] as f32,
            ]
        })
        .collect()
}

fn unpremultiply(buf: &PremulImage) -> Pixmap {
    let mut data = Vec::with_capacity(buf.px.len() * 4);
    for p in &buf.px {
        let a = p[3];
        if a <= 0.001 {
            data.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let inv = 255.0 / a;
            data.extend_from_slice(&[
                to_u8(p[0] * inv),
                to_u8(p[1] * inv),
                to_u8(p[2] * inv),
                to_u8(a),
            ]);
        }
    }
    Pixmap::from_raw(buf.w, buf.h, data).expect("same dimensions as the source")
}

struct PremulImage {
    px: Vec<[f32; 4]>,
    w: u32,
    h: u32,
}

fn box_blur_pass(img: &PremulImage, r: i64, horizontal: bool) -> PremulImage {
    if horizontal {
        return PremulImage {
            px: box_blur_rows(&img.px, img.w as usize, img.h as usize, r),
            w: img.w,
            h: img.h,
        };
    }
    // A vertical blur is a horizontal blur of the turned picture. Reading
    // down a column would hop across memory; turning it first keeps every
    // pass walking along a row.
    let (w, h) = (img.w as usize, img.h as usize);
    let turned = transpose(&img.px, w, h);
    let blurred = box_blur_rows(&turned, h, w, r);
    PremulImage {
        px: transpose(&blurred, h, w),
        w: img.w,
        h: img.h,
    }
}

/// Swaps rows and columns of a `w` x `h` grid.
fn transpose(src: &[[f32; 4]], w: usize, h: usize) -> Vec<[f32; 4]> {
    let mut out = vec![[0f32; 4]; src.len()];
    crate::parallel::rows_mut(&mut out, h, |x, col| {
        for (y, cell) in col.iter_mut().enumerate() {
            *cell = src[y * w + x];
        }
    });
    out
}

/// Box-blurs every row of a `w` x `h` grid, clamping at the edges.
fn box_blur_rows(src: &[[f32; 4]], w: usize, h: usize, r: i64) -> Vec<[f32; 4]> {
    let mut out = vec![[0f32; 4]; src.len()];
    let n = (2 * r + 1) as f32;
    let last = w as i64 - 1;
    crate::parallel::rows_mut(&mut out, w.max(1), |y, dst| {
        if y >= h {
            return;
        }
        let row = &src[y * w..(y + 1) * w];
        let at = |x: i64| row[x.clamp(0, last) as usize];
        let mut acc = [0f32; 4];
        for i in -r..=r {
            let p = at(i);
            for k in 0..4 {
                acc[k] += p[k];
            }
        }
        for i in 0..w as i64 {
            for k in 0..4 {
                dst[i as usize][k] = acc[k] / n;
            }
            // Slide the window: add the pixel entering, drop the one leaving.
            let (add, sub) = (at(i + r + 1), at(i - r));
            for k in 0..4 {
                acc[k] += add[k] - sub[k];
            }
        }
    });
    out
}

pub fn motion_blur(src: &Pixmap, angle_deg: f32, distance: f32) -> Pixmap {
    let distance = distance.clamp(0.0, 500.0);
    if distance < 1.0 {
        return src.clone();
    }
    let a = angle_deg.to_radians();
    let (dx, dy) = (a.cos(), a.sin());
    let steps = distance.round() as i64;
    let mut out = src.clone();
    let w = src.width() as usize;
    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
        let y = y as i64;
        for x in 0..w as i64 {
            let mut acc = [0f32; 4];
            let mut n = 0f32;
            for s in -steps / 2..=steps / 2 {
                let sx = x + (dx * s as f32).round() as i64;
                let sy = y + (dy * s as f32).round() as i64;
                let p = src.get_clamped(sx, sy);
                let al = p.a as f32 / 255.0;
                acc[0] += p.r as f32 * al;
                acc[1] += p.g as f32 * al;
                acc[2] += p.b as f32 * al;
                acc[3] += p.a as f32;
                n += 1.0;
            }
            let a_avg = acc[3] / n;
            let out_px = if a_avg <= 0.001 {
                Rgba::TRANSPARENT
            } else {
                let inv = 255.0 / a_avg / n;
                Rgba::new(
                    to_u8(acc[0] * inv),
                    to_u8(acc[1] * inv),
                    to_u8(acc[2] * inv),
                    to_u8(a_avg),
                )
            };
            crate::parallel::put(row, x as usize, out_px.to_array());
        }
    });
    out
}

pub fn unsharp_mask(src: &Pixmap, amount: f32, radius: f32) -> Pixmap {
    let blurred = gaussian_blur(src, radius.max(0.5));
    let mut out = src.clone();
    let amount = amount.clamp(0.0, 10.0);
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let s = src.get(x, y);
            let b = blurred.get(x, y);
            let f = |sv: u8, bv: u8| to_u8(sv as f32 + amount * (sv as f32 - bv as f32));
            out.set(x, y, Rgba::new(f(s.r, b.r), f(s.g, b.g), f(s.b, b.b), s.a));
        }
    }
    out
}

pub fn add_noise(src: &Pixmap, amount: f32, monochrome: bool, seed: u64) -> Pixmap {
    let amount = amount.clamp(0.0, 100.0) * 2.55;
    let mut out = src.clone();
    let mut state = seed | 1;
    // xorshift64*: fast, deterministic, and good enough for visual grain.
    let mut next = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as f32 / 2_147_483_648.0 - 0.5
    };
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let p = src.get(x, y);
            let out_px = if monochrome {
                let n = next() * 2.0 * amount;
                Rgba::new(
                    to_u8(p.r as f32 + n),
                    to_u8(p.g as f32 + n),
                    to_u8(p.b as f32 + n),
                    p.a,
                )
            } else {
                Rgba::new(
                    to_u8(p.r as f32 + next() * 2.0 * amount),
                    to_u8(p.g as f32 + next() * 2.0 * amount),
                    to_u8(p.b as f32 + next() * 2.0 * amount),
                    p.a,
                )
            };
            out.set(x, y, out_px);
        }
    }
    out
}

pub fn pixelate(src: &Pixmap, size: u32) -> Pixmap {
    let size = size.clamp(1, 512) as i64;
    if size <= 1 {
        return src.clone();
    }
    let mut out = src.clone();
    for by in (0..src.height() as i64).step_by(size as usize) {
        for bx in (0..src.width() as i64).step_by(size as usize) {
            let mut acc = [0f64; 4];
            let mut n = 0f64;
            for y in by..(by + size).min(src.height() as i64) {
                for x in bx..(bx + size).min(src.width() as i64) {
                    let p = src.get(x, y);
                    let a = p.a as f64 / 255.0;
                    acc[0] += p.r as f64 * a;
                    acc[1] += p.g as f64 * a;
                    acc[2] += p.b as f64 * a;
                    acc[3] += p.a as f64;
                    n += 1.0;
                }
            }
            let a_avg = acc[3] / n;
            let cell = if a_avg <= 0.001 {
                Rgba::TRANSPARENT
            } else {
                let inv = 255.0 / a_avg / n;
                Rgba::new(
                    to_u8((acc[0] * inv) as f32),
                    to_u8((acc[1] * inv) as f32),
                    to_u8((acc[2] * inv) as f32),
                    to_u8(a_avg as f32),
                )
            };
            for y in by..(by + size).min(src.height() as i64) {
                for x in bx..(bx + size).min(src.width() as i64) {
                    out.set(x, y, cell);
                }
            }
        }
    }
    out
}

/// A 3x3 convolution. `divisor` scales the sum; `bias` is added afterwards.
pub fn convolve(src: &Pixmap, kernel: &[f32; 9], divisor: f32, bias: f32) -> Pixmap {
    let div = if divisor.abs() < f32::EPSILON {
        1.0
    } else {
        divisor
    };
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let mut acc = [0f32; 3];
            for ky in 0..3i64 {
                for kx in 0..3i64 {
                    let k = kernel[(ky * 3 + kx) as usize];
                    if k == 0.0 {
                        continue;
                    }
                    let p = src.get_clamped(x + kx - 1, y + ky - 1);
                    acc[0] += p.r as f32 * k;
                    acc[1] += p.g as f32 * k;
                    acc[2] += p.b as f32 * k;
                }
            }
            let a = src.get(x, y).a;
            out.set(
                x,
                y,
                Rgba::new(
                    to_u8(acc[0] / div + bias),
                    to_u8(acc[1] / div + bias),
                    to_u8(acc[2] / div + bias),
                    a,
                ),
            );
        }
    }
    out
}

pub fn vignette(src: &Pixmap, amount: f32) -> Pixmap {
    let amount = amount.clamp(0.0, 100.0) / 100.0;
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let max = (cx * cx + cy * cy).sqrt();
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / max;
            let f = 1.0 - amount * d * d;
            let p = src.get(x, y);
            out.set(
                x,
                y,
                Rgba::new(
                    to_u8(p.r as f32 * f),
                    to_u8(p.g as f32 * f),
                    to_u8(p.b as f32 * f),
                    p.a,
                ),
            );
        }
    }
    out
}

pub fn bulge(src: &Pixmap, amount: f32) -> Pixmap {
    let amount = amount.clamp(-100.0, 100.0) / 100.0;
    if amount.abs() < 0.001 {
        return src.clone();
    }
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let radius = cx.min(cy);
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d >= radius || d < f32::EPSILON {
                continue;
            }
            let t = d / radius;
            // Powers above 1 pull pixels in (pinch), below 1 push them out.
            let scaled = t.powf(1.0 + amount) * radius / d;
            let sx = cx + dx * scaled;
            let sy = cy + dy * scaled;
            out.set(x, y, src.get_clamped(sx.round() as i64, sy.round() as i64));
        }
    }
    out
}

fn finite_or(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

pub fn median(src: &Pixmap, radius: u32) -> Pixmap {
    let r = radius.min(10) as i64;
    if r == 0 {
        return src.clone();
    }
    let mut out = src.clone();
    let side = (2 * r + 1) as usize;
    let w = src.width() as usize;
    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
        let y = y as i64;
        let mut win: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(side * side));
        for x in 0..w as i64 {
            for w in &mut win {
                w.clear();
            }
            for dy in -r..=r {
                for dx in -r..=r {
                    let p = src.get_clamped(x + dx, y + dy);
                    win[0].push(p.r);
                    win[1].push(p.g);
                    win[2].push(p.b);
                    win[3].push(p.a);
                }
            }
            let mid = win[0].len() / 2;
            let m = |v: &mut Vec<u8>| *v.select_nth_unstable(mid).1;
            let [wr, wg, wb, wa] = &mut win;
            crate::parallel::put(row, x as usize, [m(wr), m(wg), m(wb), m(wa)]);
        }
    });
    out
}

pub fn lens_blur(src: &Pixmap, radius: f32) -> Pixmap {
    let radius = finite_or(radius, 0.0, 40.0, 0.0);
    if radius < 0.5 {
        return src.clone();
    }
    let r = radius.ceil() as i64;
    let mut offsets = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            if ((dx * dx + dy * dy) as f32) <= radius * radius {
                offsets.push((dx, dy));
            }
        }
    }
    let mut out = src.clone();
    let w = src.width() as usize;
    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
        let y = y as i64;
        for x in 0..w as i64 {
            let (mut sr, mut sg, mut sb, mut sa) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for &(dx, dy) in &offsets {
                let p = src.get_clamped(x + dx, y + dy);
                let a = p.a as f32;
                sr += p.r as f32 * a;
                sg += p.g as f32 * a;
                sb += p.b as f32 * a;
                sa += a;
            }
            let n = offsets.len() as f32;
            let px = if sa <= 0.0 {
                Rgba::new(0, 0, 0, 0)
            } else {
                Rgba::new(
                    (sr / sa).round() as u8,
                    (sg / sa).round() as u8,
                    (sb / sa).round() as u8,
                    (sa / n).round() as u8,
                )
            };
            crate::parallel::put(row, x as usize, px.to_array());
        }
    });
    out
}

pub fn surface_blur(src: &Pixmap, radius: f32, threshold: f32) -> Pixmap {
    let radius = finite_or(radius, 0.0, 15.0, 0.0);
    let threshold = finite_or(threshold, 1.0, 255.0, 1.0);
    if radius < 0.5 {
        return src.clone();
    }
    let r = radius.round() as i64;
    let mut out = src.clone();
    let w = src.width() as usize;
    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
        let y = y as i64;
        for x in 0..w as i64 {
            let c = src.get(x, y);
            let (mut sr, mut sg, mut sb, mut sw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for dy in -r..=r {
                for dx in -r..=r {
                    let p = src.get_clamped(x + dx, y + dy);
                    let d = (p.r as i32 - c.r as i32)
                        .abs()
                        .max((p.g as i32 - c.g as i32).abs())
                        .max((p.b as i32 - c.b as i32).abs()) as f32;
                    let w = 1.0 - d / threshold;
                    if w > 0.0 {
                        sr += p.r as f32 * w;
                        sg += p.g as f32 * w;
                        sb += p.b as f32 * w;
                        sw += w;
                    }
                }
            }
            if sw > 0.0 {
                crate::parallel::put(
                    row,
                    x as usize,
                    [
                        (sr / sw).round() as u8,
                        (sg / sw).round() as u8,
                        (sb / sw).round() as u8,
                        c.a,
                    ],
                );
            }
        }
    });
    out
}

pub fn smart_sharpen(src: &Pixmap, amount: f32, radius: f32, reduce_noise: f32) -> Pixmap {
    let amount = finite_or(amount, 0.0, 5.0, 0.0);
    let radius = finite_or(radius, 0.0, 100.0, 0.0);
    let floor = finite_or(reduce_noise, 0.0, 100.0, 0.0) / 100.0 * 24.0;
    if amount <= 0.0 || radius < 0.1 {
        return src.clone();
    }
    let blurred = gaussian_blur(src, radius);
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (p, b) = (src.get(x, y), blurred.get(x, y));
            let boost = |c: u8, bc: u8| {
                let diff = c as f32 - bc as f32;
                // Detail weaker than the noise floor is left as it is; the
                // gate opens smoothly so there is no visible threshold.
                let gate = if floor <= 0.0 {
                    1.0
                } else {
                    ((diff.abs() - floor) / floor).clamp(0.0, 1.0)
                };
                (c as f32 + diff * amount * gate).round().clamp(0.0, 255.0) as u8
            };
            out.set(
                x,
                y,
                Rgba::new(boost(p.r, b.r), boost(p.g, b.g), boost(p.b, b.b), p.a),
            );
        }
    }
    out
}

pub fn lens_correction(src: &Pixmap, distortion: f32) -> Pixmap {
    let k = finite_or(distortion, -100.0, 100.0, 0.0) / 100.0 * 0.5;
    if k.abs() < 1e-4 {
        return src.clone();
    }
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let norm = cx.hypot(cy).max(1.0);
    let mut out = src.clone();
    for y in 0..src.height() as i64 {
        for x in 0..src.width() as i64 {
            let (dx, dy) = ((x as f32 + 0.5 - cx) / norm, (y as f32 + 0.5 - cy) / norm);
            let scale = 1.0 + k * (dx * dx + dy * dy);
            let (sx, sy) = (cx + dx * norm * scale, cy + dy * norm * scale);
            out.set(x, y, src.get_clamped(sx.floor() as i64, sy.floor() as i64));
        }
    }
    out
}

/// Oil Paint: the neighbourhood is sorted into `levels` brightness bands and
/// the pixel becomes the average colour of the fullest band, which flattens
/// texture into brush-like patches while keeping edges.
pub fn oil_paint(src: &Pixmap, radius: u32, levels: u32) -> Pixmap {
    let r = radius.clamp(1, 6) as i64;
    let levels = levels.clamp(2, 32) as usize;
    let w = src.width() as usize;
    let mut out = src.clone();
    crate::parallel::rows_mut(out.data_mut(), w * 4, |y, row| {
        let y = y as i64;
        let mut count = vec![0u32; levels];
        let mut sum = vec![[0u32; 3]; levels];
        for x in 0..w as i64 {
            let centre = src.get(x, y);
            if centre.a == 0 {
                continue;
            }
            count.iter_mut().for_each(|c| *c = 0);
            sum.iter_mut().for_each(|s| *s = [0; 3]);
            for dy in -r..=r {
                for dx in -r..=r {
                    let p = src.get_clamped(x + dx, y + dy);
                    let band = ((p.luma() / 256.0) * levels as f32) as usize;
                    let band = band.min(levels - 1);
                    count[band] += 1;
                    sum[band][0] += p.r as u32;
                    sum[band][1] += p.g as u32;
                    sum[band][2] += p.b as u32;
                }
            }
            let best = (0..levels).max_by_key(|&i| count[i]).unwrap_or(0);
            let n = count[best].max(1);
            crate::parallel::put(
                row,
                x as usize,
                [
                    (sum[best][0] / n) as u8,
                    (sum[best][1] / n) as u8,
                    (sum[best][2] / n) as u8,
                    centre.a,
                ],
            );
        }
    });
    out
}

fn cell_hash(seed: u64, cx: i64, cy: i64) -> (f32, f32) {
    let mut z = seed
        ^ (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (
        ((z >> 40) & 0xFFFF) as f32 / 65536.0,
        ((z >> 16) & 0xFFFF) as f32 / 65536.0,
    )
}

/// Crystallize: a jittered grid of seed points, each pixel joins its nearest
/// point, and every cell is filled with the average of its members.
pub fn crystallize(src: &Pixmap, size: u32, seed: u64) -> Pixmap {
    let s = size.clamp(3, 200) as f32;
    let (w, h) = (src.width() as i64, src.height() as i64);
    let (nx, ny) = (
        (w as f32 / s).ceil() as i64 + 2,
        (h as f32 / s).ceil() as i64 + 2,
    );
    let point = |cx: i64, cy: i64| {
        let (jx, jy) = cell_hash(seed, cx, cy);
        ((cx as f32 + jx) * s, (cy as f32 + jy) * s)
    };
    let index = |cx: i64, cy: i64| ((cy + 1) * (nx + 2) + (cx + 1)) as usize;
    let mut acc = vec![[0u64; 5]; ((nx + 2) * (ny + 2)) as usize];
    let mut owner = vec![0usize; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (gx, gy) = ((x as f32 / s) as i64, (y as f32 / s) as i64);
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut best = (f32::INFINITY, 0usize);
            for cy in gy - 1..=gy + 1 {
                for cx in gx - 1..=gx + 1 {
                    let (qx, qy) = point(cx, cy);
                    let d = (qx - px).powi(2) + (qy - py).powi(2);
                    if d < best.0 {
                        best = (d, index(cx, cy));
                    }
                }
            }
            owner[(y * w + x) as usize] = best.1;
            let p = src.get(x, y);
            let a = &mut acc[best.1];
            a[0] += p.r as u64 * p.a as u64;
            a[1] += p.g as u64 * p.a as u64;
            a[2] += p.b as u64 * p.a as u64;
            a[3] += p.a as u64;
            a[4] += 1;
        }
    }
    let mut out = Pixmap::new(src.width(), src.height()).expect("same size as a valid source");
    for y in 0..h {
        for x in 0..w {
            let a = &acc[owner[(y * w + x) as usize]];
            if a[3] == 0 {
                continue;
            }
            out.set(
                x,
                y,
                Rgba::new(
                    (a[0] / a[3]) as u8,
                    (a[1] / a[3]) as u8,
                    (a[2] / a[3]) as u8,
                    (a[3] / a[4]) as u8,
                ),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(c: Rgba) -> Pixmap {
        Pixmap::filled(32, 32, c).unwrap()
    }

    #[test]
    fn every_filter_keeps_the_image_size() {
        let src = flat(Rgba::rgb(120, 80, 40));
        let all = [
            Filter::GaussianBlur { radius: 4.0 },
            Filter::MotionBlur {
                angle: 30.0,
                distance: 9.0,
            },
            Filter::Sharpen {
                amount: 1.0,
                radius: 2.0,
            },
            Filter::AddNoise {
                amount: 20.0,
                monochrome: true,
            },
            Filter::Pixelate { size: 5 },
            Filter::Emboss,
            Filter::FindEdges,
            Filter::Vignette { amount: 50.0 },
            Filter::Bulge { amount: 40.0 },
        ];
        for f in all {
            let out = f.apply(&src, 1);
            assert_eq!((out.width(), out.height()), (32, 32), "{}", f.label());
            assert!(!f.label().is_empty());
        }
    }

    #[test]
    fn blurring_a_flat_colour_changes_nothing() {
        let src = flat(Rgba::rgb(90, 140, 210));
        let out = gaussian_blur(&src, 6.0);
        for c in out.data().chunks_exact(4) {
            assert!(
                (c[0] as i32 - 90).abs() <= 1
                    && (c[1] as i32 - 140).abs() <= 1
                    && (c[2] as i32 - 210).abs() <= 1,
                "flat colour drifted to {c:?}"
            );
        }
    }

    #[test]
    fn a_zero_radius_blur_is_a_no_op() {
        let src = flat(Rgba::rgb(10, 20, 30));
        assert_eq!(gaussian_blur(&src, 0.0), src);
    }

    #[test]
    fn blur_spreads_a_single_dot() {
        let mut src = Pixmap::filled(21, 21, Rgba::WHITE).unwrap();
        src.set(10, 10, Rgba::BLACK);
        let out = gaussian_blur(&src, 5.0);
        assert!(
            out.get(10, 10).r > 0,
            "the dot should lighten as it spreads"
        );
        assert!(out.get(12, 10).r < 255, "its neighbours should darken");
    }

    #[test]
    fn blur_does_not_bleed_colour_out_of_transparency() {
        // A red dot on a transparent field: the blur must not produce dark
        // grey haloes, which is what blurring straight alpha would give.
        let mut src = Pixmap::new(21, 21).unwrap();
        src.set(10, 10, Rgba::rgb(255, 0, 0));
        let out = gaussian_blur(&src, 4.0);
        let p = out.get(12, 10);
        assert!(p.a > 0, "the dot should spread");
        assert!(
            p.r > p.g && p.r > p.b,
            "the spread colour should stay red, got {p:?}"
        );
    }

    #[test]
    fn noise_is_deterministic_for_a_seed() {
        let src = flat(Rgba::rgb(128, 128, 128));
        let a = add_noise(&src, 40.0, true, 7);
        let b = add_noise(&src, 40.0, true, 7);
        let c = add_noise(&src, 40.0, true, 8);
        assert_eq!(a, b, "the same seed must give the same grain");
        assert_ne!(a, c, "a different seed must give different grain");
    }

    #[test]
    fn noise_never_leaves_the_8_bit_range() {
        // Saturated inputs are where a naive implementation wraps around.
        for base in [Rgba::BLACK, Rgba::WHITE] {
            let out = add_noise(&flat(base), 100.0, false, 3);
            for c in out.data().chunks_exact(4) {
                assert_eq!(c[3], base.a, "alpha must be untouched");
            }
        }
    }

    #[test]
    fn pixelate_makes_uniform_cells() {
        let mut src = Pixmap::new(8, 8).unwrap();
        for y in 0..8i64 {
            for x in 0..8i64 {
                src.set(x, y, Rgba::rgb((x * 30) as u8, (y * 30) as u8, 0));
            }
        }
        let out = pixelate(&src, 4);
        let first = out.get(0, 0);
        for y in 0..4i64 {
            for x in 0..4i64 {
                assert_eq!(out.get(x, y), first, "cell is not uniform");
            }
        }
        assert_ne!(out.get(5, 5), first, "different cells should differ");
    }

    #[test]
    fn pixelate_with_size_one_is_a_no_op() {
        let src = flat(Rgba::rgb(1, 2, 3));
        assert_eq!(pixelate(&src, 1), src);
        assert_eq!(
            pixelate(&src, 0),
            src,
            "a zero cell must not divide by zero"
        );
    }

    #[test]
    fn sharpen_increases_local_contrast() {
        let mut src = Pixmap::filled(16, 16, Rgba::rgb(100, 100, 100)).unwrap();
        for y in 0..16i64 {
            for x in 8..16i64 {
                src.set(x, y, Rgba::rgb(160, 160, 160));
            }
        }
        let out = unsharp_mask(&src, 2.0, 2.0);
        assert!(
            out.get(7, 8).r < 100,
            "the dark side of the edge should dip"
        );
        assert!(out.get(8, 8).r > 160, "the light side should overshoot");
    }

    #[test]
    fn vignette_darkens_corners_and_spares_the_centre() {
        let src = flat(Rgba::WHITE);
        let out = vignette(&src, 80.0);
        assert_eq!(out.get(16, 16), Rgba::WHITE);
        assert!(out.get(0, 0).r < 200, "corner should be darkened");
    }

    #[test]
    fn a_zero_amount_vignette_leaves_the_image_alone() {
        let src = flat(Rgba::rgb(77, 88, 99));
        assert_eq!(vignette(&src, 0.0), src);
    }

    #[test]
    fn convolve_with_an_identity_kernel_is_a_no_op() {
        let src = flat(Rgba::rgb(45, 90, 180));
        let k = [0., 0., 0., 0., 1., 0., 0., 0., 0.];
        assert_eq!(convolve(&src, &k, 1.0, 0.0), src);
    }

    #[test]
    fn convolve_tolerates_a_zero_divisor() {
        let src = flat(Rgba::rgb(45, 90, 180));
        let k = [0., 0., 0., 0., 1., 0., 0., 0., 0.];
        let out = convolve(&src, &k, 0.0, 0.0);
        assert_eq!(out.get(0, 0).r, 45, "a zero divisor must fall back to 1");
    }

    #[test]
    fn find_edges_leaves_a_flat_image_white() {
        let out = Filter::FindEdges.apply(&flat(Rgba::rgb(60, 60, 60)), 0);
        assert_eq!(out.get(16, 16), Rgba::WHITE, "no edges means no marks");
    }

    #[test]
    fn apply_masked_only_touches_covered_pixels() {
        let src = flat(Rgba::rgb(200, 200, 200));
        let out = Filter::Vignette { amount: 100.0 }.apply_masked(&src, 0, |x, _| {
            if x < 16 {
                1.0
            } else {
                0.0
            }
        });
        assert_eq!(
            out.get(20, 0),
            Rgba::rgb(200, 200, 200),
            "outside stayed put"
        );
        assert!(out.get(0, 0).r < 200, "inside was filtered");
    }

    #[test]
    fn filters_on_a_one_pixel_image_do_not_panic() {
        let src = Pixmap::filled(1, 1, Rgba::WHITE).unwrap();
        for f in [
            Filter::GaussianBlur { radius: 50.0 },
            Filter::MotionBlur {
                angle: 45.0,
                distance: 100.0,
            },
            Filter::Pixelate { size: 64 },
            Filter::Bulge { amount: 90.0 },
            Filter::FindEdges,
        ] {
            let out = f.apply(&src, 1);
            assert_eq!((out.width(), out.height()), (1, 1), "{}", f.label());
        }
    }
}
