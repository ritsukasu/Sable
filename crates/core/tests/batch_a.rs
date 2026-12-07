//! Selection, adjustment and filter additions: Color Range, Select Similar,
//! Grow, Smooth, Shadows/Highlights, Photo Filter, Black & White, Selective
//! Color, Median, Lens Blur, Surface Blur, Smart Sharpen, Lens Correction.

use sable_core::adjust::{Adjustment, ColorRange};
use sable_core::color::Rgba;
use sable_core::filter::Filter;
use sable_core::pixmap::Pixmap;
use sable_core::selection::{Mask, Rect};

const RED: Rgba = Rgba::rgb(220, 20, 20);
const BLUE: Rgba = Rgba::rgb(20, 20, 220);

/// Left half red, right half blue.
fn halves(w: u32, h: u32) -> Pixmap {
    let mut p = Pixmap::filled(w, h, BLUE).unwrap();
    for y in 0..h as i64 {
        for x in 0..(w / 2) as i64 {
            p.set(x, y, RED);
        }
    }
    p
}

#[test]
fn color_range_selects_a_colour_with_a_soft_edge() {
    let mut src = halves(20, 10);
    src.set(5, 5, Rgba::rgb(200, 50, 50)); // a near-red
    let m = Mask::color_range(&src, RED, 60).unwrap();
    assert_eq!(m.get(2, 2), 255, "the exact colour is fully in");
    assert_eq!(m.get(15, 2), 0, "a very different colour is out");
    let near = m.get(5, 5);
    assert!(
        near > 0 && near < 255,
        "a near colour is partly in, got {near}"
    );
}

#[test]
fn color_range_with_zero_fuzziness_takes_only_the_exact_colour() {
    let mut src = halves(8, 8);
    src.set(1, 1, Rgba::rgb(221, 20, 20));
    let m = Mask::color_range(&src, RED, 0).unwrap();
    assert_eq!(m.get(2, 2), 255);
    assert_eq!(m.get(1, 1), 0);
}

#[test]
fn select_similar_finds_the_same_colour_in_separate_places() {
    // Two red blobs with blue between them.
    let mut src = Pixmap::filled(30, 10, BLUE).unwrap();
    for y in 0..10 {
        for x in (0..5).chain(25..30) {
            src.set(x, y, RED);
        }
    }
    let seed = Mask::rect(30, 10, Rect::new(0, 0, 5, 10)).unwrap();
    let m = Mask::similar(&src, &seed, 30).unwrap();
    assert_eq!(m.get(2, 5), 255);
    assert_eq!(m.get(27, 5), 255, "the other blob is picked up too");
    assert_eq!(m.get(15, 5), 0);
}

#[test]
fn grow_spreads_into_touching_pixels_of_a_similar_colour_only() {
    let src = halves(20, 10); // red 0..10, blue 10..20
    let mut m = Mask::rect(20, 10, Rect::new(0, 0, 3, 10)).unwrap();
    m.grow(&src, 30);
    assert_eq!(m.get(9, 5), 255, "grew across the red");
    assert_eq!(m.get(10, 5), 0, "and stopped at the blue");
}

#[test]
fn grow_without_a_selection_does_nothing() {
    let src = halves(8, 8);
    let mut m = Mask::new(8, 8, 0).unwrap();
    m.grow(&src, 255);
    assert!(m.is_empty());
}

#[test]
fn smooth_removes_a_stray_pixel_but_keeps_a_solid_block() {
    let mut m = Mask::rect(24, 24, Rect::new(4, 4, 12, 12)).unwrap();
    m.set(20, 20, 255);
    m.smooth(2);
    assert_eq!(m.get(20, 20), 0, "the speck is gone");
    assert_eq!(m.get(10, 10), 255, "the block stays");
}

