//! Throws hostile parameters at every edit. None may panic, and any edit
//! that succeeds must leave a document that still composites.

use sable_core::paint::{StrokeMode, ToneRange};
use sable_core::prelude::*;

const SIZES: [(u32, u32); 6] = [(1, 1), (1, 7), (7, 1), (2, 2), (13, 9), (64, 48)];
const NASTY: [f32; 8] = [
    0.0,
    -1.0,
    1.0e-9,
    1.0e6,
    -1.0e6,
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
];

fn doc(w: u32, h: u32) -> Document {
    let mut d = Document::new(w, h, Some(Rgba::rgb(90, 140, 200))).unwrap();
    let _ = Command::AddLayer {
        name: Some("L".into()),
    }
    .apply(&mut d);
    d
}

fn run(c: Command, w: u32, h: u32) {
    let mut d = doc(w, h);
    let _ = c.apply(&mut d);
    d.composite().expect("document must still composite");
}

#[test]
fn filters_survive_hostile_numbers() {
    for (w, h) in SIZES {
        for v in NASTY {
            for f in [
                Filter::GaussianBlur { radius: v },
                Filter::MotionBlur {
                    angle: v,
                    distance: v,
                },
                Filter::Sharpen {
                    amount: v,
                    radius: v,
                },
                Filter::AddNoise {
                    amount: v,
                    monochrome: true,
                },
                Filter::Vignette { amount: v },
                Filter::Bulge { amount: v },
            ] {
                run(Command::ApplyFilter { filter: f }, w, h);
            }
        }
        for size in [0, 1, 3, u32::MAX] {
            run(
                Command::ApplyFilter {
                    filter: Filter::Pixelate { size },
                },
                w,
                h,
            );
        }
        run(
            Command::ApplyFilter {
                filter: Filter::Emboss,
            },
            w,
            h,
        );
        run(
            Command::ApplyFilter {
                filter: Filter::FindEdges,
            },
            w,
            h,
        );
    }
}

#[test]
fn adjustments_survive_hostile_numbers() {
    for (w, h) in SIZES {
        for v in NASTY {
            for a in [
                Adjustment::BrightnessContrast {
                    brightness: v,
                    contrast: v,
                },
                Adjustment::Exposure { stops: v },
                Adjustment::HueSaturation {
                    hue: v,
                    saturation: v,
                    lightness: v,
                },
                Adjustment::Vibrance { amount: v },
                Adjustment::ColorBalance {
                    red: v,
                    green: v,
                    blue: v,
                },
                Adjustment::ChannelMixer {
                    red: v,
                    green: v,
                    blue: v,
                },
                Adjustment::Levels {
                    black: 200,
                    white: 10,
                    gamma: v,
                },
            ] {
                run(Command::Adjust { adjustment: a }, w, h);
            }
        }
        for n in [0u8, 1, 2, 255] {
            run(
                Command::Adjust {
                    adjustment: Adjustment::Posterize { levels: n },
                },
                w,
                h,
            );
            run(
                Command::Adjust {
                    adjustment: Adjustment::Threshold { level: n },
                },
                w,
                h,
            );
        }
    }
}

#[test]
fn geometry_survives_extremes() {
    for (w, h) in SIZES {
        for (nw, nh) in [(0, 0), (1, 1), (0, 5), (5, 0), (3, 2), (300, 200)] {
            run(
                Command::Resize {
                    width: nw,
                    height: nh,
                },
                w,
                h,
            );
            run(
                Command::ResizeCanvas {
                    width: nw,
                    height: nh,
                    offset: (-9, 9),
                },
                w,
                h,
            );
        }
        run(
            Command::ResizeCanvas {
                width: u32::MAX,
                height: u32::MAX,
                offset: (0, 0),
            },
            w,
            h,
        );
        run(
            Command::Resize {
                width: u32::MAX,
                height: 2,
            },
            w,
            h,
        );
        for q in [-5, -1, 0, 1, 2, 3, 7, i32::MAX, i32::MIN] {
            run(Command::Rotate { quarter_turns: q }, w, h);
        }
        for r in [
            Rect {
                x: -5,
                y: -5,
                w: 3,
                h: 3,
            },
            Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
            },
            Rect {
                x: i64::MAX - 1,
                y: 0,
                w: 5,
                h: 5,
            },
            Rect {
                x: 0,
                y: 0,
                w: u32::MAX,
                h: u32::MAX,
            },
        ] {
            run(Command::Crop { rect: r }, w, h);
            run(
                Command::SelectRect {
                    rect: r,
                    mode: SelectionOp::Replace,
                },
                w,
                h,
            );
        }
        run(Command::CropToSelection, w, h);
        run(Command::Flip { horizontal: true }, w, h);
        run(Command::Flatten, w, h);
        run(Command::MergeDown { layer: None }, w, h);
    }
}

