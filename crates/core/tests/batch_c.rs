//! Perspective Crop, Warp, Puppet Warp, Perspective Warp, Match Color and the
//! Magnetic Lasso.

use sable_core::color::Rgba;
use sable_core::command::Command;
use sable_core::document::Document;
use sable_core::pixmap::Pixmap;
use sable_core::selection::SelectionOp;

fn doc(w: u32, h: u32) -> Document {
    Document::new(w, h, Some(Rgba::WHITE)).unwrap()
}

fn dot(d: &mut Document, cx: i64, cy: i64, color: Rgba) {
    for y in cy - 1..=cy + 1 {
        for x in cx - 1..=cx + 1 {
            d.active_layer_mut().unwrap().pixels.set(x, y, color);
        }
    }
}

fn centroid(d: &Document, is: impl Fn(Rgba) -> bool) -> (f32, f32) {
    let l = &d.layers[0].pixels;
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for y in 0..d.height as i64 {
        for x in 0..d.width as i64 {
            if is(l.get(x, y)) {
                sx += x as f32;
                sy += y as f32;
                n += 1.0;
            }
        }
    }
    assert!(n > 0.0, "the feature vanished");
    (sx / n, sy / n)
}

fn is_red(p: Rgba) -> bool {
    p.a > 128 && p.r > 200 && p.g < 80
}

