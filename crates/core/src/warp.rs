//! Perspective Crop, Warp, Puppet Warp, Perspective Warp and Match Color.
//!
//! Everything here resamples from the untouched source pixels (inverse
//! mapping), so a warp never compounds blur, and every input is validated up
//! front: a bad quad or a NaN becomes an error, not a panic or a blank layer.

use crate::color::Rgba;
use crate::document::{DocError, Document};
use crate::layer::Layer;
use crate::pixmap::Pixmap;
use crate::selection::Mask;
use crate::transform::sample_bilinear;

type Pt = (f32, f32);

const LIMIT: f32 = 1.0e6;

fn invalid(what: &str) -> DocError {
    DocError::Invalid(what.to_string())
}

fn finite(p: Pt) -> bool {
    p.0.is_finite() && p.1.is_finite() && p.0.abs() < LIMIT && p.1.abs() < LIMIT
}

/// The 3x3 projective matrix taking each `from` corner to its `to` corner,
/// row-major with `h[8] == 1`, or `None` when the corners are degenerate.
fn homography(from: [Pt; 4], to: [Pt; 4]) -> Option<[f64; 9]> {
    // Eight equations, eight unknowns, solved by Gaussian elimination.
    let mut m = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = (from[i].0 as f64, from[i].1 as f64);
        let (u, v) = (to[i].0 as f64, to[i].1 as f64);
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for col in 0..8 {
        let pivot = (col..8).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[pivot][col].abs() < 1e-9 {
            return None;
        }
        m.swap(col, pivot);
        let pivot_row = m[col];
        for (r, row) in m.iter_mut().enumerate() {
            if r != col {
                let f = row[col] / pivot_row[col];
                for (c, v) in row.iter_mut().enumerate().skip(col) {
                    *v -= f * pivot_row[c];
                }
            }
        }
    }
    let mut h = [0.0; 9];
    for (i, v) in h.iter_mut().enumerate().take(8) {
        *v = m[i][8] / m[i][i];
    }
    h[8] = 1.0;
    h.iter().all(|v| v.is_finite()).then_some(h)
}

fn project(h: &[f64; 9], x: f32, y: f32) -> Option<Pt> {
    let (x, y) = (x as f64, y as f64);
    let w = h[6] * x + h[7] * y + h[8];
    if w.abs() < 1e-9 {
        return None;
    }
    Some((
        ((h[0] * x + h[1] * y + h[2]) / w) as f32,
        ((h[3] * x + h[4] * y + h[5]) / w) as f32,
    ))
}

fn check_quad(q: &[Pt; 4]) -> Result<(), DocError> {
    if q.iter().all(|&p| finite(p)) {
        Ok(())
    } else {
        Err(invalid("a corner is not a finite position"))
    }
}

/// Resamples the quad `src_quad` of `src` into a `w` x `h` pixmap.
fn straighten(src: &Pixmap, src_quad: [Pt; 4], w: u32, h: u32) -> Result<Pixmap, DocError> {
    let rect = [
        (0.0, 0.0),
        (w as f32, 0.0),
        (w as f32, h as f32),
        (0.0, h as f32),
    ];
    let inv =
        homography(rect, src_quad).ok_or_else(|| invalid("the corners do not form a shape"))?;
    let mut out = Pixmap::new(w, h)?;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if let Some((sx, sy)) = project(&inv, x as f32 + 0.5, y as f32 + 0.5) {
                let p = sample_bilinear(src, sx - 0.5, sy - 0.5);
                if p.a > 0 {
                    out.set(x, y, p);
                }
            }
        }
    }
    Ok(out)
}

fn mask_as_pixmap(m: &Mask) -> Result<Pixmap, DocError> {
    let mut p = Pixmap::new(m.width(), m.height())?;
    for y in 0..m.height() as i64 {
        for x in 0..m.width() as i64 {
            let v = m.get(x, y);
            p.set(x, y, Rgba::new(v, v, v, 255));
        }
    }
    Ok(p)
}

fn pixmap_as_mask(p: &Pixmap) -> Result<Mask, DocError> {
    let mut m = Mask::new(p.width(), p.height(), 0)?;
    for y in 0..p.height() as i64 {
        for x in 0..p.width() as i64 {
            let c = p.get(x, y);
            m.set(x, y, if c.a == 0 { 0 } else { c.r });
        }
    }
    Ok(m)
}

fn map_layers(
    layers: &mut [Layer],
    f: &dyn Fn(&Pixmap) -> Result<Pixmap, DocError>,
) -> Result<(), DocError> {
    for l in layers.iter_mut() {
        if l.kind.has_pixels() {
            l.pixels = f(&l.pixels)?;
        }
        if let Some(m) = &l.mask {
            l.mask = Some(pixmap_as_mask(&f(&mask_as_pixmap(m)?)?)?);
        }
        if let Some(c) = l.children_mut() {
            map_layers(c, f)?;
        }
    }
    Ok(())
}

