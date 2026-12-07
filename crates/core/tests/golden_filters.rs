//! Pins the exact output of the slow filters, so speeding them up cannot
//! quietly change what they produce.

use sable_core::prelude::*;

fn picture() -> Pixmap {
    let mut p = Pixmap::new(97, 61).unwrap();
    for y in 0..61i64 {
        for x in 0..97i64 {
            let a = if (x * y) % 11 == 0 { 120 } else { 255 };
            p.set(
                x,
                y,
                Rgba::new(
                    (x * 5 % 256) as u8,
                    (y * 9 % 256) as u8,
                    ((x * y) % 256) as u8,
                    a,
                ),
            );
        }
    }
    p
}

fn digest(p: &Pixmap) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in p.data() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

#[test]
fn slow_filters_keep_producing_the_same_pixels() {
    let src = picture();
    let cases: Vec<(&str, Filter)> = vec![
        ("gaussian", Filter::GaussianBlur { radius: 7.0 }),
        (
            "motion",
            Filter::MotionBlur {
                angle: 33.0,
                distance: 15.0,
            },
        ),
        ("median", Filter::Median { radius: 2 }),
        ("lens", Filter::LensBlur { radius: 4.0 }),
        (
            "surface",
            Filter::SurfaceBlur {
                radius: 3.0,
                threshold: 40.0,
            },
        ),
        (
            "oil",
            Filter::OilPaint {
                radius: 2,
                levels: 12,
            },
        ),
        (
            "sharpen",
            Filter::Sharpen {
                amount: 1.2,
                radius: 2.0,
            },
        ),
    ];
    for (name, f) in cases {
        let want = match name {
            "gaussian" => 0xd764ee009fbd6a1eu64,
            "motion" => 0x57633446a2c35b2eu64,
            "median" => 0x18e9716d3eb61f45u64,
            "lens" => 0x1ee1c13220123e4cu64,
            "surface" => 0xe9c898276fb2d43au64,
            "oil" => 0x1e6571e4276c6142u64,
            "sharpen" => 0x0933c6529c9abd12u64,
            _ => unreachable!(),
        };
        assert_eq!(digest(&f.apply(&src, 5)), want, "{name} changed");
    }
}

#[test]
fn threading_never_changes_a_result() {
    // Large enough that the threaded path really runs.
    let mut big = Pixmap::new(320, 240).unwrap();
    for y in 0..240i64 {
        for x in 0..320i64 {
            big.set(
                x,
                y,
                Rgba::new(
                    (x * 3 % 256) as u8,
                    (y * 5 % 256) as u8,
                    ((x ^ y) % 256) as u8,
                    if (x + y) % 17 == 0 { 90 } else { 255 },
                ),
            );
        }
    }
    let filters = [
        Filter::GaussianBlur { radius: 9.0 },
        Filter::MotionBlur {
            angle: 20.0,
            distance: 12.0,
        },
        Filter::Median { radius: 2 },
        Filter::LensBlur { radius: 3.0 },
        Filter::SurfaceBlur {
            radius: 3.0,
            threshold: 30.0,
        },
        Filter::OilPaint {
            radius: 2,
            levels: 10,
        },
        Filter::Sharpen {
            amount: 1.0,
            radius: 2.0,
        },
    ];
    for f in filters {
        sable_core::parallel::force_serial(true);
        let serial = f.apply(&big, 3);
        sable_core::parallel::force_serial(false);
        let threaded = f.apply(&big, 3);
        assert_eq!(serial, threaded, "{} differs when threaded", f.label());
    }
}
