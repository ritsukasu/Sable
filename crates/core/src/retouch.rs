//! Red Eye, the erasers, Pattern Stamp, Mixer Brush and the Art History
//! Brush. Each takes the document and edits the active layer, honouring the
//! selection and the layer lock the way every other pixel edit does.

use crate::color::Rgba;
use crate::document::{DocError, Document};
use crate::paint::{Brush, Stroke};
use crate::pixmap::Pixmap;
use crate::selection::Mask;

fn finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

fn selection_at(doc: &Document, x: i64, y: i64) -> f32 {
    doc.selection
        .as_ref()
        .map_or(1.0, |m| m.get(x, y) as f32 / 255.0)
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba::new(
        lerp(a.r, b.r, t),
        lerp(a.g, b.g, t),
        lerp(a.b, b.b, t),
        lerp(a.a, b.a, t),
    )
}

/// splitmix64: a small seeded generator, so a replayed stroke lands the same.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Coverage of a stroke over the whole document, 0..=1 per pixel.
fn stroke_coverage(
    doc: &Document,
    brush: Brush,
    points: &[(f32, f32, f32)],
    seed: u64,
) -> Vec<f32> {
    let mut st = Stroke::new(doc.width, doc.height, brush, Rgba::BLACK, false);
    st.set_seed(seed);
    for &(x, y, p) in points {
        st.add_point(x, y, p);
    }
    st.coverage().iter().map(|c| *c as f32 / 255.0).collect()
}

/// Turns red pupils dark: red-dominant pixels inside the circle are pulled
/// toward the average of their green and blue.
pub fn red_eye(
    doc: &mut Document,
    x: f32,
    y: f32,
    radius: f32,
    darken: f32,
) -> Result<(), DocError> {
    let radius = finite(radius, 0.0, 500.0, 0.0);
    let darken = finite(darken, 0.0, 100.0, 0.0) / 100.0;
    let (cx, cy) = (finite(x, -1.0e6, 1.0e6, 0.0), finite(y, -1.0e6, 1.0e6, 0.0));
    let sel: Vec<f32> = (0..doc.height as i64)
        .flat_map(|py| (0..doc.width as i64).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let w = doc.width as usize;
    let layer = doc.active_layer_mut()?;
    if radius < 0.5 {
        return Ok(());
    }
    let (x0, x1) = (
        ((cx - radius).floor() as i64).max(0),
        ((cx + radius).ceil() as i64).min(layer.pixels.width() as i64 - 1),
    );
    let (y0, y1) = (
        ((cy - radius).floor() as i64).max(0),
        ((cy + radius).ceil() as i64).min(layer.pixels.height() as i64 - 1),
    );
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
            if d > radius {
                continue;
            }
            let p = layer.pixels.get(px, py);
            let other = p.g.max(p.b) as f32;
            if (p.r as f32) < 1.35 * other + 20.0 {
                continue; // not red enough to be a red eye
            }
            let falloff = if d < radius * 0.8 {
                1.0
            } else {
                (radius - d) / (radius * 0.2)
            };
            let k = darken * falloff * sel[py as usize * w + px as usize];
            let target = (p.g as f32 + p.b as f32) / 2.0 * (1.0 - 0.3 * darken);
            let r = (p.r as f32 + (target - p.r as f32) * k)
                .round()
                .clamp(0.0, 255.0) as u8;
            layer.pixels.set(px, py, Rgba::new(r, p.g, p.b, p.a));
        }
    }
    Ok(())
}