/// Straightens the quad (top-left, top-right, bottom-right, bottom-left) into
/// a new `width` x `height` canvas, on every layer alike.
pub fn perspective_crop(
    doc: &mut Document,
    quad: [Pt; 4],
    width: u32,
    height: u32,
) -> Result<(), DocError> {
    check_quad(&quad)?;
    Pixmap::new(width, height)?; // refuses zero and absurd sizes before any work
                                 // Do every layer into a copy first, so a failure leaves the document whole.
    let mut layers = doc.layers.clone();
    map_layers(&mut layers, &|p| straighten(p, quad, width, height))?;
    doc.layers = layers;
    doc.width = width;
    doc.height = height;
    doc.selection = None;
    doc.guides.clear();
    Ok(())
}

pub(crate) fn coverage_blend(doc: &Document, original: &Pixmap, warped: Pixmap) -> Pixmap {
    if doc.selection.is_none() {
        return warped;
    }
    let mut out = original.clone();
    for y in 0..warped.height() as i64 {
        for x in 0..warped.width() as i64 {
            let c = doc.coverage(x, y);
            if c >= 1.0 {
                out.set(x, y, warped.get(x, y));
            } else if c > 0.0 {
                let (a, b) = (original.get(x, y), warped.get(x, y));
                let m = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * c).round() as u8;
                out.set(
                    x,
                    y,
                    Rgba::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a)),
                );
            }
        }
    }
    out
}

/// Paints `src` through a triangle mesh: each source triangle lands on its
/// displaced destination triangle.
fn render_mesh(src: &Pixmap, cols: usize, rows: usize, src_pts: &[Pt], dst_pts: &[Pt]) -> Pixmap {
    let (w, h) = (src.width() as i64, src.height() as i64);
    let mut out = Pixmap::new(src.width(), src.height()).expect("same size as a valid source");
    let at = |i: usize, j: usize| j * (cols + 1) + i;
    for j in 0..rows {
        for i in 0..cols {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            for tri in [[a, b, c], [a, c, d]] {
                let (d0, d1, d2) = (dst_pts[tri[0]], dst_pts[tri[1]], dst_pts[tri[2]]);
                let det = (d1.0 - d0.0) * (d2.1 - d0.1) - (d2.0 - d0.0) * (d1.1 - d0.1);
                if det.abs() < 1e-6 {
                    continue;
                }
                let x0 = (d0.0.min(d1.0).min(d2.0).floor() as i64).max(0);
                let x1 = (d0.0.max(d1.0).max(d2.0).ceil() as i64).min(w - 1);
                let y0 = (d0.1.min(d1.1).min(d2.1).floor() as i64).max(0);
                let y1 = (d0.1.max(d1.1).max(d2.1).ceil() as i64).min(h - 1);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let l1 = ((px - d0.0) * (d2.1 - d0.1) - (d2.0 - d0.0) * (py - d0.1)) / det;
                        let l2 = ((d1.0 - d0.0) * (py - d0.1) - (px - d0.0) * (d1.1 - d0.1)) / det;
                        let l0 = 1.0 - l1 - l2;
                        const E: f32 = -1e-4;
                        if l0 < E || l1 < E || l2 < E {
                            continue;
                        }
                        let (s0, s1, s2) = (src_pts[tri[0]], src_pts[tri[1]], src_pts[tri[2]]);
                        let sx = l0 * s0.0 + l1 * s1.0 + l2 * s2.0;
                        let sy = l0 * s0.1 + l1 * s1.1 + l2 * s2.1;
                        let p = sample_bilinear(src, sx - 0.5, sy - 0.5);
                        if p.a > 0 {
                            out.set(x, y, p);
                        }
                    }
                }
            }
        }
    }
    out
}

fn uniform_grid(cols: usize, rows: usize, w: f32, h: f32) -> Vec<Pt> {
    let mut v = Vec::with_capacity((cols + 1) * (rows + 1));
    for j in 0..=rows {
        for i in 0..=cols {
            v.push((w * i as f32 / cols as f32, h * j as f32 / rows as f32));
        }
    }
    v
}