#[test]
fn shadows_lift_dark_pixels_and_highlights_pull_down_bright_ones() {
    let dark = Rgba::rgb(20, 20, 20);
    let bright = Rgba::rgb(240, 240, 240);
    let lift = Adjustment::ShadowsHighlights {
        shadows: 60.0,
        highlights: 0.0,
    };
    assert!(lift.apply_pixel(dark).r > dark.r + 20);
    assert!(
        lift.apply_pixel(bright).r >= bright.r - 2,
        "bright is left alone"
    );
    let pull = Adjustment::ShadowsHighlights {
        shadows: 0.0,
        highlights: 60.0,
    };
    assert!(pull.apply_pixel(bright).r < bright.r - 20);
    assert!(pull.apply_pixel(dark).r <= dark.r + 2);
    let none = Adjustment::ShadowsHighlights {
        shadows: 0.0,
        highlights: 0.0,
    };
    assert_eq!(
        none.apply_pixel(Rgba::rgb(90, 120, 150)),
        Rgba::rgb(90, 120, 150)
    );
}

#[test]
fn photo_filter_tints_toward_its_colour_by_density() {
    let warm = Rgba::rgb(255, 150, 0);
    let white = Rgba::rgb(200, 200, 200);
    let none = Adjustment::PhotoFilter {
        color: warm,
        density: 0.0,
    };
    assert_eq!(none.apply_pixel(white), white);
    let half = Adjustment::PhotoFilter {
        color: warm,
        density: 50.0,
    }
    .apply_pixel(white);
    assert!(half.r > half.g && half.g > half.b, "warmer: {half:?}");
    let full = Adjustment::PhotoFilter {
        color: warm,
        density: 100.0,
    }
    .apply_pixel(white);
    assert!(full.b < half.b);
}

#[test]
fn black_and_white_gives_grey_and_the_sliders_steer_each_colour() {
    let neutral = Adjustment::BlackWhite {
        reds: 40.0,
        yellows: 60.0,
        greens: 40.0,
        cyans: 60.0,
        blues: 20.0,
        magentas: 80.0,
    };
    let g = neutral.apply_pixel(RED);
    assert!(g.r == g.g && g.g == g.b, "grey: {g:?}");
    let lighter = Adjustment::BlackWhite {
        reds: 150.0,
        yellows: 60.0,
        greens: 40.0,
        cyans: 60.0,
        blues: 20.0,
        magentas: 80.0,
    };
    let darker = Adjustment::BlackWhite {
        reds: -50.0,
        yellows: 60.0,
        greens: 40.0,
        cyans: 60.0,
        blues: 20.0,
        magentas: 80.0,
    };
    assert!(lighter.apply_pixel(RED).r > darker.apply_pixel(RED).r + 40);
    // The red slider does not touch blue.
    assert_eq!(lighter.apply_pixel(BLUE), darker.apply_pixel(BLUE));
}

#[test]
fn selective_color_changes_only_its_own_range() {
    let adj = Adjustment::SelectiveColor {
        range: ColorRange::Reds,
        cyan: 100.0,
        magenta: 0.0,
        yellow: 0.0,
        black: 0.0,
    };
    let red = Rgba::rgb(230, 20, 20);
    assert!(adj.apply_pixel(red).r < red.r - 40, "cyan drains red");
    let green = Rgba::rgb(20, 200, 20);
    assert_eq!(adj.apply_pixel(green), green, "other hues are untouched");
    let grey = Rgba::rgb(128, 128, 128);
    assert_eq!(adj.apply_pixel(grey), grey, "so is neutral grey");
}

fn speckled() -> Pixmap {
    let mut p = Pixmap::filled(15, 15, Rgba::rgb(100, 100, 100)).unwrap();
    p.set(7, 7, Rgba::rgb(255, 255, 255));
    p
}

#[test]
fn median_removes_salt_but_keeps_a_hard_edge() {
    let out = Filter::Median { radius: 1 }.apply(&speckled(), 0);
    assert_eq!(out.get(7, 7), Rgba::rgb(100, 100, 100));
    let edge = halves(16, 8);
    let m = Filter::Median { radius: 2 }.apply(&edge, 0);
    assert_eq!(m.get(2, 4), RED);
    assert_eq!(m.get(13, 4), BLUE);
    assert_eq!(m.get(7, 4), RED, "the edge did not move");
}

