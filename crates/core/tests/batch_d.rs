//! Gradient stops, the Blur Gallery, more filters, Sequence, smart filters
//! and vector masks.

use sable_core::color::Rgba;
use sable_core::command::Command;
use sable_core::document::Document;
use sable_core::filter::Filter;
use sable_core::paint::{GradientKind, GradientStop};
use sable_core::path::Path;

fn blank(w: u32, h: u32) -> Document {
    Document::new(w, h, Some(Rgba::WHITE)).unwrap()
}

fn stop(pos: f32, c: Rgba) -> GradientStop {
    GradientStop { pos, color: c }
}

fn grad(
    d: &mut Document,
    kind: GradientKind,
    from: (f32, f32),
    to: (f32, f32),
    stops: Vec<GradientStop>,
) -> Result<(), sable_core::document::DocError> {
    Command::GradientStops {
        kind,
        from,
        to,
        stops,
        opacity: 1.0,
        reverse: false,
    }
    .apply(d)
}

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

#[test]
fn three_stops_pass_through_the_middle_colour() {
    let mut d = blank(31, 1);
    grad(
        &mut d,
        GradientKind::Linear,
        (0.0, 0.0),
        (31.0, 0.0),
        vec![stop(0.0, RED), stop(0.5, GREEN), stop(1.0, BLUE)],
    )
    .unwrap();
    let p = &d.layers[0].pixels;
    assert!(
        p.get(0, 0).r > 240 && p.get(0, 0).g < 30,
        "starts red: {:?}",
        p.get(0, 0)
    );
    let mid = p.get(15, 0);
    assert!(
        mid.g > 235 && mid.r < 30 && mid.b < 30,
        "green in the middle: {mid:?}"
    );
    assert!(
        p.get(30, 0).b > 240 && p.get(30, 0).r < 30,
        "ends blue: {:?}",
        p.get(30, 0)
    );
}

#[test]
fn stops_may_arrive_in_any_order_and_one_stop_is_a_flat_fill() {
    let mut a = blank(21, 1);
    let mut b = blank(21, 1);
    grad(
        &mut a,
        GradientKind::Linear,
        (0.0, 0.0),
        (21.0, 0.0),
        vec![stop(0.0, RED), stop(1.0, BLUE)],
    )
    .unwrap();
    grad(
        &mut b,
        GradientKind::Linear,
        (0.0, 0.0),
        (21.0, 0.0),
        vec![stop(1.0, BLUE), stop(0.0, RED)],
    )
    .unwrap();
    assert_eq!(a.layers[0].pixels, b.layers[0].pixels);
    let mut c = blank(5, 1);
    grad(
        &mut c,
        GradientKind::Linear,
        (0.0, 0.0),
        (5.0, 0.0),
        vec![stop(0.3, GREEN)],
    )
    .unwrap();
    assert_eq!(c.layers[0].pixels.get(0, 0), GREEN);
    assert_eq!(c.layers[0].pixels.get(4, 0), GREEN);
}

#[test]
fn a_transparent_stop_fades_the_gradient_out() {
    let mut d = blank(21, 1);
    d.active_layer_mut()
        .unwrap()
        .pixels
        .map_pixels(|_| Rgba::new(0, 0, 0, 0));
    grad(
        &mut d,
        GradientKind::Linear,
        (0.0, 0.0),
        (21.0, 0.0),
        vec![stop(0.0, RED), stop(1.0, Rgba::new(255, 0, 0, 0))],
    )
    .unwrap();
    let p = &d.layers[0].pixels;
    assert!(p.get(1, 0).a > 220);
    assert!(p.get(19, 0).a < 40);
}

#[test]
fn reversing_swaps_the_ends() {
    let mut d = blank(21, 1);
    Command::GradientStops {
        kind: GradientKind::Linear,
        from: (0.0, 0.0),
        to: (21.0, 0.0),
        stops: vec![stop(0.0, RED), stop(1.0, BLUE)],
        opacity: 1.0,
        reverse: true,
    }
    .apply(&mut d)
    .unwrap();
    assert!(d.layers[0].pixels.get(0, 0).b > 230);
    assert!(d.layers[0].pixels.get(20, 0).r > 230);
}