/// Photoshop's Warp: a grid of control points laid over the layer, each given
/// where it now sits. `points` runs row by row, `(cols + 1) * (rows + 1)` long.
pub fn mesh_warp(doc: &mut Document, cols: u32, rows: u32, points: &[Pt]) -> Result<(), DocError> {
    if !(1..=64).contains(&cols) || !(1..=64).contains(&rows) {
        return Err(invalid("the warp grid must be 1 to 64 cells each way"));
    }
    let (cols, rows) = (cols as usize, rows as usize);
    if points.len() != (cols + 1) * (rows + 1) {
        return Err(invalid("the warp grid has the wrong number of points"));
    }
    if !points.iter().all(|&p| finite(p)) {
        return Err(invalid("a warp point is not a finite position"));
    }
    let (w, h) = (doc.width as f32, doc.height as f32);
    let original = doc.active_layer()?.pixels.clone();
    let warped = render_mesh(
        &original,
        cols,
        rows,
        &uniform_grid(cols, rows, w, h),
        points,
    );
    let result = coverage_blend(doc, &original, warped);
    doc.active_layer_mut()?.pixels = result;
    Ok(())
}

/// Puppet Warp: pins say where points of the layer should end up; the rest of
/// the layer follows as a similarity (rotate, scale, shift) fitted to the pins
/// and weighted by nearness, so what is close to a pin moves with it and what
/// is close to a fixed pin stays put.
pub fn puppet_warp(doc: &mut Document, pins: &[(Pt, Pt)]) -> Result<(), DocError> {
    if pins.is_empty() {
        return Err(invalid("a puppet warp needs at least one pin"));
    }
    if pins.len() > 256 || !pins.iter().all(|&(a, b)| finite(a) && finite(b)) {
        return Err(invalid("a pin is not a finite position"));
    }
    let (w, h) = (doc.width as f32, doc.height as f32);
    let cell = 8.0f32;
    let cols = ((w / cell).ceil() as usize).clamp(1, 96);
    let rows = ((h / cell).ceil() as usize).clamp(1, 96);
    let src_pts = uniform_grid(cols, rows, w, h);
    let dst_pts: Vec<Pt> = src_pts.iter().map(|&v| mls_similarity(pins, v)).collect();
    let original = doc.active_layer()?.pixels.clone();
    let warped = render_mesh(&original, cols, rows, &src_pts, &dst_pts);
    let result = coverage_blend(doc, &original, warped);
    doc.active_layer_mut()?.pixels = result;
    Ok(())
}

/// Moving least squares with similarity transforms (Schaefer et al. 2006),
/// written with complex numbers: `f(v) = q* + (v - p*) * S / mu`.
fn mls_similarity(pins: &[(Pt, Pt)], v: Pt) -> Pt {
    let weights: Vec<f64> = pins
        .iter()
        .map(|&(p, _)| {
            let d2 = ((p.0 - v.0) as f64).powi(2) + ((p.1 - v.1) as f64).powi(2);
            1.0 / (d2 + 1e-4)
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let (mut px, mut py, mut qx, mut qy) = (0.0, 0.0, 0.0, 0.0);
    for (&(p, q), &wt) in pins.iter().zip(&weights) {
        px += wt * p.0 as f64;
        py += wt * p.1 as f64;
        qx += wt * q.0 as f64;
        qy += wt * q.1 as f64;
    }
    let (px, py, qx, qy) = (px / total, py / total, qx / total, qy / total);
    let (mut re, mut im, mut mu) = (0.0, 0.0, 0.0);
    for (&(p, q), &wt) in pins.iter().zip(&weights) {
        let (ph_x, ph_y) = (p.0 as f64 - px, p.1 as f64 - py);
        let (qh_x, qh_y) = (q.0 as f64 - qx, q.1 as f64 - qy);
        re += wt * (qh_x * ph_x + qh_y * ph_y);
        im += wt * (qh_y * ph_x - qh_x * ph_y);
        mu += wt * (ph_x * ph_x + ph_y * ph_y);
    }
    let (dx, dy) = (v.0 as f64 - px, v.1 as f64 - py);
    if mu < 1e-9 {
        // One pin, or pins stacked on a point: a pure shift.
        return ((dx + qx) as f32, (dy + qy) as f32);
    }
    let (sr, si) = (re / mu, im / mu);
    (
        (qx + dx * sr - dy * si) as f32,
        (qy + dx * si + dy * sr) as f32,
    )
}

/// Perspective Warp on one plane: the picture inside quad `from` is carried
/// onto quad `to` by a projective transform.
pub fn perspective_warp(doc: &mut Document, from: [Pt; 4], to: [Pt; 4]) -> Result<(), DocError> {
    check_quad(&from)?;
    check_quad(&to)?;
    let inv = homography(to, from).ok_or_else(|| invalid("the corners do not form a shape"))?;
    let original = doc.active_layer()?.pixels.clone();
    let (w, h) = (original.width(), original.height());
    let mut warped = Pixmap::new(w, h)?;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if let Some((sx, sy)) = project(&inv, x as f32 + 0.5, y as f32 + 0.5) {
                let p = sample_bilinear(&original, sx - 0.5, sy - 0.5);
                if p.a > 0 {
                    warped.set(x, y, p);
                }
            }
        }
    }
    let result = coverage_blend(doc, &original, warped);
    doc.active_layer_mut()?.pixels = result;
    Ok(())
}

