//! Built-in sample pictures, drawn in code so the project ships no
//! third-party photographs and every sample is free to use. Each one is a
//! layered document, so the layer, mask and filter tools have something real
//! to work on.

use crate::color::Rgba;
use crate::document::Document;
use crate::layer::Layer;
use crate::pixmap::Pixmap;

/// Names shown in File > Open Sample.
pub const SAMPLE_NAMES: [&str; 5] = [
    "Sunset Lake",
    "Mountain Range",
    "City at Night",
    "Bokeh Lights",
    "Still Life",
];

const W: u32 = 960;
const H: u32 = 640;

/// Builds the named sample, or `None` for an unknown name.
pub fn sample(name: &str) -> Option<Document> {
    match name {
        "Sunset Lake" => Some(sunset_lake()),
        "Mountain Range" => Some(mountains()),
        "City at Night" => Some(city()),
        "Bokeh Lights" => Some(bokeh()),
        "Still Life" => Some(still_life()),
        _ => None,
    }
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

/// Smooth value noise in 0..1.
fn noise(x: f32, y: f32, seed: u64) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i64, dy: i64| hash(xi as i64 + dx, yi as i64 + dy, seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    top + (bottom - top) * sy
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn px(c: [f32; 3], a: f32) -> Rgba {
    Rgba::new(
        c[0].clamp(0.0, 255.0) as u8,
        c[1].clamp(0.0, 255.0) as u8,
        c[2].clamp(0.0, 255.0) as u8,
        (a.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn paint(f: impl Fn(f32, f32) -> Rgba) -> Pixmap {
    let mut p = Pixmap::new(W, H).expect("sample size is valid");
    for y in 0..H {
        for x in 0..W {
            p.set(x as i64, y as i64, f(x as f32, y as f32));
        }
    }
    p
}

fn document(layers: Vec<(&str, Pixmap)>) -> Document {
    let mut it = layers.into_iter();
    let (name, first) = it.next().expect("at least one layer");
    let mut doc = Document::from_pixmap(first, name);
    for (name, pixels) in it {
        let id = doc.alloc_id();
        doc.add_layer(Layer::new(id, name, pixels), None);
    }
    doc
}

fn sunset_lake() -> Document {
    let horizon = H as f32 * 0.55;
    let sky = paint(|x, y| {
        let t = y / horizon;
        let c = lerp([32.0, 36.0, 96.0], [255.0, 140.0, 70.0], t.powf(1.6));
        let clouds = noise(x / 90.0, y / 22.0, 3) * (1.0 - t) * 0.5;
        px(lerp(c, [255.0, 200.0, 170.0], clouds), 1.0)
    });
    let sun = paint(|x, y| {
        let (dx, dy) = (x - W as f32 * 0.5, y - horizon * 0.92);
        let d = (dx * dx + dy * dy).sqrt();
        let core = (1.0 - (d - 46.0) / 3.0).clamp(0.0, 1.0);
        let glow = (1.0 - d / 330.0).clamp(0.0, 1.0).powi(3);
        if y > horizon {
            px([0.0; 3], 0.0)
        } else {
            px([255.0, 236.0, 170.0], (core + glow * 0.8).min(1.0))
        }
    });
    let water = paint(|x, y| {
        if y < horizon {
            return px([0.0; 3], 0.0);
        }
        let t = (y - horizon) / (H as f32 - horizon);
        let ripple = noise(x / (30.0 + t * 90.0), y / 3.0, 9);
        let base = lerp([210.0, 110.0, 80.0], [20.0, 28.0, 70.0], t.powf(0.6));
        let glint = (1.0 - ((x - W as f32 * 0.5).abs() / (30.0 + t * 160.0))).clamp(0.0, 1.0)
            * ripple
            * (1.0 - t);
        px(lerp(base, [255.0, 220.0, 150.0], glint), 1.0)
    });
    document(vec![("Sky", sky), ("Sun", sun), ("Water", water)])
}

fn ridge(seed: u64, base: f32, amp: f32, scale: f32, colour: [f32; 3], haze: [f32; 3]) -> Pixmap {
    paint(|x, y| {
        let top =
            base - amp * (noise(x / scale, 0.5, seed) + 0.5 * noise(x / (scale / 3.0), 1.5, seed));
        if y < top {
            px([0.0; 3], 0.0)
        } else {
            let t = ((y - top) / 260.0).min(1.0);
            let grain = hash(x as i64, y as i64, seed) * 10.0;
            let c = lerp(colour, haze, t);
            px([c[0] + grain, c[1] + grain, c[2] + grain], 1.0)
        }
    })
}

fn mountains() -> Document {
    let sky = paint(|_, y| {
        px(
            lerp(
                [120.0, 170.0, 225.0],
                [235.0, 240.0, 245.0],
                y / H as f32 * 1.4,
            ),
            1.0,
        )
    });
    let far = ridge(
        1,
        330.0,
        170.0,
        150.0,
        [110.0, 130.0, 170.0],
        [200.0, 210.0, 225.0],
    );
    let mid = ridge(
        2,
        430.0,
        150.0,
        110.0,
        [70.0, 96.0, 120.0],
        [150.0, 170.0, 190.0],
    );
    let near = ridge(
        3,
        540.0,
        120.0,
        70.0,
        [28.0, 52.0, 48.0],
        [60.0, 86.0, 80.0],
    );
    document(vec![
        ("Sky", sky),
        ("Far ridge", far),
        ("Mid ridge", mid),
        ("Forest", near),
    ])
}

fn city() -> Document {
    let sky = paint(|x, y| {
        let t = y / H as f32;
        let star = if hash(x as i64, y as i64, 5) > 0.9985 && t < 0.5 {
            1.0
        } else {
            0.0
        };
        px(
            lerp(
                lerp([6.0, 8.0, 30.0], [70.0, 40.0, 90.0], t * 1.3),
                [255.0; 3],
                star,
            ),
            1.0,
        )
    });
    let towers = paint(|x, y| {
        let col = (x / 48.0).floor() as i64;
        let height = 120.0 + hash(col, 0, 7) * 300.0;
        let top = H as f32 - height;
        if y < top || (x % 48.0) > 42.0 {
            return px([0.0; 3], 0.0);
        }
        let (wx, wy) = (
            (x % 48.0 / 7.0).floor() as i64,
            ((y - top) / 14.0).floor() as i64,
        );
        let lit = hash(col * 31 + wx, wy, 11) > 0.55 && (x % 7.0) < 4.0 && ((y - top) % 14.0) < 8.0;
        if lit {
            px([255.0, 214.0, 120.0], 1.0)
        } else {
            px([14.0 + hash(col, 1, 2) * 10.0, 14.0, 34.0], 1.0)
        }
    });
    let glow = paint(|_, y| {
        let t = ((y - H as f32 * 0.6) / (H as f32 * 0.4)).clamp(0.0, 1.0);
        px([255.0, 120.0, 90.0], t * 0.35)
    });
    document(vec![
        ("Night sky", sky),
        ("Buildings", towers),
        ("Street glow", glow),
    ])
}

fn bokeh() -> Document {
    let bg = paint(|x, y| {
        px(
            lerp(
                [20.0, 10.0, 50.0],
                [200.0, 60.0, 120.0],
                (x / W as f32 + y / H as f32) / 2.0,
            ),
            1.0,
        )
    });
    let discs: Vec<(f32, f32, f32, [f32; 3])> = (0..46)
        .map(|i| {
            let h = |k| hash(i, k, 21);
            (
                h(1) * W as f32,
                h(2) * H as f32,
                24.0 + h(3) * 70.0,
                lerp([255.0, 190.0, 80.0], [90.0, 200.0, 255.0], h(4)),
            )
        })
        .collect();
    let lights = paint(|x, y| {
        let mut acc = 0.0_f32;
        let mut col = [0.0_f32; 3];
        for (cx, cy, r, c) in &discs {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let a = (1.0 - (d - r * 0.9) / 3.0).clamp(0.0, 1.0)
                * (0.25 + 0.35 * (d / r).clamp(0.0, 1.0));
            if a > 0.0 {
                col = [col[0] + c[0] * a, col[1] + c[1] * a, col[2] + c[2] * a];
                acc += a;
            }
        }
        if acc == 0.0 {
            px([0.0; 3], 0.0)
        } else {
            px([col[0] / acc, col[1] / acc, col[2] / acc], acc.min(0.9))
        }
    });
    document(vec![("Backdrop", bg), ("Lights", lights)])
}

fn still_life() -> Document {
    let table_y = H as f32 * 0.62;
    let backdrop = paint(|x, y| {
        if y < table_y {
            let v = 1.0 - ((x - W as f32 / 2.0).abs() / W as f32) * 0.5;
            px([226.0 * v, 218.0 * v, 204.0 * v], 1.0)
        } else {
            let grain = noise(x / 160.0, y / 5.0, 4) * 22.0;
            px([150.0 - grain, 100.0 - grain, 62.0 - grain * 0.6], 1.0)
        }
    });
    let sphere = |cx: f32, cy: f32, r: f32, c: [f32; 3]| {
        paint(move |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let d2 = dx * dx + dy * dy;
            if d2 > r * r {
                return px([0.0; 3], 0.0);
            }
            let nz = (1.0 - d2 / (r * r)).sqrt();
            let light = ((-dx * 0.5 - dy * 0.6) / r + nz * 0.7).clamp(0.0, 1.0);
            let spec = ((light - 0.82) * 6.0).clamp(0.0, 1.0);
            let shaded = lerp([c[0] * 0.25, c[1] * 0.25, c[2] * 0.25], c, light);
            px(lerp(shaded, [255.0; 3], spec * 0.7), 1.0)
        })
    };
    let shadow = paint(|x, y| {
        let mut a = 0.0_f32;
        for (cx, r) in [(300.0_f32, 120.0_f32), (520.0, 90.0), (690.0, 70.0)] {
            let d = (((x - cx - 40.0) / (r * 1.5)).powi(2)
                + ((y - table_y - 40.0) / (r * 0.28)).powi(2))
            .sqrt();
            a = a.max((1.0 - d).clamp(0.0, 1.0) * 0.5);
        }
        px([20.0, 10.0, 5.0], a)
    });
    document(vec![
        ("Backdrop", backdrop),
        ("Shadows", shadow),
        (
            "Apple",
            sphere(300.0, table_y - 40.0, 120.0, [200.0, 36.0, 34.0]),
        ),
        (
            "Orange",
            sphere(520.0, table_y - 20.0, 90.0, [240.0, 140.0, 30.0]),
        ),
        (
            "Plum",
            sphere(690.0, table_y - 5.0, 70.0, [96.0, 40.0, 130.0]),
        ),
    ])
}