#[test]
fn painting_survives_extremes() {
    for (w, h) in SIZES {
        for v in NASTY {
            let brush = Brush {
                size: v,
                hardness: v,
                opacity: v,
                flow: v,
                spacing: v,
                ..Brush::default()
            };
            run(
                Command::Paint {
                    points: vec![(v, v, v), (0.0, 0.0, 1.0), (1e9, -1e9, 0.5)],
                    brush,
                    color: Rgba::BLACK,
                    mode: StrokeMode::Paint,
                    clone_offset: (i64::MAX, i64::MIN),
                    tone_range: ToneRange::default(),
                    seed: 1,
                },
                w,
                h,
            );
            run(
                Command::Gradient {
                    kind: GradientKind::Linear,
                    from: (v, v),
                    to: (v, v),
                    start: Rgba::BLACK,
                    end: Rgba::WHITE,
                    opacity: v,
                },
                w,
                h,
            );
            run(
                Command::Shape {
                    kind: ShapeKind::Ellipse,
                    from: (v, 0.0),
                    to: (0.0, v),
                    fill: Some(Rgba::BLACK),
                    stroke: Some((Rgba::WHITE, v)),
                    opacity: v,
                },
                w,
                h,
            );
        }
        run(
            Command::BucketFill {
                x: -1,
                y: i64::MAX,
                color: Rgba::BLACK,
                tolerance: 255,
                contiguous: true,
            },
            w,
            h,
        );
        run(Command::FeatherSelection { radius: u32::MAX }, w, h);
        run(Command::ExpandSelection { amount: i32::MIN }, w, h);
        run(Command::ExpandSelection { amount: i32::MAX }, w, h);
    }
}

#[test]
fn the_new_retouching_commands_survive_hostile_input() {
    use sable_core::liquify::{Mode, Stroke as LStroke};
    for (w, h) in SIZES {
        for v in NASTY {
            for mode in Mode::ALL {
                run(
                    Command::Liquify {
                        strokes: vec![LStroke {
                            mode,
                            points: vec![(v, v), (v / 2.0, 3.0), (2.0, v)],
                            radius: v,
                            strength: v,
                            steps: u32::MAX,
                        }],
                        frozen: Vec::new(),
                    },
                    w,
                    h,
                );
            }
            run(
                Command::SpotHeal {
                    points: vec![(v, v), (1.0, 1.0), (v, 2.0)],
                    size: v,
                    seed: 7,
                },
                w,
                h,
            );
            run(
                Command::HistoryBrush {
                    points: vec![(v, v, v), (1.0, 1.0, 1.0)],
                    brush: Brush::default(),
                    source: Pixmap::new(w, h).unwrap(),
                    seed: 1,
                },
                w,
                h,
            );
            run(
                Command::AddGuide {
                    vertical: true,
                    position: v,
                },
                w,
                h,
            );
            run(
                Command::MoveGuide {
                    index: usize::MAX,
                    position: v,
                },
                w,
                h,
            );
        }
        // A source of the wrong size must be refused, not indexed past.
        run(
            Command::HistoryBrush {
                points: vec![(1.0, 1.0, 1.0)],
                brush: Brush::default(),
                source: Pixmap::new(w + 1, h + 1).unwrap(),
                seed: 1,
            },
            w,
            h,
        );
        for (nw, nh) in [(0, 0), (1, 1), (w, h), (w + 5, h + 5), (u32::MAX, u32::MAX)] {
            run(
                Command::ContentAwareScale {
                    width: nw,
                    height: nh,
                },
                w,
                h,
            );
        }
        // Fill with nothing selected, and with everything selected (no
        // texture left to borrow from).
        run(Command::ContentAwareFill, w, h);
        let mut d = doc(w, h);
        let _ = Command::SelectRect {
            rect: Rect::new(0, 0, w, h),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d);
        let _ = Command::ContentAwareFill.apply(&mut d);
        d.composite().expect("still composites");
    }
}

#[test]
fn healing_patch_and_move_survive_hostile_input() {
    use sable_core::selection::{Rect, SelectionOp};
    let extremes = [0_i64, 1, -1, 1_000_000, i64::MAX, i64::MIN, i64::MAX / 2];
    for (w, h) in SIZES {
        for v in NASTY {
            run(
                Command::HealFrom {
                    points: vec![(v, v), (1.0, 1.0), (v, 2.0)],
                    size: v,
                    offset: (v, -v),
                    seed: 3,
                },
                w,
                h,
            );
        }
        for dx in extremes {
            for dy in extremes {
                for sel in [
                    Rect::new(0, 0, w, h),
                    Rect::new(-5, -5, 3, 3),
                    Rect::new(0, 0, 1, 1),
                ] {
                    for cmd in [
                        Command::Patch { dx, dy },
                        Command::ContentAwareMove { dx, dy },
                    ] {
                        let mut d = doc(w, h);
                        let _ = Command::SelectRect {
                            rect: sel,
                            mode: SelectionOp::Replace,
                        }
                        .apply(&mut d);
                        let _ = cmd.apply(&mut d);
                        d.composite().expect("still composites");
                    }
                }
                // No selection at all must be an error, not a panic.
                run(Command::Patch { dx, dy }, w, h);
                run(Command::ContentAwareMove { dx, dy }, w, h);
            }
        }
        for cmd in [
            Command::MergeVisible,
            Command::StampVisible,
            Command::DeleteHiddenLayers,
            Command::LayerViaSelection { cut: true },
            Command::LayerViaSelection { cut: false },
        ] {
            run(cmd, w, h);
        }
    }
}
