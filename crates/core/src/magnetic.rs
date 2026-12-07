//! The Magnetic Lasso's path finder: the cheapest route between two anchors
//! when crossing a strong edge costs little and crossing flat colour costs a
//! lot, so the line clings to outlines the way Photoshop's does.

use crate::pixmap::Pixmap;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Cells a search may cover; bigger windows are narrowed to fit.
const MAX_CELLS: i64 = 1_500_000;

fn luma(p: &Pixmap, x: i64, y: i64) -> f32 {
    p.get_clamped(x, y).luma()
}

/// The route from `a` to `b` as pixel-centre coordinates, searching only
/// within `search` pixels of the straight line's bounding box.
pub fn trace(pix: &Pixmap, a: (f32, f32), b: (f32, f32), search: u32) -> Vec<(f32, f32)> {
    let (w, h) = (pix.width() as i64, pix.height() as i64);
    let clamp = |v: f32, hi: i64| -> i64 {
        if v.is_finite() {
            (v.floor().clamp(0.0, (hi - 1) as f32)) as i64
        } else {
            0
        }
    };
    let (ax, ay, bx, by) = (clamp(a.0, w), clamp(a.1, h), clamp(b.0, w), clamp(b.1, h));
    let mut margin = search.min(300) as i64;
    let window = |m: i64| {
        (
            (ax.min(bx) - m).max(0),
            (ay.min(by) - m).max(0),
            (ax.max(bx) + m).min(w - 1),
            (ay.max(by) + m).min(h - 1),
        )
    };
    let (mut x0, mut y0, mut x1, mut y1) = window(margin);
    while (x1 - x0 + 1) * (y1 - y0 + 1) > MAX_CELLS && margin > 0 {
        margin /= 2;
        (x0, y0, x1, y1) = window(margin);
    }
    let (ww, wh) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
    let idx = |x: i64, y: i64| (y - y0) as usize * ww + (x - x0) as usize;

    // Sobel edge strength, scaled so the window's strongest edge is 1.
    let mut edge = vec![0.0f32; ww * wh];
    let mut peak = 0.0f32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let l = |dx: i64, dy: i64| luma(pix, x + dx, y + dy);
            let gx = (l(1, -1) + 2.0 * l(1, 0) + l(1, 1)) - (l(-1, -1) + 2.0 * l(-1, 0) + l(-1, 1));
            let gy = (l(-1, 1) + 2.0 * l(0, 1) + l(1, 1)) - (l(-1, -1) + 2.0 * l(0, -1) + l(1, -1));
            let g = (gx * gx + gy * gy).sqrt();
            edge[idx(x, y)] = g;
            peak = peak.max(g);
        }
    }
    if peak > 0.0 {
        for e in &mut edge {
            *e /= peak;
        }
    }

    let n = ww * wh;
    let mut dist = vec![f32::INFINITY; n];
    let mut from = vec![usize::MAX; n];
    // Costs are never negative, so their bit patterns order like the numbers.
    let mut heap = BinaryHeap::new();
    let start = idx(ax, ay);
    let goal = idx(bx, by);
    dist[start] = 0.0;
    heap.push(Reverse((0.0f32.to_bits(), start)));
    while let Some(Reverse((bits, cur))) = heap.pop() {
        let d = f32::from_bits(bits);
        if d > dist[cur] {
            continue;
        }
        if cur == goal {
            break;
        }
        let (cx, cy) = ((cur % ww) as i64 + x0, (cur / ww) as i64 + y0);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (cx + dx, cy + dy);
                if nx < x0 || nx > x1 || ny < y0 || ny > y1 {
                    continue;
                }
                let step = if dx != 0 && dy != 0 {
                    std::f32::consts::SQRT_2
                } else {
                    1.0
                };
                let ni = idx(nx, ny);
                let cost = step * (1.0 + 20.0 * (1.0 - edge[ni]));
                if d + cost < dist[ni] {
                    dist[ni] = d + cost;
                    from[ni] = cur;
                    heap.push(Reverse(((d + cost).to_bits(), ni)));
                }
            }
        }
    }
    let mut path = Vec::new();
    let mut cur = goal;
    while cur != usize::MAX {
        path.push((
            ((cur % ww) as i64 + x0) as f32 + 0.5,
            ((cur / ww) as i64 + y0) as f32 + 0.5,
        ));
        if cur == start {
            break;
        }
        cur = from[cur];
    }
    path.reverse();
    path
}