#[test]
fn a_square_perspective_crop_is_a_plain_crop() {
    let mut d = doc(40, 30);
    dot(&mut d, 20, 15, Rgba::rgb(255, 0, 0));
    Command::PerspectiveCrop {
        quad: [(10.0, 5.0), (30.0, 5.0), (30.0, 25.0), (10.0, 25.0)],
        width: 20,
        height: 20,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!((d.width, d.height), (20, 20));
    assert!(
        is_red(d.layers[0].pixels.get(10, 10)),
        "the dot is at the middle"
    );
}

#[test]
fn a_skewed_perspective_crop_straightens_to_the_size_asked() {
    let mut d = doc(60, 40);
    // A trapezoid: narrower at the top, like a page photographed from below.
    Command::PerspectiveCrop {
        quad: [(20.0, 5.0), (40.0, 5.0), (55.0, 35.0), (5.0, 35.0)],
        width: 50,
        height: 30,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!((d.width, d.height), (50, 30));
    assert_eq!(
        d.layers[0].pixels.get(0, 0).a,
        255,
        "inside the source, fully opaque"
    );
    assert_eq!(d.layers[0].pixels.get(49, 29).a, 255);
}

#[test]
fn a_degenerate_perspective_crop_is_an_error_not_a_panic() {
    let mut d = doc(20, 20);
    let line = [(1.0, 1.0), (5.0, 5.0), (9.0, 9.0), (3.0, 3.0)];
    assert!(Command::PerspectiveCrop {
        quad: line,
        width: 10,
        height: 10
    }
    .apply(&mut d)
    .is_err());
    let ok = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    assert!(Command::PerspectiveCrop {
        quad: ok,
        width: 0,
        height: 10
    }
    .apply(&mut d)
    .is_err());
    assert!(Command::PerspectiveCrop {
        quad: ok,
        width: 10,
        height: 4_000_000_000
    }
    .apply(&mut d)
    .is_err());
    assert_eq!(
        (d.width, d.height),
        (20, 20),
        "a failed crop leaves the document alone"
    );
}

fn grid(cols: u32, rows: u32, w: f32, h: f32) -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    for j in 0..=rows {
        for i in 0..=cols {
            v.push((w * i as f32 / cols as f32, h * j as f32 / rows as f32));
        }
    }
    v
}

#[test]
fn an_untouched_warp_mesh_changes_nothing() {
    let mut d = doc(40, 30);
    dot(&mut d, 12, 9, Rgba::rgb(255, 0, 0));
    let before = d.layers[0].pixels.clone();
    Command::MeshWarp {
        cols: 4,
        rows: 3,
        points: grid(4, 3, 40.0, 30.0),
    }
    .apply(&mut d)
    .unwrap();
    let after = &d.layers[0].pixels;
    let mut diff = 0;
    for y in 0..30 {
        for x in 0..40 {
            if before.get(x, y) != after.get(x, y) {
                diff += 1;
            }
        }
    }
    assert!(
        diff < 12,
        "identity should be (almost) exact, {diff} pixels differ"
    );
}

#[test]
fn dragging_a_warp_node_drags_the_picture_with_it() {
    let mut d = doc(60, 40);
    dot(&mut d, 30, 20, Rgba::rgb(255, 0, 0));
    let mut pts = grid(2, 2, 60.0, 40.0);
    pts[4].0 += 10.0; // the centre node, 10 px to the right
    Command::MeshWarp {
        cols: 2,
        rows: 2,
        points: pts,
    }
    .apply(&mut d)
    .unwrap();
    let (cx, _) = centroid(&d, is_red);
    assert!((cx - 40.0).abs() < 2.0, "dot moved to x=40, got {cx}");
}

#[test]
fn a_warp_with_the_wrong_number_of_points_or_nan_is_an_error() {
    let mut d = doc(20, 20);
    assert!(Command::MeshWarp {
        cols: 2,
        rows: 2,
        points: vec![(0.0, 0.0)]
    }
    .apply(&mut d)
    .is_err());
    let mut pts = grid(2, 2, 20.0, 20.0);
    pts[4] = (f32::NAN, 1.0);
    assert!(Command::MeshWarp {
        cols: 2,
        rows: 2,
        points: pts
    }
    .apply(&mut d)
    .is_err());
    assert!(Command::MeshWarp {
        cols: 0,
        rows: 2,
        points: vec![]
    }
    .apply(&mut d)
    .is_err());
}

#[test]
fn a_puppet_pin_drags_what_is_near_it_and_pins_hold_the_rest() {
    let mut d = doc(80, 40);
    dot(&mut d, 20, 20, Rgba::rgb(255, 0, 0)); // under the moved pin
    dot(&mut d, 70, 20, Rgba::rgb(0, 0, 255)); // under a fixed pin
    Command::PuppetWarp {
        pins: vec![((20.0, 20.0), (30.0, 20.0)), ((70.0, 20.0), (70.0, 20.0))],
    }
    .apply(&mut d)
    .unwrap();
    let (rx, ry) = centroid(&d, is_red);
    assert!(
        (rx - 30.0).abs() < 2.0 && (ry - 20.0).abs() < 2.0,
        "red moved to (30,20): ({rx},{ry})"
    );
    let (bx, _) = centroid(&d, |p| p.a > 128 && p.b > 200 && p.r < 80);
    assert!((bx - 70.0).abs() < 2.0, "the pinned dot stayed: {bx}");
}

#[test]
fn puppet_warp_needs_a_pin_and_rejects_nan() {
    let mut d = doc(20, 20);
    assert!(Command::PuppetWarp { pins: vec![] }.apply(&mut d).is_err());
    assert!(Command::PuppetWarp {
        pins: vec![((f32::NAN, 1.0), (2.0, 2.0))]
    }
    .apply(&mut d)
    .is_err());
}

#[test]
fn a_perspective_warp_with_matching_quads_is_the_identity() {
    let mut d = doc(40, 30);
    dot(&mut d, 20, 15, Rgba::rgb(255, 0, 0));
    let q = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
    Command::PerspectiveWarp { from: q, to: q }
        .apply(&mut d)
        .unwrap();
    let (cx, cy) = centroid(&d, is_red);
    assert!((cx - 20.0).abs() < 0.6 && (cy - 15.0).abs() < 0.6);
}

#[test]
fn pinching_the_top_of_a_perspective_warp_narrows_the_top_row() {
    let mut d = doc(60, 40);
    let from = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)];
    let to = [(15.0, 0.0), (45.0, 0.0), (60.0, 40.0), (0.0, 40.0)];
    Command::PerspectiveWarp { from, to }.apply(&mut d).unwrap();
    let p = &d.layers[0].pixels;
    assert_eq!(p.get(5, 2).a, 0, "the top-left is now empty");
    assert_eq!(p.get(30, 2).a, 255, "the top middle is still picture");
    assert_eq!(p.get(5, 38).a, 255, "the bottom keeps its full width");
}

#[test]
fn a_collapsed_perspective_quad_is_an_error() {
    let mut d = doc(20, 20);
    let from = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)];
    let to = [(5.0, 5.0), (5.0, 5.0), (5.0, 5.0), (5.0, 5.0)];
    assert!(Command::PerspectiveWarp { from, to }.apply(&mut d).is_err());
}

fn flat(w: u32, h: u32, c: Rgba) -> Pixmap {
    Pixmap::filled(w, h, c).unwrap()
}

fn mean_r(d: &Document) -> f32 {
    let p = &d.layers[0].pixels;
    let n = (d.width * d.height) as f32;
    let mut s = 0.0;
    for y in 0..d.height as i64 {
        for x in 0..d.width as i64 {
            s += p.get(x, y).r as f32;
        }
    }
    s / n
}

