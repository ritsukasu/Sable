//! Content-aware scale by seam carving (Avidan and Shamir).
//!
//! Shrinking removes the least interesting connected line of pixels, one at a
//! time, so flat areas give way and detailed ones are left alone.

use crate::pixmap::Pixmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeamError {
    /// Seam carving only removes pixels; it cannot enlarge.
    CannotGrow,
    Empty,
}

impl std::fmt::Display for SeamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeamError::CannotGrow => {
                write!(f, "content-aware scale can only make an image smaller")
            }
            SeamError::Empty => write!(f, "the new size must be at least 1 x 1"),
        }
    }
}

impl std::error::Error for SeamError {}

fn luma(p: &Pixmap, x: i64, y: i64) -> f32 {
    let c = p.get_clamped(x, y);
    // Transparent pixels carry no detail, whatever colour is stored in them.
    (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32) * (c.a as f32 / 255.0)
}

/// How much detail is at each pixel: the size of the local gradient.
fn energy(p: &Pixmap) -> Vec<f32> {
    let (w, h) = (p.width() as i64, p.height() as i64);
    let mut e = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = luma(p, x + 1, y) - luma(p, x - 1, y);
            let dy = luma(p, x, y + 1) - luma(p, x, y - 1);
            e.push(dx.abs() + dy.abs());
        }
    }
    e
}

/// The cheapest top-to-bottom path of one pixel per row, as the column of each
/// row. Neighbouring rows differ by at most one column.
pub fn vertical_seam(p: &Pixmap) -> Vec<u32> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let e = energy(p);
    let mut cost = e.clone();
    for y in 1..h {
        for x in 0..w {
            let up = cost[(y - 1) * w + x];
            let l = if x > 0 {
                cost[(y - 1) * w + x - 1]
            } else {
                f32::MAX
            };
            let r = if x + 1 < w {
                cost[(y - 1) * w + x + 1]
            } else {
                f32::MAX
            };
            cost[y * w + x] += up.min(l).min(r);
        }
    }
    let mut x = (0..w)
        .min_by(|a, b| cost[(h - 1) * w + a].total_cmp(&cost[(h - 1) * w + b]))
        .unwrap_or(0);
    let mut seam = vec![0u32; h];
    for y in (0..h).rev() {
        seam[y] = x as u32;
        if y > 0 {
            let mut best = x;
            for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                if cost[(y - 1) * w + nx] < cost[(y - 1) * w + best] {
                    best = nx;
                }
            }
            x = best;
        }
    }
    seam
}

/// The image without the pixels on `seam` (one column per row).
pub fn remove_vertical_seam(p: &Pixmap, seam: &[u32]) -> Pixmap {
    let (w, h) = (p.width(), p.height());
    if w <= 1 || seam.len() != h as usize {
        return p.clone();
    }
    let mut out = Pixmap::new(w - 1, h).expect("a smaller size is always valid");
    for y in 0..h {
        let cut = seam[y as usize].min(w - 1);
        for x in 0..w - 1 {
            let sx = if x >= cut { x + 1 } else { x };
            out.set(
                i64::from(x),
                i64::from(y),
                p.get(i64::from(sx), i64::from(y)),
            );
        }
    }
    out
}

fn transposed(p: &Pixmap) -> Pixmap {
    let mut out = Pixmap::new(p.height(), p.width()).expect("same area is valid");
    for y in 0..p.height() as i64 {
        for x in 0..p.width() as i64 {
            out.set(y, x, p.get(x, y));
        }
    }
    out
}

/// Shrinks to `new_w` x `new_h` by removing seams.
pub fn carve(p: &Pixmap, new_w: u32, new_h: u32) -> Result<Pixmap, SeamError> {
    if new_w == 0 || new_h == 0 {
        return Err(SeamError::Empty);
    }
    if new_w > p.width() || new_h > p.height() {
        return Err(SeamError::CannotGrow);
    }
    let mut cur = p.clone();
    while cur.width() > new_w {
        let seam = vertical_seam(&cur);
        cur = remove_vertical_seam(&cur, &seam);
    }
    if cur.height() > new_h {
        let mut t = transposed(&cur);
        while t.width() > new_h {
            let seam = vertical_seam(&t);
            t = remove_vertical_seam(&t, &seam);
        }
        cur = transposed(&t);
    }
    Ok(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::pixmap::Pixmap;

    fn scene() -> Pixmap {
        let mut p = Pixmap::filled(60, 30, Rgba::WHITE).unwrap();
        for y in 10..20 {
            for x in 25..35 {
                p.set(x, y, Rgba::BLACK);
            }
        }
        p
    }

    fn black(p: &Pixmap) -> usize {
        p.data().chunks_exact(4).filter(|c| c[0] < 64).count()
    }

    #[test]
    fn shrinking_the_width_keeps_the_object_whole() {
        let out = carve(&scene(), 45, 30).unwrap();
        assert_eq!((out.width(), out.height()), (45, 30));
        assert_eq!(black(&out), 100, "the square must survive intact");
    }

    #[test]
    fn shrinking_both_directions_keeps_the_object_whole() {
        let out = carve(&scene(), 48, 22).unwrap();
        assert_eq!((out.width(), out.height()), (48, 22));
        assert_eq!(black(&out), 100);
    }

    #[test]
    fn a_seam_is_connected_from_top_to_bottom() {
        let seam = vertical_seam(&scene());
        assert_eq!(seam.len(), 30);
        for pair in seam.windows(2) {
            assert!(pair[0].abs_diff(pair[1]) <= 1, "{seam:?}");
        }
        // It avoids the square.
        for (y, x) in seam.iter().enumerate() {
            if (10..20).contains(&y) {
                assert!(!(25..35).contains(x), "seam cut the object at row {y}");
            }
        }
    }

    #[test]
    fn same_size_is_a_copy_and_growing_or_emptying_is_refused() {
        let s = scene();
        assert_eq!(carve(&s, 60, 30).unwrap(), s);
        assert_eq!(carve(&s, 61, 30).unwrap_err(), SeamError::CannotGrow);
        assert_eq!(carve(&s, 0, 30).unwrap_err(), SeamError::Empty);
        assert_eq!(carve(&s, 30, 0).unwrap_err(), SeamError::Empty);
    }

    #[test]
    fn a_one_pixel_wide_image_cannot_lose_a_seam_but_does_not_panic() {
        let p = Pixmap::filled(1, 5, Rgba::WHITE).unwrap();
        assert_eq!(vertical_seam(&p), vec![0; 5]);
        assert_eq!(carve(&p, 1, 3).unwrap().height(), 3);
    }

    #[test]
    fn removing_a_seam_drops_exactly_one_pixel_per_row() {
        let s = scene();
        let seam = vertical_seam(&s);
        let out = remove_vertical_seam(&s, &seam);
        assert_eq!((out.width(), out.height()), (59, 30));
    }
}