fn to_ycc(p: Rgba) -> [f32; 3] {
    let (r, g, b) = (p.r as f32, p.g as f32, p.b as f32);
    [
        0.299 * r + 0.587 * g + 0.114 * b,
        128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b,
        128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b,
    ]
}

fn from_ycc(c: [f32; 3], a: u8) -> Rgba {
    let (y, cb, cr) = (c[0], c[1] - 128.0, c[2] - 128.0);
    let q = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    Rgba::new(
        q(y + 1.402 * cr),
        q(y - 0.344_136 * cb - 0.714_136 * cr),
        q(y + 1.772 * cb),
        a,
    )
}

fn stats(pixels: impl Iterator<Item = Rgba>) -> Option<([f32; 3], [f32; 3])> {
    let (mut n, mut sum, mut sq) = (0.0f64, [0.0f64; 3], [0.0f64; 3]);
    for p in pixels.filter(|p| p.a > 0) {
        let c = to_ycc(p);
        n += 1.0;
        for k in 0..3 {
            sum[k] += c[k] as f64;
            sq[k] += (c[k] as f64).powi(2);
        }
    }
    if n < 1.0 {
        return None;
    }
    let mut mean = [0.0; 3];
    let mut sd = [0.0; 3];
    for k in 0..3 {
        mean[k] = (sum[k] / n) as f32;
        sd[k] = ((sq[k] / n - (sum[k] / n).powi(2)).max(0.0)).sqrt() as f32;
    }
    Some((mean, sd))
}

/// Match Color: shifts the layer's colour statistics toward `source`'s.
///
/// Brightness and the two colour axes are matched on their average and their
/// spread. `luminance` (0..=200) scales how much of the brightness match is
/// taken, `intensity` (0..=100) fades the whole effect, and `neutralize`
/// matches against grey instead of the source's average colour, which removes
/// the cast from the picture while keeping the source's colour range.
pub fn match_color(
    doc: &mut Document,
    source: &Pixmap,
    intensity: f32,
    luminance: f32,
    neutralize: bool,
) -> Result<(), DocError> {
    if !(intensity.is_finite() && luminance.is_finite()) {
        return Err(invalid("intensity and luminance must be numbers"));
    }
    let k = intensity.clamp(0.0, 100.0) / 100.0;
    let lum = luminance.clamp(0.0, 200.0) / 100.0;
    let Some((s_mean, s_sd)) = stats(
        source
            .data()
            .chunks_exact(4)
            .map(|c| Rgba::new(c[0], c[1], c[2], c[3])),
    ) else {
        return Err(invalid("the source image is empty"));
    };
    let (w, h) = (doc.width as i64, doc.height as i64);
    let cover: Vec<f32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| doc.coverage(x, y))
        .collect();
    let layer = doc.active_layer_mut()?;
    let weighted = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| cover[(y * w + x) as usize] > 0.0)
        .map(|(x, y)| layer.pixels.get(x, y));
    let Some((d_mean, d_sd)) = stats(weighted) else {
        return Ok(()); // nothing opaque to adjust
    };
    let ratio = |s: f32, d: f32| {
        if d < 1.0 {
            1.0
        } else {
            (s / d).clamp(0.25, 4.0)
        }
    };
    for y in 0..h {
        for x in 0..w {
            let c = cover[(y * w + x) as usize];
            let p = layer.pixels.get(x, y);
            if c <= 0.0 || p.a == 0 {
                continue;
            }
            let v = to_ycc(p);
            let mut out = v;
            for i in 0..3 {
                let target_mean = if i > 0 && neutralize {
                    128.0
                } else {
                    s_mean[i]
                };
                let matched = (v[i] - d_mean[i]) * ratio(s_sd[i], d_sd[i]) + target_mean;
                let amount = if i == 0 { lum.min(1.0) } else { 1.0 };
                out[i] = v[i] + (matched - v[i]) * amount;
            }
            if lum > 1.0 {
                out[0] += (out[0] - v[0]) * (lum - 1.0);
            }
            for i in 0..3 {
                out[i] = v[i] + (out[i] - v[i]) * k * c;
            }
            layer.pixels.set(x, y, from_ycc(out, p.a));
        }
    }
    Ok(())
}