fn two_tone() -> Document {
    // A cool picture with some variation.
    let mut d = Document::new(20, 20, Some(Rgba::rgb(90, 110, 160))).unwrap();
    for y in 0..10 {
        for x in 0..20 {
            d.active_layer_mut()
                .unwrap()
                .pixels
                .set(x, y, Rgba::rgb(50, 70, 120));
        }
    }
    d
}

#[test]
fn match_color_pulls_the_picture_toward_the_sources_colours() {
    let mut d = two_tone();
    let before = mean_r(&d);
    let warm = flat(10, 10, Rgba::rgb(200, 150, 100));
    Command::MatchColor {
        source: warm,
        intensity: 100.0,
        luminance: 100.0,
        neutralize: false,
    }
    .apply(&mut d)
    .unwrap();
    assert!(
        mean_r(&d) > before + 60.0,
        "red rose from {before} to {}",
        mean_r(&d)
    );
}

#[test]
fn match_color_at_zero_intensity_changes_nothing() {
    let mut d = two_tone();
    let before = d.layers[0].pixels.clone();
    let warm = flat(10, 10, Rgba::rgb(200, 150, 100));
    Command::MatchColor {
        source: warm,
        intensity: 0.0,
        luminance: 100.0,
        neutralize: false,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels, before);
}

#[test]
fn match_color_keeps_transparency_and_respects_the_selection() {
    let mut d = two_tone();
    d.active_layer_mut()
        .unwrap()
        .pixels
        .set(0, 19, Rgba::new(10, 10, 10, 0));
    Command::SelectRect {
        rect: sable_core::selection::Rect::new(0, 0, 10, 20),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    let warm = flat(4, 4, Rgba::rgb(220, 120, 60));
    Command::MatchColor {
        source: warm,
        intensity: 100.0,
        luminance: 100.0,
        neutralize: false,
    }
    .apply(&mut d)
    .unwrap();
    let p = &d.layers[0].pixels;
    assert_eq!(p.get(0, 19).a, 0, "a clear pixel stays clear");
    assert_eq!(
        p.get(15, 15),
        Rgba::rgb(90, 110, 160),
        "outside the selection is untouched"
    );
    assert_ne!(p.get(5, 15), Rgba::rgb(90, 110, 160), "inside it changed");
}

fn ring_doc() -> Document {
    // Black ring of radius ~10 around (20,20) on white.
    let mut d = doc(40, 40);
    for y in 0..40i64 {
        for x in 0..40i64 {
            let r = (((x - 20).pow(2) + (y - 20).pow(2)) as f32).sqrt();
            if (r - 10.0).abs() < 1.2 {
                d.active_layer_mut().unwrap().pixels.set(x, y, Rgba::BLACK);
            }
        }
    }
    d
}

#[test]
fn the_magnetic_lasso_follows_an_edge_rather_than_a_straight_line() {
    let d = ring_doc();
    let path = sable_core::magnetic::trace(&d.layers[0].pixels, (20.0, 10.0), (20.0, 30.0), 30);
    assert!(
        path.len() > 20,
        "a path, not a chord: {} points",
        path.len()
    );
    for &(x, y) in &path {
        let r = ((x - 20.0).powi(2) + (y - 20.0).powi(2)).sqrt();
        assert!(
            (r - 10.0).abs() < 2.5,
            "({x},{y}) is {r} from the centre, off the ring"
        );
    }
}

#[test]
fn closing_a_magnetic_lasso_selects_what_the_edge_encloses() {
    let mut d = ring_doc();
    Command::SelectMagnetic {
        anchors: vec![(20.0, 10.0), (30.0, 20.0), (20.0, 30.0), (10.0, 20.0)],
        closed: true,
        search: 30,
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    let m = d.selection.as_ref().unwrap();
    assert_eq!(m.get(20, 20), 255, "the middle is inside");
    assert_eq!(m.get(2, 2), 0, "the corner is outside");
    let area = (0..40)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .filter(|&(x, y)| m.get(x, y) > 127)
        .count();
    assert!(
        (200..=420).contains(&area),
        "about a disc of radius 10: {area}"
    );
}

#[test]
fn a_magnetic_lasso_needs_two_anchors_and_survives_hostile_input() {
    let mut d = ring_doc();
    let one = Command::SelectMagnetic {
        anchors: vec![(5.0, 5.0)],
        closed: true,
        search: 10,
        mode: SelectionOp::Replace,
    };
    assert!(one.apply(&mut d).is_err());
    let wild = Command::SelectMagnetic {
        anchors: vec![(f32::NAN, 1.0), (1.0e12, -1.0e12), (3.0, 3.0)],
        closed: true,
        search: 4_000_000_000,
        mode: SelectionOp::Replace,
    };
    let _ = wild.apply(&mut d); // an error or a selection, never a panic or a hang
}
