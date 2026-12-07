//! Content-aware fill: replace a hole with plausible texture taken from the
//! rest of the image.
//!
//! This is exemplar-based inpainting after Criminisi et al.: the hole is
//! filled from its edge inward, and each step copies the patch from the known
//! part of the image that best matches the pixels already around the gap. The
//! best match is searched by random sampling rather than exhaustively, which
//! keeps a large hole to seconds and, with a fixed seed, deterministic.

use crate::pixmap::Pixmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InpaintError {
    /// The mask is not the same size as the image.
    BadMask,
    /// Every pixel is in the hole, so there is nothing to copy from.
    NothingToSampleFrom,
}

impl std::fmt::Display for InpaintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InpaintError::BadMask => write!(f, "the mask does not match the image"),
            InpaintError::NothingToSampleFrom => {
                write!(
                    f,
                    "the whole image is selected, so there is nothing to sample"
                )
            }
        }
    }
}

impl std::error::Error for InpaintError {}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u32) -> u32 {
        (self.next() % u64::from(n.max(1))) as u32
    }
}

const TRIES: u32 = 1800;

/// Fills the pixels where `hole` is true.
///
/// `radius` is the patch half-size (a patch is `2 * radius + 1` square),
/// clamped to 1..=12. Pixels outside the hole are never changed.
pub fn inpaint(
    src: &Pixmap,
    hole: &[bool],
    radius: u32,
    seed: u64,
) -> Result<Pixmap, InpaintError> {
    let (w, h) = (src.width() as i64, src.height() as i64);
    if hole.len() != (w * h) as usize {
        return Err(InpaintError::BadMask);
    }
    let unknown_total = hole.iter().filter(|b| **b).count();
    if unknown_total == 0 {
        return Ok(src.clone());
    }
    if unknown_total == hole.len() {
        return Err(InpaintError::NothingToSampleFrom);
    }
    let r = i64::from(radius.clamp(1, 12));
    let idx = |x: i64, y: i64| (y * w + x) as usize;

    // Prefix sums of the original hole, so "does this patch touch the hole?"
    // is four lookups.
    let stride = (w + 1) as usize;
    let mut sat = vec![0u32; stride * (h + 1) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = u32::from(hole[idx(x, y)]);
            sat[(y as usize + 1) * stride + x as usize + 1] = v
                + sat[y as usize * stride + x as usize + 1]
                + sat[(y as usize + 1) * stride + x as usize]
                - sat[y as usize * stride + x as usize];
        }
    }
    let hole_in = |x0: i64, y0: i64, x1: i64, y1: i64| -> u32 {
        // Inclusive box.
        let (a, b, c, d) = (x0 as usize, y0 as usize, x1 as usize + 1, y1 as usize + 1);
        sat[d * stride + c] + sat[b * stride + a] - sat[b * stride + c] - sat[d * stride + a]
    };

    let mut out = src.clone();
    let mut known: Vec<bool> = hole.iter().map(|b| !b).collect();
    let mut conf: Vec<f32> = known.iter().map(|k| if *k { 1.0 } else { 0.0 }).collect();
    let mut unknown = unknown_total;
    let mut rng = Rng(seed ^ 0xA5A5_5A5A_1234_5678);

    // How far from a target the local half of the search looks.
    let (mut bx0, mut by0, mut bx1, mut by1) = (w, h, -1i64, -1i64);
    for y in 0..h {
        for x in 0..w {
            if hole[idx(x, y)] {
                bx0 = bx0.min(x);
                by0 = by0.min(y);
                bx1 = bx1.max(x);
                by1 = by1.max(y);
            }
        }
    }
    let local = ((bx1 - bx0).max(by1 - by0) + 1 + 4 * r).max(8);

    while unknown > 0 {
        // The edge of the hole, scored by how much of the patch around each
        // edge pixel is already known.
        let mut edge: Vec<(f32, i64, i64)> = Vec::new();
        for y in by0..=by1 {
            for x in bx0..=bx1 {
                if known[idx(x, y)] {
                    continue;
                }
                let touches = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= 0 && ny >= 0 && nx < w && ny < h && known[idx(nx, ny)]
                });
                if !touches {
                    continue;
                }
                let mut sum = 0.0;
                for py in (y - r).max(0)..=(y + r).min(h - 1) {
                    for px in (x - r).max(0)..=(x + r).min(w - 1) {
                        sum += conf[idx(px, py)];
                    }
                }
                edge.push((sum, x, y));
            }
        }
        if edge.is_empty() {
            break;
        }
        edge.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));

        // Several patches per round, as long as they do not overlap.
        let mut blocked = vec![false; (w * h) as usize];
        let mut chosen: Vec<(i64, i64)> = Vec::new();
        for &(_, x, y) in &edge {
            if blocked[idx(x, y)] {
                continue;
            }
            chosen.push((x, y));
            for by in (y - r).max(0)..=(y + r).min(h - 1) {
                for bx in (x - r).max(0)..=(x + r).min(w - 1) {
                    blocked[idx(bx, by)] = true;
                }
            }
        }

        for (x, y) in chosen {
            let (tx0, ty0) = ((x - r).max(0), (y - r).max(0));
            let (tx1, ty1) = ((x + r).min(w - 1), (y + r).min(h - 1));

            // Best matching fully-known patch centre.
            let mut best: Option<(u64, i64, i64)> = None;
            for t in 0..TRIES {
                let (cx, cy) = if t % 5 < 3 {
                    (
                        x + i64::from(rng.below(2 * local as u32 + 1)) - local,
                        y + i64::from(rng.below(2 * local as u32 + 1)) - local,
                    )
                } else {
                    (
                        i64::from(rng.below(w as u32)),
                        i64::from(rng.below(h as u32)),
                    )
                };
                if cx - r < 0 || cy - r < 0 || cx + r >= w || cy + r >= h {
                    continue;
                }
                if hole_in(cx - r, cy - r, cx + r, cy + r) != 0 {
                    continue;
                }
                let mut cost = 0u64;
                'patch: for py in ty0..=ty1 {
                    for px in tx0..=tx1 {
                        if !known[idx(px, py)] {
                            continue;
                        }
                        let a = out.get(px, py);
                        let b = out.get(cx + (px - x), cy + (py - y));
                        for (p, q) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                            let d = i64::from(p) - i64::from(q);
                            cost += (d * d) as u64;
                        }
                        if best.is_some_and(|(bc, _, _)| cost >= bc) {
                            break 'patch;
                        }
                    }
                }
                if best.is_none_or(|(bc, _, _)| cost < bc) {
                    best = Some((cost, cx, cy));
                    if cost == 0 {
                        break;
                    }
                }
            }

            // Confidence of what is about to be filled.
            let mut known_n = 0.0f32;
            let mut conf_sum = 0.0f32;
            let (mut sr, mut sg, mut sb, mut sa) = (0u32, 0u32, 0u32, 0u32);
            let mut n = 0u32;
            for py in ty0..=ty1 {
                for px in tx0..=tx1 {
                    if known[idx(px, py)] {
                        known_n += 1.0;
                        conf_sum += conf[idx(px, py)];
                        let c = out.get(px, py);
                        sr += u32::from(c.r);
                        sg += u32::from(c.g);
                        sb += u32::from(c.b);
                        sa += u32::from(c.a);
                        n += 1;
                    }
                }
            }
            let patch_conf = if known_n > 0.0 {
                conf_sum / known_n
            } else {
                0.0
            };
            let mean = (n > 0).then(|| {
                crate::color::Rgba::new(
                    (sr / n) as u8,
                    (sg / n) as u8,
                    (sb / n) as u8,
                    (sa / n) as u8,
                )
            });

            for py in ty0..=ty1 {
                for px in tx0..=tx1 {
                    if known[idx(px, py)] {
                        continue;
                    }
                    let c = match best {
                        Some((_, cx, cy)) => out.get(cx + (px - x), cy + (py - y)),
                        // No patch fits (a tiny image, or a hole that fills
                        // most of it): carry on with the local average.
                        None => mean.unwrap_or(crate::color::Rgba::TRANSPARENT),
                    };
                    out.set(px, py, c);
                    known[idx(px, py)] = true;
                    conf[idx(px, py)] = patch_conf;
                    unknown -= 1;
                }
            }
        }

        // Shrink the working box to what is still unknown.
        let (mut nx0, mut ny0, mut nx1, mut ny1) = (w, h, -1i64, -1i64);
        for y in by0..=by1 {
            for x in bx0..=bx1 {
                if !known[idx(x, y)] {
                    nx0 = nx0.min(x);
                    ny0 = ny0.min(y);
                    nx1 = nx1.max(x);
                    ny1 = ny1.max(y);
                }
            }
        }
        if nx1 < 0 {
            break;
        }
        (bx0, by0, bx1, by1) = (nx0, ny0, nx1, ny1);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::pixmap::Pixmap;

    fn hole_rect(w: u32, h: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> Vec<bool> {
        let mut m = vec![false; (w * h) as usize];
        for y in y0..y1 {
            for x in x0..x1 {
                m[(y * w + x) as usize] = true;
            }
        }
        m
    }

    fn stripes(w: u32, h: u32) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        for y in 0..h {
            for x in 0..w {
                let c = match (x / 4) % 3 {
                    0 => Rgba::rgb(220, 30, 30),
                    1 => Rgba::rgb(30, 200, 60),
                    _ => Rgba::rgb(30, 60, 220),
                };
                p.set(x as i64, y as i64, c);
            }
        }
        p
    }

    #[test]
    fn a_hole_in_a_flat_colour_becomes_that_colour() {
        let src = Pixmap::filled(32, 32, Rgba::rgb(40, 90, 160)).unwrap();
        let mut dirty = src.clone();
        for y in 10..20 {
            for x in 10..20 {
                dirty.set(x, y, Rgba::BLACK);
            }
        }
        let hole = hole_rect(32, 32, 10, 10, 20, 20);
        let out = inpaint(&dirty, &hole, 4, 1).unwrap();
        assert_eq!(out, src);
    }

    #[test]
    fn a_hole_in_a_repeating_pattern_is_filled_with_the_pattern() {
        let src = stripes(72, 48);
        let mut dirty = src.clone();
        for y in 14..34 {
            for x in 28..44 {
                dirty.set(x, y, Rgba::BLACK);
            }
        }
        let hole = hole_rect(72, 48, 28, 14, 44, 34);
        let out = inpaint(&dirty, &hole, 4, 7).unwrap();
        assert_eq!(
            out, src,
            "periodic structure should continue through the hole"
        );
    }

    #[test]
    fn pixels_outside_the_hole_are_never_touched() {
        let src = stripes(48, 32);
        let hole = hole_rect(48, 32, 10, 8, 22, 20);
        let out = inpaint(&src, &hole, 3, 3).unwrap();
        for y in 0..32 {
            for x in 0..48 {
                if !hole[(y * 48 + x) as usize] {
                    assert_eq!(out.get(x as i64, y as i64), src.get(x as i64, y as i64));
                }
            }
        }
    }

    #[test]
    fn a_hole_on_the_image_edge_is_filled() {
        let src = Pixmap::filled(24, 24, Rgba::rgb(5, 150, 5)).unwrap();
        let mut dirty = src.clone();
        for y in 0..8 {
            for x in 0..8 {
                dirty.set(x, y, Rgba::WHITE);
            }
        }
        let out = inpaint(&dirty, &hole_rect(24, 24, 0, 0, 8, 8), 3, 1).unwrap();
        assert_eq!(out, src);
    }

    #[test]
    fn it_is_deterministic() {
        let src = stripes(40, 40);
        let hole = hole_rect(40, 40, 12, 12, 26, 26);
        assert_eq!(
            inpaint(&src, &hole, 4, 9).unwrap(),
            inpaint(&src, &hole, 4, 9).unwrap()
        );
    }

    #[test]
    fn an_empty_hole_changes_nothing_and_a_total_hole_is_an_error() {
        let src = stripes(16, 16);
        assert_eq!(inpaint(&src, &vec![false; 256], 3, 1).unwrap(), src);
        assert_eq!(
            inpaint(&src, &vec![true; 256], 3, 1).unwrap_err(),
            InpaintError::NothingToSampleFrom
        );
    }

    #[test]
    fn mismatched_mask_and_tiny_images_do_not_panic() {
        let src = Pixmap::filled(1, 1, Rgba::WHITE).unwrap();
        assert!(inpaint(&src, &[true], 4, 1).is_err());
        assert!(inpaint(&src, &[], 4, 1).is_err());
        let two = Pixmap::filled(2, 1, Rgba::WHITE).unwrap();
        let out = inpaint(&two, &[true, false], 9, 1).unwrap();
        assert_eq!(out.get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn a_big_hole_finishes_quickly_and_leaves_no_hole_behind() {
        let src = stripes(160, 120);
        let hole = hole_rect(160, 120, 30, 20, 130, 100);
        let t = std::time::Instant::now();
        let out = inpaint(&src, &hole, 4, 2).unwrap();
        assert!(t.elapsed().as_secs() < 20, "too slow: {:?}", t.elapsed());
        // Nothing is left transparent or untouched-black.
        assert!(out.data().chunks_exact(4).all(|c| c[3] == 255));
    }
}