#[test]
fn lens_blur_spreads_a_point_into_a_disc_and_keeps_the_light() {
    let mut p = Pixmap::filled(31, 31, Rgba::BLACK).unwrap();
    p.set(15, 15, Rgba::WHITE);
    let out = Filter::LensBlur { radius: 5.0 }.apply(&p, 0);
    assert!(out.get(15, 15).r < 255 && out.get(15, 15).r > 0);
    assert!(out.get(18, 15).r > 0, "light reached the neighbours");
    assert_eq!(out.get(15, 28).r, 0, "but not far away");
    let sum = |p: &Pixmap| {
        (0..31)
            .flat_map(|y| (0..31).map(move |x| (x, y)))
            .map(|(x, y)| p.get(x, y).r as u32)
            .sum::<u32>()
    };
    let (a, b) = (sum(&p) as i64, sum(&out) as i64);
    assert!((a - b).abs() < 40, "energy roughly kept: {a} vs {b}");
}

#[test]
fn surface_blur_smooths_noise_but_not_a_strong_edge() {
    let mut p = halves(20, 20);
    for y in 0..20 {
        for x in 0..20 {
            if (x + y) % 2 == 0 && x != 9 && x != 10 {
                let c = p.get(x, y);
                p.set(x, y, Rgba::rgb(c.r.saturating_add(6), c.g, c.b));
            }
        }
    }
    let out = Filter::SurfaceBlur {
        radius: 3.0,
        threshold: 40.0,
    }
    .apply(&p, 0);
    let spread_before = (p.get(2, 2).r as i32 - p.get(3, 2).r as i32).abs();
    let spread_after = (out.get(2, 2).r as i32 - out.get(3, 2).r as i32).abs();
    assert!(spread_after < spread_before, "noise is calmer");
    assert!(
        out.get(8, 5).r > 200 && out.get(11, 5).b > 200,
        "the edge is still hard"
    );
    assert!(out.get(8, 5).b < 60, "no blue bled into the red");
}

#[test]
fn smart_sharpen_steepens_an_edge_and_leaves_flat_areas_alone() {
    let edge = Filter::SmartSharpen {
        amount: 1.5,
        radius: 2.0,
        reduce_noise: 0.0,
    };
    let src = halves(20, 8);
    let out = edge.apply(&src, 0);
    assert!(
        out.get(9, 4).r >= src.get(9, 4).r,
        "the light side is not dulled"
    );
    let flat = Pixmap::filled(10, 10, Rgba::rgb(90, 90, 90)).unwrap();
    assert_eq!(edge.apply(&flat, 0).get(5, 5), Rgba::rgb(90, 90, 90));
}

#[test]
fn lens_correction_does_nothing_at_zero_and_moves_the_corners_otherwise() {
    let mut p = Pixmap::filled(40, 40, Rgba::WHITE).unwrap();
    for i in 0..40 {
        p.set(i, 0, Rgba::BLACK);
        p.set(0, i, Rgba::BLACK);
    }
    assert_eq!(Filter::LensCorrection { distortion: 0.0 }.apply(&p, 0), p);
    let out = Filter::LensCorrection { distortion: 40.0 }.apply(&p, 0);
    assert_ne!(out, p);
    assert_eq!(out.width(), 40);
}

#[test]
fn the_new_filters_survive_hostile_numbers() {
    let src = speckled();
    for v in [
        0.0_f32,
        -1.0,
        1.0e-9,
        1.0e6,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        for f in [
            Filter::Median { radius: v as u32 },
            Filter::LensBlur { radius: v },
            Filter::SurfaceBlur {
                radius: v,
                threshold: v,
            },
            Filter::SmartSharpen {
                amount: v,
                radius: v,
                reduce_noise: v,
            },
            Filter::LensCorrection { distortion: v },
        ] {
            let out = f.apply(&src, 1);
            assert_eq!((out.width(), out.height()), (15, 15));
        }
        for a in [
            Adjustment::ShadowsHighlights {
                shadows: v,
                highlights: v,
            },
            Adjustment::PhotoFilter {
                color: RED,
                density: v,
            },
            Adjustment::BlackWhite {
                reds: v,
                yellows: v,
                greens: v,
                cyans: v,
                blues: v,
                magentas: v,
            },
            Adjustment::SelectiveColor {
                range: ColorRange::Blues,
                cyan: v,
                magenta: v,
                yellow: v,
                black: v,
            },
        ] {
            let _ = a.apply_pixel(RED);
        }
    }
}
