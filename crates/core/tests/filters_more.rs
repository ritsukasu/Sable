//! Twirl, Ripple, Wave, High Pass, Halftone, Solarize and Clouds.

use sable_core::prelude::*;

fn flat(w: u32, h: u32, c: Rgba) -> Pixmap {
    Pixmap::filled(w, h, c).unwrap()
}

fn gradient() -> Pixmap {
    let mut p = Pixmap::new(48, 32).unwrap();
    for y in 0..32 {
        for x in 0..48 {
            p.set(
                x,
                y,
                Rgba::rgb((x * 5) as u8, (y * 7) as u8, ((x + y) * 3) as u8),
            );
        }
    }
    p
}

#[test]
fn distortions_with_nothing_to_do_return_the_picture_unchanged() {
    let src = gradient();
    for f in [
        Filter::Twirl { angle: 0.0 },
        Filter::Ripple {
            amount: 0.0,
            size: 10.0,
        },
        Filter::Wave {
            amplitude: 0.0,
            wavelength: 30.0,
        },
    ] {
        assert_eq!(f.apply(&src, 1), src, "{}", f.label());
    }
}

#[test]
fn distortions_change_the_picture_but_not_its_size() {
    let src = gradient();
    for f in [
        Filter::Twirl { angle: 120.0 },
        Filter::Ripple {
            amount: 8.0,
            size: 12.0,
        },
        Filter::Wave {
            amplitude: 6.0,
            wavelength: 20.0,
        },
    ] {
        let out = f.apply(&src, 1);
        assert_eq!((out.width(), out.height()), (48, 32));
        assert_ne!(out, src, "{} should move pixels", f.label());
    }
}

#[test]
fn a_twirl_leaves_the_centre_alone_and_keeps_transparent_areas_transparent() {
    let src = Pixmap::new(41, 41).unwrap();
    let out = Filter::Twirl { angle: 200.0 }.apply(&src, 1);
    assert_eq!(out, src);
    let mut dot = Pixmap::new(41, 41).unwrap();
    dot.set(20, 20, Rgba::rgb(255, 0, 0));
    assert_eq!(
        Filter::Twirl { angle: 200.0 }.apply(&dot, 1).get(20, 20),
        Rgba::rgb(255, 0, 0)
    );
}

#[test]
fn solarize_inverts_only_the_bright_half() {
    let out = Filter::Solarize
        .apply(&flat(2, 2, Rgba::rgb(200, 100, 128)), 1)
        .get(0, 0);
    assert_eq!((out.r, out.g), (55, 100));
    assert_eq!(out.a, 255);
}

#[test]
fn high_pass_turns_a_flat_area_mid_grey_and_keeps_edges() {
    let out = Filter::HighPass { radius: 4.0 }.apply(&flat(20, 20, Rgba::rgb(30, 90, 200)), 1);
    let c = out.get(10, 10);
    assert!(
        (c.r as i32 - 128).abs() <= 2
            && (c.g as i32 - 128).abs() <= 2
            && (c.b as i32 - 128).abs() <= 2
    );
    let mut edge = flat(20, 20, Rgba::BLACK);
    for y in 0..20 {
        for x in 10..20 {
            edge.set(x, y, Rgba::WHITE);
        }
    }
    let e = Filter::HighPass { radius: 3.0 }.apply(&edge, 1);
    assert!(e.get(10, 10).r > 150, "bright side of the edge stands out");
    assert!(e.get(9, 10).r < 110, "dark side of the edge stands out");
}

#[test]
fn halftone_turns_grey_into_dots_of_black_on_white() {
    let out = Filter::Halftone { size: 8 }.apply(&flat(48, 48, Rgba::rgb(128, 128, 128)), 1);
    let (mut dark, mut light) = (0, 0);
    for p in out.data().chunks_exact(4) {
        assert!(p[0] == 0 || p[0] == 255, "only black and white");
        if p[0] == 0 {
            dark += 1
        } else {
            light += 1
        }
    }
    assert!(dark > 400 && light > 400, "dark {dark}, light {light}");
}

#[test]
fn clouds_are_repeatable_per_seed_varied_and_opaque() {
    let src = flat(64, 64, Rgba::WHITE);
    let a = Filter::Clouds { scale: 24.0 }.apply(&src, 7);
    assert_eq!(a, Filter::Clouds { scale: 24.0 }.apply(&src, 7));
    assert_ne!(a, Filter::Clouds { scale: 24.0 }.apply(&src, 8));
    let first = a.get(0, 0);
    assert!((0..64).any(|y| (0..64).any(|x| a.get(x, y) != first)));
    assert!(a.data().chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn every_new_filter_survives_hostile_values_and_tiny_images() {
    let big = f32::MAX;
    for f in [
        Filter::Twirl { angle: big },
        Filter::Twirl { angle: f32::NAN },
        Filter::Ripple {
            amount: big,
            size: 0.0,
        },
        Filter::Ripple {
            amount: f32::NAN,
            size: f32::INFINITY,
        },
        Filter::Wave {
            amplitude: big,
            wavelength: 0.0,
        },
        Filter::HighPass { radius: big },
        Filter::Halftone { size: 0 },
        Filter::Halftone { size: u32::MAX },
        Filter::Clouds { scale: 0.0 },
        Filter::Clouds { scale: f32::NAN },
        Filter::Solarize,
    ] {
        for (w, h) in [(1, 1), (3, 2), (17, 9)] {
            let out = f.apply(&gradient().crop(0, 0, w, h).unwrap(), 3);
            assert_eq!((out.width(), out.height()), (w, h), "{:?}", f);
        }
    }
}