#[test]
fn reflected_and_diamond_and_angle_gradients_have_their_shapes() {
    let two = vec![stop(0.0, Rgba::BLACK), stop(1.0, Rgba::WHITE)];
    let mut r = blank(41, 41);
    grad(
        &mut r,
        GradientKind::Reflected,
        (20.5, 20.5),
        (40.5, 20.5),
        two.clone(),
    )
    .unwrap();
    let p = &r.layers[0].pixels;
    assert_eq!(p.get(10, 20).r, p.get(30, 20).r, "mirrored about the start");
    assert!(p.get(20, 20).r < 10);
    let mut dm = blank(41, 41);
    grad(
        &mut dm,
        GradientKind::Diamond,
        (20.5, 20.5),
        (40.5, 20.5),
        two.clone(),
    )
    .unwrap();
    let q = &dm.layers[0].pixels;
    assert!(
        (q.get(30, 20).r as i32 - q.get(20, 30).r as i32).abs() <= 2,
        "equal along both axes"
    );
    assert!(
        q.get(30, 30).r > q.get(30, 20).r,
        "corners are farther than edges"
    );
    let mut an = blank(41, 41);
    grad(
        &mut an,
        GradientKind::Angle,
        (20.5, 20.5),
        (40.5, 20.5),
        two,
    )
    .unwrap();
    let a = &an.layers[0].pixels;
    assert_ne!(
        a.get(30, 10).r,
        a.get(30, 30).r,
        "different sides of the sweep differ"
    );
}

#[test]
fn bad_stops_are_errors() {
    let mut d = blank(5, 5);
    assert!(grad(&mut d, GradientKind::Linear, (0.0, 0.0), (5.0, 0.0), vec![]).is_err());
    assert!(grad(
        &mut d,
        GradientKind::Linear,
        (0.0, 0.0),
        (5.0, 0.0),
        vec![stop(f32::NAN, RED), stop(1.0, BLUE)]
    )
    .is_err());
    assert!(grad(
        &mut d,
        GradientKind::Linear,
        (f32::NAN, 0.0),
        (5.0, 0.0),
        vec![stop(0.0, RED), stop(1.0, BLUE)]
    )
    .is_err());
}

fn stripes(w: u32, h: u32) -> Document {
    let mut d = blank(w, h);
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if x % 4 < 2 {
                d.active_layer_mut().unwrap().pixels.set(x, y, Rgba::BLACK);
            }
        }
    }
    d
}

fn contrast(d: &Document, x0: i64, x1: i64, y: i64) -> i32 {
    let p = &d.layers[0].pixels;
    let v: Vec<i32> = (x0..x1).map(|x| p.get(x, y).r as i32).collect();
    v.iter().max().unwrap() - v.iter().min().unwrap()
}

use sable_core::blurgallery::BlurSpec;

