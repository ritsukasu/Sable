//! Rulers and guides: the pure parts.
//!
//! Tick spacing, hit-testing and what a finished drag means are kept apart
//! from the egui drawing so they can be tested without a window.

use sable_core::document::Guide;
use sable_core::prelude::Command;

/// How wide the ruler strips are, in screen pixels.
pub const RULER_SIZE: f32 = 18.0;

/// How close, in screen pixels, a pointer must be to grab a guide.
pub const GRAB_RADIUS: f32 = 4.0;

/// How close, in screen pixels, a point must be to snap onto a guide.
pub const SNAP_RADIUS: f32 = 6.0;

/// The distance in document pixels between ruler ticks at `zoom`.
///
/// Always one of 1, 2, 5 times a power of ten, chosen so that ticks stay at
/// least `min_gap` screen pixels apart: the labels never collide, and the
/// ruler never fills with ticks too fine to read.
pub fn tick_step(zoom: f32, min_gap: f32) -> f32 {
    if !(zoom.is_finite() && zoom > 0.0) {
        return 100.0;
    }
    let want = min_gap / zoom;
    let mut magnitude = 1.0_f32;
    while magnitude * 10.0 <= want {
        magnitude *= 10.0;
    }
    while magnitude > want {
        magnitude /= 10.0;
        if magnitude < 1.0 {
            return 1.0;
        }
    }
    for m in [1.0_f32, 2.0, 5.0, 10.0] {
        if magnitude * m >= want {
            return (magnitude * m).max(1.0);
        }
    }
    magnitude * 10.0
}

/// The guide under a pointer at `at` (document pixels), if one is within
/// `radius_px` screen pixels at `zoom`. The closest wins.
pub fn guide_at(guides: &[Guide], at: (f32, f32), zoom: f32, radius_px: f32) -> Option<usize> {
    if !(zoom.is_finite() && zoom > 0.0) {
        return None;
    }
    let reach = radius_px / zoom;
    guides
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let v = if g.vertical { at.0 } else { at.1 };
            (i, (g.position - v).abs())
        })
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A guide being dragged out of a ruler or moved with the Move tool.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuideDrag {
    pub vertical: bool,
    /// `Some` when an existing guide is being moved.
    pub index: Option<usize>,
    pub position: f32,
}

impl GuideDrag {
    /// What letting go means. `over_canvas` is whether the pointer is over
    /// the picture area: dropping a guide back onto a ruler throws it away,
    /// as it does in Photoshop.
    pub fn release(self, over_canvas: bool) -> Option<Command> {
        let position = self.position.round();
        match (self.index, over_canvas) {
            (None, true) => Some(Command::AddGuide {
                vertical: self.vertical,
                position,
            }),
            (None, false) => None,
            (Some(index), true) => Some(Command::MoveGuide { index, position }),
            (Some(index), false) => Some(Command::RemoveGuide { index }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(position: f32) -> Guide {
        Guide {
            vertical: true,
            position,
        }
    }

    fn h(position: f32) -> Guide {
        Guide {
            vertical: false,
            position,
        }
    }

    #[test]
    fn tick_steps_are_round_and_never_crowd() {
        for zoom in [0.02, 0.1, 0.25, 0.5, 1.0, 2.0, 8.0, 32.0] {
            let step = tick_step(zoom, 50.0);
            assert!(
                step * zoom >= 50.0 - 0.001,
                "ticks at {zoom}x are {} px apart",
                step * zoom
            );
            let m = step / 10f32.powf(step.log10().floor());
            assert!(
                [1.0, 2.0, 5.0].iter().any(|r| (m - r).abs() < 1e-3),
                "{step} is not 1, 2 or 5 times a power of ten"
            );
        }
        assert_eq!(tick_step(1.0, 50.0), 50.0);
        assert_eq!(tick_step(0.1, 50.0), 500.0);
    }

    #[test]
    fn tick_step_survives_nonsense_zoom() {
        for z in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(tick_step(z, 50.0) >= 1.0);
        }
        assert!(tick_step(10_000.0, 50.0) >= 1.0, "never finer than a pixel");
    }

    #[test]
    fn the_nearest_guide_on_the_pointers_own_axis_is_grabbed() {
        let gs = [v(100.0), h(40.0), v(104.0)];
        // At 1x, 4 px of reach: the pointer at x=102 is within reach of both
        // vertical guides and picks the closer (equal here: first wins).
        assert_eq!(guide_at(&gs, (101.0, 500.0), 1.0, 4.0), Some(0));
        assert_eq!(guide_at(&gs, (103.5, 500.0), 1.0, 4.0), Some(2));
        assert_eq!(guide_at(&gs, (500.0, 41.0), 1.0, 4.0), Some(1));
        assert_eq!(guide_at(&gs, (300.0, 300.0), 1.0, 4.0), None);
    }

    #[test]
    fn grab_reach_is_screen_pixels_not_document_pixels() {
        let gs = [v(100.0)];
        // Zoomed in 8x, 4 screen px is half a document pixel.
        assert_eq!(guide_at(&gs, (100.4, 0.0), 8.0, 4.0), Some(0));
        assert_eq!(guide_at(&gs, (101.0, 0.0), 8.0, 4.0), None);
        // Zoomed out 0.1x, it is 40 document pixels.
        assert_eq!(guide_at(&gs, (130.0, 0.0), 0.1, 4.0), Some(0));
        assert_eq!(guide_at(&gs, (100.0, 0.0), 0.0, 4.0), None);
    }

    #[test]
    fn releasing_a_new_guide_adds_it_on_whole_pixels() {
        let d = GuideDrag {
            vertical: true,
            index: None,
            position: 41.6,
        };
        assert_eq!(
            d.release(true),
            Some(Command::AddGuide {
                vertical: true,
                position: 42.0
            })
        );
        assert_eq!(d.release(false), None, "dropped back on the ruler");
    }

    #[test]
    fn releasing_an_existing_guide_moves_it_or_deletes_it() {
        let d = GuideDrag {
            vertical: false,
            index: Some(3),
            position: 10.2,
        };
        assert_eq!(
            d.release(true),
            Some(Command::MoveGuide {
                index: 3,
                position: 10.0
            })
        );
        assert_eq!(d.release(false), Some(Command::RemoveGuide { index: 3 }));
    }
}
