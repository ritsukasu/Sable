//! The document-level commands behind Color Range, Select Similar, Grow,
//! Smooth and Refine Edge.

use sable_core::color::Rgba;
use sable_core::command::Command;
use sable_core::document::Document;
use sable_core::selection::{Rect, SelectionOp};

const RED: Rgba = Rgba::rgb(220, 20, 20);
const BLUE: Rgba = Rgba::rgb(20, 20, 220);

/// 20x10: red on the left half, blue on the right.
fn doc() -> Document {
    let mut d = Document::new(20, 10, Some(BLUE)).unwrap();
    for y in 0..10 {
        for x in 0..10 {
            d.active_layer_mut().unwrap().pixels.set(x, y, RED);
        }
    }
    d
}

#[test]
fn color_range_selects_by_colour_and_combines_with_modes() {
    let mut d = doc();
    Command::SelectColorRange {
        color: RED,
        fuzziness: 40,
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    let sel = d.selection.as_ref().unwrap();
    assert_eq!(sel.get(3, 3), 255);
    assert_eq!(sel.get(15, 3), 0);
    Command::SelectColorRange {
        color: BLUE,
        fuzziness: 40,
        mode: SelectionOp::Add,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.selection.as_ref().unwrap().get(15, 3), 255, "added");
    assert_eq!(d.selection.as_ref().unwrap().get(3, 3), 255, "and kept");
}

#[test]
fn color_range_that_matches_nothing_leaves_no_selection() {
    let mut d = doc();
    Command::SelectColorRange {
        color: Rgba::rgb(0, 255, 0),
        fuzziness: 5,
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    assert!(d.selection.is_none());
}

#[test]
fn similar_and_grow_start_from_a_selection() {
    let mut d = doc();
    assert!(Command::SelectSimilar { tolerance: 20 }
        .apply(&mut d)
        .is_err());
    assert!(Command::GrowSelection { tolerance: 20 }
        .apply(&mut d)
        .is_err());
    Command::SelectRect {
        rect: Rect::new(0, 0, 3, 10),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    Command::GrowSelection { tolerance: 20 }
        .apply(&mut d)
        .unwrap();
    assert_eq!(d.selection.as_ref().unwrap().get(9, 5), 255);
    assert_eq!(d.selection.as_ref().unwrap().get(10, 5), 0);
}

#[test]
fn select_similar_replaces_the_selection_with_every_matching_pixel() {
    let mut d = Document::new(30, 10, Some(BLUE)).unwrap();
    for y in 0..10 {
        for x in (0..4).chain(26..30) {
            d.active_layer_mut().unwrap().pixels.set(x, y, RED);
        }
    }
    Command::SelectRect {
        rect: Rect::new(0, 0, 4, 10),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    Command::SelectSimilar { tolerance: 30 }
        .apply(&mut d)
        .unwrap();
    assert_eq!(d.selection.as_ref().unwrap().get(28, 5), 255);
}

#[test]
fn smooth_drops_specks_and_needs_a_selection() {
    let mut d = doc();
    assert!(Command::SmoothSelection { radius: 2 }
        .apply(&mut d)
        .is_err());
    Command::SelectRect {
        rect: Rect::new(2, 2, 6, 6),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    d.selection.as_mut().unwrap().set(18, 8, 255);
    Command::SmoothSelection { radius: 2 }
        .apply(&mut d)
        .unwrap();
    assert_eq!(d.selection.as_ref().unwrap().get(18, 8), 0);
    assert_eq!(d.selection.as_ref().unwrap().get(4, 4), 255);
}

#[test]
fn refine_edge_does_its_steps_in_order_and_can_shift_the_edge() {
    let mut d = doc();
    assert!(Command::RefineEdge {
        smooth: 0,
        feather: 0,
        contrast: 0.0,
        shift: 0
    }
    .apply(&mut d)
    .is_err());
    Command::SelectRect {
        rect: Rect::new(5, 2, 6, 6),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    Command::RefineEdge {
        smooth: 0,
        feather: 0,
        contrast: 0.0,
        shift: 2,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.selection.as_ref().unwrap().get(3, 4), 255, "grown by two");
    Command::RefineEdge {
        smooth: 0,
        feather: 3,
        contrast: 0.0,
        shift: 0,
    }
    .apply(&mut d)
    .unwrap();
    let soft = d.selection.as_ref().unwrap().get(3, 4);
    assert!(soft > 0 && soft < 255, "feathered, got {soft}");
    Command::RefineEdge {
        smooth: 0,
        feather: 0,
        contrast: 100.0,
        shift: 0,
    }
    .apply(&mut d)
    .unwrap();
    let hard = d.selection.as_ref().unwrap().get(3, 4);
    assert!(
        hard == 0 || hard == 255,
        "contrast hardens the edge, got {hard}"
    );
}

#[test]
fn the_new_selection_commands_survive_hostile_numbers() {
    for amount in [i32::MIN, -1, 0, 1, i32::MAX] {
        for f in [f32::NAN, f32::INFINITY, -5.0, 1.0e9] {
            let mut d = doc();
            Command::SelectRect {
                rect: Rect::new(2, 2, 6, 6),
                mode: SelectionOp::Replace,
            }
            .apply(&mut d)
            .unwrap();
            let _ = Command::RefineEdge {
                smooth: u32::MAX,
                feather: u32::MAX,
                contrast: f,
                shift: amount,
            }
            .apply(&mut d);
            let _ = Command::SmoothSelection { radius: u32::MAX }.apply(&mut d);
            d.composite().unwrap();
        }
    }
}