#[test]
fn an_iris_blur_keeps_the_focus_sharp_and_blurs_the_rest() {
    let mut d = stripes(80, 60);
    Command::BlurGallery {
        spec: BlurSpec::Iris {
            center: (40.0, 30.0),
            rx: 12.0,
            ry: 12.0,
            angle: 0.0,
            feather: 0.6,
            radius: 8.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    assert!(contrast(&d, 36, 44, 30) > 200, "the middle is still crisp");
    assert!(contrast(&d, 2, 12, 5) < 120, "the corner is blurred");
}

#[test]
fn a_tilt_shift_keeps_a_band_sharp() {
    let mut d = stripes(60, 80);
    Command::BlurGallery {
        spec: BlurSpec::TiltShift {
            center: (30.0, 40.0),
            angle: 0.0,
            focus: 16.0,
            feather: 14.0,
            radius: 8.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    assert!(contrast(&d, 20, 30, 40) > 200, "inside the band");
    assert!(contrast(&d, 20, 30, 2) < 120, "above the band");
    assert!(contrast(&d, 20, 30, 77) < 120, "below the band");
}

#[test]
fn field_blur_pins_set_the_blur_where_they_sit() {
    let mut d = stripes(80, 40);
    Command::BlurGallery {
        spec: BlurSpec::Field {
            pins: vec![(5.0, 20.0, 0.0), (75.0, 20.0, 8.0)],
            radius: 8.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    assert!(
        contrast(&d, 2, 10, 20) > contrast(&d, 70, 78, 20) + 80,
        "sharp at the 0 pin, soft at the 8 pin"
    );
}

#[test]
fn spin_blur_leaves_the_centre_and_smears_the_rim() {
    let mut d = blank(61, 61);
    for y in 0..61i64 {
        for x in 0..61i64 {
            if (x / 4 + y / 4) % 2 == 0 {
                d.active_layer_mut().unwrap().pixels.set(x, y, Rgba::BLACK);
            }
        }
    }
    let before = d.layers[0].pixels.clone();
    Command::BlurGallery {
        spec: BlurSpec::Spin {
            center: (30.5, 30.5),
            angle: 30.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    let after = &d.layers[0].pixels;
    assert_eq!(
        after.get(30, 30),
        before.get(30, 30),
        "the pivot does not move"
    );
    let mut changed = 0;
    for y in 0..61i64 {
        for x in 0..61i64 {
            if (x - 30).abs() > 20 && before.get(x, y) != after.get(x, y) {
                changed += 1;
            }
        }
    }
    assert!(changed > 100, "the rim changed: {changed}");
}

#[test]
fn path_blur_smears_along_the_path_not_across_it() {
    let mut d = blank(60, 60);
    for y in 0..60i64 {
        for x in 0..60i64 {
            if (x + y) % 6 < 3 {
                d.active_layer_mut().unwrap().pixels.set(x, y, Rgba::BLACK);
            }
        }
    }
    let before = d.layers[0].pixels.clone();
    Command::BlurGallery {
        spec: BlurSpec::Path {
            points: vec![(0.0, 30.0), (60.0, 30.0)],
            speed: 10.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    // Smearing horizontally flattens a diagonal pattern along each row.
    let row: Vec<i32> = (10..50)
        .map(|x| d.layers[0].pixels.get(x, 30).r as i32)
        .collect();
    let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
    let orig: Vec<i32> = (10..50).map(|x| before.get(x, 30).r as i32).collect();
    let orig_spread = orig.iter().max().unwrap() - orig.iter().min().unwrap();
    assert!(spread < orig_spread - 60, "{spread} vs {orig_spread}");
}

#[test]
fn blur_gallery_respects_the_selection_and_rejects_nonsense() {
    let mut d = stripes(40, 40);
    Command::SelectRect {
        rect: sable_core::selection::Rect::new(0, 0, 20, 40),
        mode: sable_core::selection::SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    let before = d.layers[0].pixels.clone();
    Command::BlurGallery {
        spec: BlurSpec::Spin {
            center: (30.0, 20.0),
            angle: 40.0,
        },
    }
    .apply(&mut d)
    .unwrap();
    for y in 0..40 {
        for x in 20..40 {
            assert_eq!(
                d.layers[0].pixels.get(x, y),
                before.get(x, y),
                "outside the selection is untouched"
            );
        }
    }
    assert!(Command::BlurGallery {
        spec: BlurSpec::Spin {
            center: (f32::NAN, 0.0),
            angle: 10.0
        }
    }
    .apply(&mut d)
    .is_err());
    assert!(Command::BlurGallery {
        spec: BlurSpec::Field {
            pins: vec![],
            radius: 5.0
        }
    }
    .apply(&mut d)
    .is_err());
}

#[test]
fn oil_paint_flattens_texture_and_crystallize_makes_cells() {
    let mut noisy = blank(40, 40);
    Command::ApplyFilter {
        filter: Filter::AddNoise {
            amount: 60.0,
            monochrome: true,
        },
    }
    .apply(&mut noisy)
    .unwrap();
    // How much neighbouring pixels disagree: the texture a painting loses.
    let roughness = |d: &Document| {
        let mut sum = 0i64;
        for y in 0..40 {
            for x in 0..39 {
                let (a, b) = (
                    d.layers[0].pixels.get(x, y),
                    d.layers[0].pixels.get(x + 1, y),
                );
                sum += (a.r as i64 - b.r as i64).abs();
            }
        }
        sum as f32 / (40.0 * 39.0)
    };
    let before = roughness(&noisy);
    let mut oil = noisy.clone();
    Command::ApplyFilter {
        filter: Filter::OilPaint {
            radius: 3,
            levels: 6,
        },
    }
    .apply(&mut oil)
    .unwrap();
    assert!(
        roughness(&oil) < before / 3.0,
        "{} vs {before}",
        roughness(&oil)
    );
    let mut cry = noisy.clone();
    Command::ApplyFilter {
        filter: Filter::Crystallize { size: 10 },
    }
    .apply(&mut cry)
    .unwrap();
    let mut seen = std::collections::HashSet::new();
    for y in 0..40 {
        for x in 0..40 {
            let p = cry.layers[0].pixels.get(x, y);
            seen.insert((p.r, p.g, p.b));
        }
    }
    assert!(seen.len() < 60, "a few dozen cells, got {}", seen.len());
    assert!(seen.len() > 3, "more than one cell");
}

#[test]
fn a_sequence_runs_its_steps_in_order() {
    let mut d = blank(10, 10);
    Command::Sequence {
        label: "Two steps".into(),
        commands: vec![
            Command::Fill { color: RED },
            Command::ApplyFilter {
                filter: Filter::Pixelate { size: 5 },
            },
        ],
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels.get(3, 3), RED);
    assert_eq!(
        Command::Sequence {
            label: "Two steps".into(),
            commands: vec![]
        }
        .label(),
        "Two steps"
    );
}

#[test]
fn a_failing_step_fails_the_sequence() {
    let mut d = blank(10, 10);
    let seq = Command::Sequence {
        label: "x".into(),
        commands: vec![
            Command::Fill { color: RED },
            Command::FeatherSelection { radius: 3 },
        ],
    };
    assert!(
        seq.apply(&mut d).is_err(),
        "feathering with no selection fails"
    );
}

fn smart_doc() -> Document {
    let mut d = stripes(40, 20);
    Command::ConvertToSmartObject { layer: None }
        .apply(&mut d)
        .unwrap();
    d
}

#[test]
fn a_smart_filter_blurs_the_result_but_not_the_source() {
    let mut d = smart_doc();
    let sharp = d.layers[0].pixels.clone();
    Command::AddSmartFilter {
        layer: None,
        filter: Filter::GaussianBlur { radius: 3.0 },
    }
    .apply(&mut d)
    .unwrap();
    assert_ne!(d.layers[0].pixels, sharp);
    let sable_core::layer::LayerKind::Smart {
        source, filters, ..
    } = &d.layers[0].kind
    else {
        panic!("still smart")
    };
    assert_eq!(source, &sharp, "the source is untouched");
    assert_eq!(filters.len(), 1);
}

#[test]
fn disabling_or_removing_a_smart_filter_brings_the_sharp_picture_back() {
    let mut d = smart_doc();
    let sharp = d.layers[0].pixels.clone();
    Command::AddSmartFilter {
        layer: None,
        filter: Filter::GaussianBlur { radius: 3.0 },
    }
    .apply(&mut d)
    .unwrap();
    let soft = d.layers[0].pixels.clone();
    Command::SetSmartFilterEnabled {
        layer: None,
        index: 0,
        enabled: false,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels, sharp);
    Command::SetSmartFilterEnabled {
        layer: None,
        index: 0,
        enabled: true,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels, soft);
    Command::RemoveSmartFilter {
        layer: None,
        index: 0,
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.layers[0].pixels, sharp);
    assert!(Command::RemoveSmartFilter {
        layer: None,
        index: 4
    }
    .apply(&mut d)
    .is_err());
}

#[test]
fn applying_a_filter_to_a_smart_object_keeps_it_editable() {
    let mut d = smart_doc();
    Command::ApplyFilter {
        filter: Filter::GaussianBlur { radius: 2.0 },
    }
    .apply(&mut d)
    .unwrap();
    let sable_core::layer::LayerKind::Smart { filters, .. } = &d.layers[0].kind else {
        panic!()
    };
    assert_eq!(
        filters.len(),
        1,
        "it became a smart filter, not a pixel edit"
    );
}

#[test]
fn smart_filters_survive_a_transform() {
    let mut d = smart_doc();
    Command::AddSmartFilter {
        layer: None,
        filter: Filter::GaussianBlur { radius: 3.0 },
    }
    .apply(&mut d)
    .unwrap();
    Command::TransformLayer {
        transform: sable_core::transform::Transform {
            translate: (3.0, 0.0),
            ..Default::default()
        },
    }
    .apply(&mut d)
    .unwrap();
    let sable_core::layer::LayerKind::Smart { filters, .. } = &d.layers[0].kind else {
        panic!()
    };
    assert_eq!(filters.len(), 1);
    // The picture is still soft after being moved.
    let p = &d.layers[0].pixels;
    let spread: Vec<i32> = (8..30).map(|x| p.get(x, 10).r as i32).collect();
    assert!(spread.iter().max().unwrap() - spread.iter().min().unwrap() < 200);
}

fn with_path(d: &mut Document, p: Path) -> usize {
    Command::AddPath { path: p }.apply(d).unwrap();
    d.paths.len() - 1
}

#[test]
fn a_vector_mask_hides_everything_outside_its_path() {
    let mut d = blank(40, 40);
    let i = with_path(&mut d, Path::rect("m", 10.0, 10.0, 20.0, 20.0));
    Command::SetVectorMask {
        layer: None,
        path_index: i,
    }
    .apply(&mut d)
    .unwrap();
    let flat = d.composite().unwrap();
    assert_eq!(flat.get(20, 20).a, 255, "inside shows");
    assert_eq!(flat.get(2, 2).a, 0, "outside is hidden");
    assert_eq!(
        d.layers[0].pixels.get(2, 2).a,
        255,
        "the pixels are untouched"
    );
}

#[test]
fn clearing_a_vector_mask_brings_the_layer_back() {
    let mut d = blank(40, 40);
    let i = with_path(&mut d, Path::rect("m", 10.0, 10.0, 20.0, 20.0));
    Command::SetVectorMask {
        layer: None,
        path_index: i,
    }
    .apply(&mut d)
    .unwrap();
    Command::ClearVectorMask { layer: None }
        .apply(&mut d)
        .unwrap();
    assert_eq!(d.composite().unwrap().get(2, 2).a, 255);
    assert!(d.layers[0].vector_mask.is_none());
}

#[test]
fn a_vector_mask_and_a_raster_mask_multiply() {
    let mut d = blank(40, 40);
    Command::AddLayerMask { layer: None }.apply(&mut d).unwrap();
    d.layers[0].mask.as_mut().unwrap().set(20, 20, 0); // a hole in the raster mask
    let i = with_path(&mut d, Path::rect("m", 10.0, 10.0, 20.0, 20.0));
    Command::SetVectorMask {
        layer: None,
        path_index: i,
    }
    .apply(&mut d)
    .unwrap();
    let flat = d.composite().unwrap();
    assert_eq!(
        flat.get(20, 20).a,
        0,
        "the raster hole shows through the path"
    );
    assert_eq!(flat.get(15, 15).a, 255);
    assert_eq!(flat.get(2, 2).a, 0, "the path still hides the outside");
}

#[test]
fn rasterizing_a_vector_mask_bakes_it_into_the_layer_mask() {
    let mut d = blank(40, 40);
    let i = with_path(&mut d, Path::rect("m", 10.0, 10.0, 20.0, 20.0));
    Command::SetVectorMask {
        layer: None,
        path_index: i,
    }
    .apply(&mut d)
    .unwrap();
    let before = d.composite().unwrap();
    Command::RasterizeVectorMask { layer: None }
        .apply(&mut d)
        .unwrap();
    assert!(d.layers[0].vector_mask.is_none());
    assert!(d.layers[0].mask.is_some());
    assert_eq!(d.composite().unwrap(), before, "looks the same");
}

#[test]
fn a_missing_path_is_an_error() {
    let mut d = blank(10, 10);
    assert!(Command::SetVectorMask {
        layer: None,
        path_index: 3
    }
    .apply(&mut d)
    .is_err());
    assert!(Command::RasterizeVectorMask { layer: None }
        .apply(&mut d)
        .is_err());
}
