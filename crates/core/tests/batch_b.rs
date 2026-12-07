//! Red Eye, Magic Eraser, Background Eraser, Pattern Stamp, Mixer Brush and
//! the Art History Brush.

use sable_core::color::Rgba;
use sable_core::command::Command;
use sable_core::document::Document;
use sable_core::paint::Brush;
use sable_core::pixmap::Pixmap;
use sable_core::selection::{Rect, SelectionOp};

fn brush(size: f32) -> Brush {
    Brush {
        size,
        hardness: 1.0,
        opacity: 1.0,
        flow: 1.0,
        ..Brush::default()
    }
}

fn doc(color: Rgba) -> Document {
    Document::new(40, 30, Some(color)).unwrap()
}

#[test]
fn red_eye_darkens_the_red_in_the_spot_and_leaves_the_rest() {
    let mut d = doc(Rgba::rgb(230, 190, 170)); // skin
    for y in 12..18 {
        for x in 18..24 {
            d.active_layer_mut()
                .unwrap()
                .pixels
                .set(x, y, Rgba::rgb(220, 30, 30));
        }
    }
    Command::RedEye {
        x: 21.0,
        y: 15.0,
        radius: 8.0,
        darken: 70.0,
    }
    .apply(&mut d)
    .unwrap();
    let eye = d.composite().unwrap().get(21, 15);
    assert!(eye.r < 120, "the red is gone, got {eye:?}");
    assert!(
        (eye.r as i32 - eye.g as i32).abs() < 60,
        "and it is no longer red: {eye:?}"
    );
    assert_eq!(
        d.composite().unwrap().get(2, 2),
        Rgba::rgb(230, 190, 170),
        "skin untouched"
    );
}

#[test]
fn red_eye_leaves_non_red_pixels_inside_the_circle_alone() {
    let mut d = doc(Rgba::rgb(40, 120, 200));
    Command::RedEye {
        x: 20.0,
        y: 15.0,
        radius: 20.0,
        darken: 100.0,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.composite().unwrap().get(20, 15), Rgba::rgb(40, 120, 200));
}

fn two_tone() -> Document {
    // Left half red, right half blue.
    let mut d = doc(Rgba::rgb(20, 20, 220));
    for y in 0..30 {
        for x in 0..20 {
            d.active_layer_mut()
                .unwrap()
                .pixels
                .set(x, y, Rgba::rgb(220, 20, 20));
        }
    }
    d
}

#[test]
fn magic_eraser_clears_the_clicked_colour_only() {
    let mut d = two_tone();
    Command::MagicEraser {
        x: 5,
        y: 5,
        tolerance: 30,
        contiguous: true,
    }
    .apply(&mut d)
    .unwrap();
    let l = &d.layers[0].pixels;
    assert_eq!(l.get(5, 5).a, 0, "the red is gone");
    assert_eq!(l.get(30, 5).a, 255, "the blue stays");
}