/// Click a colour and it turns transparent.
pub fn magic_erase(
    doc: &mut Document,
    x: i64,
    y: i64,
    tolerance: u8,
    contiguous: bool,
) -> Result<(), DocError> {
    let mask = Mask::magic_wand(&doc.active_layer()?.pixels, x, y, tolerance, contiguous)?;
    let (w, h) = (doc.width as i64, doc.height as i64);
    let sel: Vec<f32> = (0..h)
        .flat_map(|py| (0..w).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let layer = doc.active_layer_mut()?;
    for py in 0..h {
        for px in 0..w {
            let c = mask.get(px, py) as f32 / 255.0 * sel[(py * w + px) as usize];
            if c > 0.0 {
                let p = layer.pixels.get(px, py);
                layer.pixels.set(
                    px,
                    py,
                    Rgba::new(p.r, p.g, p.b, (p.a as f32 * (1.0 - c)).round() as u8),
                );
            }
        }
    }
    Ok(())
}

/// Erases the colour found under the brush's first dab, wherever the brush
/// travels, and leaves every other colour alone.
pub fn background_erase(
    doc: &mut Document,
    points: &[(f32, f32, f32)],
    brush: Brush,
    tolerance: u8,
) -> Result<(), DocError> {
    let Some(&(sx, sy, _)) = points.first() else {
        return Ok(());
    };
    if !(sx.is_finite() && sy.is_finite()) {
        return Ok(());
    }
    let cov = stroke_coverage(doc, brush, points, 0);
    let sel: Vec<f32> = (0..doc.height as i64)
        .flat_map(|py| (0..doc.width as i64).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let w = doc.width as usize;
    let layer = doc.active_layer_mut()?;
    let target = layer
        .pixels
        .get_clamped(sx.round() as i64, sy.round() as i64);
    let tol = tolerance as f32;
    for py in 0..layer.pixels.height() as i64 {
        for px in 0..layer.pixels.width() as i64 {
            let i = py as usize * w + px as usize;
            let c = cov.get(i).copied().unwrap_or(0.0);
            if c <= 0.0 {
                continue;
            }
            let p = layer.pixels.get(px, py);
            let d = (p.r as i32 - target.r as i32)
                .abs()
                .max((p.g as i32 - target.g as i32).abs())
                .max((p.b as i32 - target.b as i32).abs()) as f32;
            // Fully erased inside the tolerance, fading out over the next half.
            let likeness = ((tol * 1.5 - d) / (tol * 0.5).max(1.0)).clamp(0.0, 1.0);
            let k = c * likeness * sel[i];
            if k > 0.0 {
                layer.pixels.set(
                    px,
                    py,
                    Rgba::new(p.r, p.g, p.b, (p.a as f32 * (1.0 - k)).round() as u8),
                );
            }
        }
    }
    Ok(())
}

/// Paints a tile that is anchored to the document, so it lines up however the
/// stroke arrives.
pub fn pattern_stamp(
    doc: &mut Document,
    points: &[(f32, f32, f32)],
    brush: Brush,
    pattern: &Pixmap,
    seed: u64,
) -> Result<(), DocError> {
    let cov = stroke_coverage(doc, brush, points, seed);
    let sel: Vec<f32> = (0..doc.height as i64)
        .flat_map(|py| (0..doc.width as i64).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let w = doc.width as usize;
    let (pw, ph) = (pattern.width() as i64, pattern.height() as i64);
    let layer = doc.active_layer_mut()?;
    for py in 0..layer.pixels.height() as i64 {
        for px in 0..layer.pixels.width() as i64 {
            let i = py as usize * w + px as usize;
            let c = cov.get(i).copied().unwrap_or(0.0) * sel[i];
            if c <= 0.0 {
                continue;
            }
            let tile = pattern.get(px.rem_euclid(pw), py.rem_euclid(ph));
            let k = c * tile.a as f32 / 255.0;
            let p = layer.pixels.get(px, py);
            layer
                .pixels
                .set(px, py, mix(p, Rgba::new(tile.r, tile.g, tile.b, 255), k));
        }
    }
    Ok(())
}

/// Wet paint: the brush carries colour, picks up some of what it passes over,
/// and gradually runs dry.
///
/// `wetness` is how much of the canvas it picks up each dab, `load` how much
/// paint it starts with, `mix` how much of what it carries (rather than its
/// own colour) it puts down. All 0..=100.
pub fn mixer_brush(
    doc: &mut Document,
    points: &[(f32, f32, f32)],
    brush: Brush,
    color: Rgba,
    wetness: f32,
    load: f32,
    mix_amount: f32,
) -> Result<(), DocError> {
    let wet = finite(wetness, 0.0, 100.0, 0.0) / 100.0;
    let mut loadf = finite(load, 0.0, 100.0, 0.0) / 100.0;
    let mixf = finite(mix_amount, 0.0, 100.0, 0.0) / 100.0;
    let size = finite(brush.size, 1.0, 500.0, 10.0);
    let radius = size / 2.0;
    let hardness = finite(brush.hardness, 0.0, 1.0, 0.5);
    let spacing = (size * 0.2).max(1.0);
    // The path, as a list of dab centres, capped so a huge stroke stays cheap.
    let mut centres: Vec<(f32, f32)> = Vec::new();
    let pts: Vec<(f32, f32)> = points
        .iter()
        .filter(|(x, y, _)| x.is_finite() && y.is_finite())
        .map(|&(x, y, _)| (x.clamp(-1.0e5, 1.0e5), y.clamp(-1.0e5, 1.0e5)))
        .collect();
    for (i, &p) in pts.iter().enumerate() {
        if i == 0 {
            centres.push(p);
            continue;
        }
        let q = pts[i - 1];
        let len = ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt();
        let steps = ((len / spacing).ceil() as usize).clamp(1, 4000);
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            centres.push((q.0 + (p.0 - q.0) * t, q.1 + (p.1 - q.1) * t));
        }
        if centres.len() > 20_000 {
            break;
        }
    }
    let sel: Vec<f32> = (0..doc.height as i64)
        .flat_map(|py| (0..doc.width as i64).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let w = doc.width as usize;
    let layer = doc.active_layer_mut()?;
    let (lw, lh) = (layer.pixels.width() as i64, layer.pixels.height() as i64);
    let mut carried = color;
    let mut prev: Option<(f32, f32)> = None;
    for &(cx, cy) in &centres {
        // What the brush drags comes from where it just was.
        let (sx, sy) = prev.unwrap_or((cx, cy));
        let picked = layer
            .pixels
            .get_clamped(sx.round() as i64, sy.round() as i64);
        carried = mix(carried, picked, wet * 0.6);
        let deposit = mix(color, carried, mixf);
        let (x0, x1) = (
            ((cx - radius).floor() as i64).max(0),
            ((cx + radius).ceil() as i64).min(lw - 1),
        );
        let (y0, y1) = (
            ((cy - radius).floor() as i64).max(0),
            ((cy + radius).ceil() as i64).min(lh - 1),
        );
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
                if d >= radius {
                    continue;
                }
                let edge = ((1.0 - d / radius) / (1.0 - hardness).max(0.05)).clamp(0.0, 1.0);
                let k = edge * loadf * sel[py as usize * w + px as usize];
                if k > 0.0 {
                    let p = layer.pixels.get(px, py);
                    let out = mix(p, Rgba::new(deposit.r, deposit.g, deposit.b, 255), k);
                    layer.pixels.set(px, py, out);
                }
            }
        }
        loadf *= 0.985;
        prev = Some((cx, cy));
    }
    Ok(())
}

/// Repaints from a source as a flurry of short, loose strokes in the colours
/// the source has there, for a painted look.
pub fn art_history(
    doc: &mut Document,
    points: &[(f32, f32, f32)],
    brush: Brush,
    source: &Pixmap,
    seed: u64,
) -> Result<(), DocError> {
    if source.width() != doc.width || source.height() != doc.height {
        return Err(DocError::SourceMismatch);
    }
    let size = finite(brush.size, 1.0, 300.0, 10.0);
    let radius = size / 2.0;
    let sel: Vec<f32> = (0..doc.height as i64)
        .flat_map(|py| (0..doc.width as i64).map(move |px| (px, py)))
        .map(|(px, py)| selection_at(doc, px, py))
        .collect();
    let w = doc.width as usize;
    let layer = doc.active_layer_mut()?;
    let (lw, lh) = (layer.pixels.width() as i64, layer.pixels.height() as i64);
    let mut rng = Rng(seed ^ 0xA17_B157);
    let tip = (size / 5.0).max(1.5);
    for &(px0, py0, _) in points.iter().take(5000) {
        if !(px0.is_finite() && py0.is_finite()) {
            continue;
        }
        let (px0, py0) = (px0.clamp(-1.0e5, 1.0e5), py0.clamp(-1.0e5, 1.0e5));
        for _ in 0..6 {
            let ang = rng.next() * std::f32::consts::TAU;
            let off = rng.next() * radius * 0.8;
            let (sx, sy) = (px0 + ang.cos() * off, py0 + ang.sin() * off);
            let dir = rng.next() * std::f32::consts::TAU;
            let len = radius * (0.5 + rng.next() * 0.6);
            let color = source.get_clamped(sx.round() as i64, sy.round() as i64);
            let steps = (len / (tip * 0.5)).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let (cx, cy) = (sx + dir.cos() * len * t, sy + dir.sin() * len * t);
                let (x0, x1) = (
                    ((cx - tip).floor() as i64).max(0),
                    ((cx + tip).ceil() as i64).min(lw - 1),
                );
                let (y0, y1) = (
                    ((cy - tip).floor() as i64).max(0),
                    ((cy + tip).ceil() as i64).min(lh - 1),
                );
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2))
                            .sqrt();
                        if d >= tip {
                            continue;
                        }
                        let k = (1.0 - d / tip).sqrt() * 0.9 * sel[py as usize * w + px as usize];
                        let p = layer.pixels.get(px, py);
                        layer.pixels.set(
                            px,
                            py,
                            mix(p, Rgba::new(color.r, color.g, color.b, 255), k),
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
