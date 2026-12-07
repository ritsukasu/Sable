//! Times the heavy operations on a 12-megapixel picture.
//! Run with `cargo run --release -p sable-core --example perf`.
use sable_core::prelude::*;
use std::time::Instant;

fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    println!("{name:<28} {:>8.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    r
}

fn main() {
    let (w, h) = (4000, 3000);
    let mut px = Pixmap::new(w, h).unwrap();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            px.set(
                x,
                y,
                Rgba::rgb(
                    (x * 7 % 256) as u8,
                    (y * 3 % 256) as u8,
                    ((x ^ y) % 256) as u8,
                ),
            );
        }
    }
    let mut doc = Document::from_pixmap(px.clone(), "base");
    for i in 0..2 {
        let id = doc.alloc_id();
        doc.add_layer(
            sable_core::layer::Layer::new(id, format!("l{i}"), px.clone()),
            None,
        );
    }
    time("composite 3 layers", || doc.composite().unwrap());
    time("gaussian blur r=10", || {
        Filter::GaussianBlur { radius: 10.0 }.apply(&px, 1)
    });
    time("gaussian blur r=60", || {
        Filter::GaussianBlur { radius: 60.0 }.apply(&px, 1)
    });
    time("motion blur 40px", || {
        Filter::MotionBlur {
            angle: 30.0,
            distance: 40.0,
        }
        .apply(&px, 1)
    });
    time("sharpen", || {
        Filter::Sharpen {
            amount: 1.0,
            radius: 2.0,
        }
        .apply(&px, 1)
    });
    time("median r=3", || Filter::Median { radius: 3 }.apply(&px, 1));
    time("lens blur r=8", || {
        Filter::LensBlur { radius: 8.0 }.apply(&px, 1)
    });
    time("surface blur", || {
        Filter::SurfaceBlur {
            radius: 4.0,
            threshold: 30.0,
        }
        .apply(&px, 1)
    });
    time("oil paint", || {
        Filter::OilPaint {
            radius: 3,
            levels: 20,
        }
        .apply(&px, 1)
    });
    time("crystallize", || {
        Filter::Crystallize { size: 20 }.apply(&px, 1)
    });
    time("twirl", || Filter::Twirl { angle: 120.0 }.apply(&px, 1));
    time("halftone", || Filter::Halftone { size: 8 }.apply(&px, 1));
    time("clouds", || Filter::Clouds { scale: 80.0 }.apply(&px, 1));
    time("high pass", || {
        Filter::HighPass { radius: 4.0 }.apply(&px, 1)
    });
    time("resize half", || px.resized(w / 2, h / 2).unwrap());
    time("rotate 90", || px.rotated_quarter(1));
}