#[test]
fn magic_eraser_respects_the_selection() {
    let mut d = two_tone();
    Command::SelectRect {
        rect: Rect::new(0, 0, 10, 30),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    Command::MagicEraser {
        x: 5,
        y: 5,
        tolerance: 30,
        contiguous: true,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels.get(5, 5).a, 0);
    assert_eq!(
        d.layers[0].pixels.get(15, 5).a,
        255,
        "outside the selection is safe"
    );
}

#[test]
fn background_eraser_removes_the_colour_under_its_centre_and_spares_others() {
    let mut d = two_tone();
    // Start inside red, sweep right across the red/blue boundary.
    Command::BackgroundErase {
        points: vec![(10.0, 15.0, 1.0), (30.0, 15.0, 1.0)],
        brush: brush(14.0),
        tolerance: 40,
    }
    .apply(&mut d)
    .unwrap();
    let l = &d.layers[0].pixels;
    assert_eq!(l.get(12, 15).a, 0, "red under the brush is erased");
    assert_eq!(
        l.get(28, 15).a,
        255,
        "blue is not the sampled colour, so it survives"
    );
}

#[test]
fn pattern_stamp_paints_the_tile_not_a_flat_colour() {
    let mut tile = Pixmap::filled(4, 4, Rgba::rgb(255, 255, 255)).unwrap();
    for i in 0..4 {
        tile.set(i, i, Rgba::rgb(0, 0, 0)); // a diagonal
    }
    let mut d = doc(Rgba::rgb(128, 128, 128));
    Command::PatternStamp {
        points: vec![(10.0, 15.0, 1.0), (25.0, 15.0, 1.0)],
        brush: brush(12.0),
        pattern: tile,
        seed: 1,
    }
    .apply(&mut d)
    .unwrap();
    let c = d.composite().unwrap();
    let vals: std::collections::HashSet<u8> = (8..28)
        .flat_map(|x| (12..18).map(move |y| (x, y)))
        .map(|(x, y)| c.get(x, y).r)
        .collect();
    assert!(
        vals.contains(&0) && vals.contains(&255),
        "both tile colours appear: {vals:?}"
    );
    assert_eq!(c.get(1, 1).r, 128, "away from the stroke is untouched");
    // The tile is anchored to the document, so the same spot gets the same colour
    // whichever way the stroke arrives.
    assert_eq!(c.get(12, 14).r, if (12 % 4) == (14 % 4) { 0 } else { 255 });
}

#[test]
fn mixer_brush_drags_wet_paint_and_picks_up_colour_from_the_canvas() {
    let mut d = two_tone();
    Command::MixerBrush {
        points: vec![(5.0, 15.0, 1.0), (35.0, 15.0, 1.0)],
        brush: brush(10.0),
        color: Rgba::rgb(250, 250, 250),
        wetness: 100.0,
        load: 40.0,
        mix: 100.0,
    }
    .apply(&mut d)
    .unwrap();
    let c = d.composite().unwrap();
    let end = c.get(28, 15);
    assert!(
        end.r > 35,
        "red from the left was dragged into the blue: {end:?}"
    );
    assert_eq!(
        c.get(5, 2),
        Rgba::rgb(220, 20, 20),
        "outside the stroke is untouched"
    );
}

#[test]
fn mixer_brush_with_no_wetness_lays_down_its_own_colour() {
    let mut d = doc(Rgba::WHITE);
    Command::MixerBrush {
        points: vec![(5.0, 15.0, 1.0), (20.0, 15.0, 1.0)],
        brush: brush(8.0),
        color: Rgba::rgb(0, 0, 200),
        wetness: 0.0,
        load: 100.0,
        mix: 0.0,
    }
    .apply(&mut d)
    .unwrap();
    let mid = d.composite().unwrap().get(12, 15);
    assert!(mid.b > mid.r + 100, "blue paint: {mid:?}");
}

#[test]
fn art_history_brush_repaints_from_a_source_as_loose_strokes() {
    let mut src = Pixmap::filled(40, 30, Rgba::rgb(200, 40, 40)).unwrap();
    for y in 0..30 {
        for x in 20..40 {
            src.set(x, y, Rgba::rgb(40, 40, 200));
        }
    }
    let mut d = doc(Rgba::WHITE);
    Command::ArtHistoryBrush {
        points: vec![(8.0, 15.0, 1.0), (32.0, 15.0, 1.0)],
        brush: brush(16.0),
        source: src.clone(),
        seed: 5,
    }
    .apply(&mut d)
    .unwrap();
    let c = d.composite().unwrap();
    let left = c.get(8, 15);
    let right = c.get(32, 15);
    assert!(left.r > 150 && left.b < 120, "left came out red: {left:?}");
    assert!(
        right.b > 150 && right.r < 120,
        "right came out blue: {right:?}"
    );
    assert_eq!(c.get(1, 1), Rgba::WHITE, "away from the stroke is white");
    // Same seed, same picture.
    let mut d2 = doc(Rgba::WHITE);
    Command::ArtHistoryBrush {
        points: vec![(8.0, 15.0, 1.0), (32.0, 15.0, 1.0)],
        brush: brush(16.0),
        source: src,
        seed: 5,
    }
    .apply(&mut d2)
    .unwrap();
    assert_eq!(d2.composite().unwrap(), c);
}

#[test]
fn a_source_or_pattern_of_the_wrong_kind_is_an_error_not_a_panic() {
    let mut d = doc(Rgba::WHITE);
    let wrong = Pixmap::filled(3, 3, Rgba::BLACK).unwrap();
    assert!(Command::ArtHistoryBrush {
        points: vec![(1.0, 1.0, 1.0)],
        brush: brush(6.0),
        source: wrong,
        seed: 1,
    }
    .apply(&mut d)
    .is_err());
}

#[test]
fn the_new_paint_commands_survive_hostile_numbers() {
    let pat = Pixmap::filled(2, 2, Rgba::rgb(9, 9, 9)).unwrap();
    for v in [
        0.0_f32,
        -1.0,
        1.0e-9,
        1.0e6,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        for (w, h) in [(1u32, 1u32), (7, 5), (40, 30)] {
            let fresh = || Document::new(w, h, Some(Rgba::rgb(120, 60, 60))).unwrap();
            let src = Pixmap::filled(w, h, Rgba::rgb(10, 200, 10)).unwrap();
            let pts = vec![(v, v, v), (1.0, 1.0, 1.0), (v, 2.0, 0.5)];
            let mut b = brush(v);
            b.hardness = v;
            let cmds = [
                Command::RedEye {
                    x: v,
                    y: v,
                    radius: v,
                    darken: v,
                },
                Command::MagicEraser {
                    x: i64::MAX,
                    y: i64::MIN,
                    tolerance: 255,
                    contiguous: true,
                },
                Command::BackgroundErase {
                    points: pts.clone(),
                    brush: b,
                    tolerance: 255,
                },
                Command::PatternStamp {
                    points: pts.clone(),
                    brush: b,
                    pattern: pat.clone(),
                    seed: 3,
                },
                Command::MixerBrush {
                    points: pts.clone(),
                    brush: b,
                    color: Rgba::BLACK,
                    wetness: v,
                    load: v,
                    mix: v,
                },
                Command::ArtHistoryBrush {
                    points: pts,
                    brush: b,
                    source: src,
                    seed: 3,
                },
            ];
            for c in cmds {
                let mut d = fresh();
                let _ = c.apply(&mut d);
                d.composite().expect("still composites");
            }
        }
    }
}
