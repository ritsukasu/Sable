//! Pen tool state: building a path by clicking and dragging.
//!
//! Photoshop's pen has one gesture that does two things. A click lays a
//! corner; a press-and-drag lays a smooth anchor and pulls its handles out as
//! you drag. Releasing commits the anchor. Clicking the first anchor again
//! closes the subpath, Enter finishes it open, Esc throws it away.
//!
//! Keeping that state here, out of the canvas drawing code, means it can be
//! tested without a window.

use sable_core::path::{Anchor, Path, SubPath};

/// How near the pointer must come to the first anchor, in document pixels, to
/// close the path rather than add another point.
pub const CLOSE_RADIUS: f32 = 6.0;

/// How far the pointer must travel from the press before it counts as a drag
/// rather than a click. Below this, a shaky hand would curve every corner.
pub const DRAG_THRESHOLD: f32 = 2.0;

/// What a finished pen gesture should become.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PenOutput {
    /// Save it in the Paths panel and paint nothing.
    #[default]
    Path,
    /// Make a vector shape layer filled with the foreground colour.
    ShapeLayer,
}

impl PenOutput {
    pub const ALL: [PenOutput; 2] = [PenOutput::Path, PenOutput::ShapeLayer];

    pub fn label(self) -> &'static str {
        match self {
            PenOutput::Path => "Path",
            PenOutput::ShapeLayer => "Shape",
        }
    }
}

/// The path being drawn, if any.
#[derive(Debug, Clone, Default)]
pub struct Pen {
    /// Anchors laid so far, in document coordinates.
    anchors: Vec<Anchor>,
    /// Set while the pointer is down, so dragging shapes the last anchor.
    dragging: bool,
    /// Where the pointer went down, to tell a click from a drag.
    press_at: Option<(f32, f32)>,
    /// Where the pointer is now, for the rubber-band preview.
    hover: Option<(f32, f32)>,
    /// True once the gesture has been closed or finished.
    finished: bool,
    closed: bool,
}

/// What the canvas should do after a pen event.
#[derive(Debug, Clone, PartialEq)]
pub enum PenEvent {
    /// Still drawing; redraw the overlay.
    Drawing,
    /// The gesture produced this path.
    Completed(Path),
    /// Nothing happened, or the gesture was abandoned.
    Idle,
}

impl Pen {
    pub fn is_active(&self) -> bool {
        !self.anchors.is_empty() && !self.finished
    }

    pub fn anchors(&self) -> &[Anchor] {
        &self.anchors
    }

    pub fn hover(&self) -> Option<(f32, f32)> {
        self.hover
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Throws away the gesture in progress.
    pub fn cancel(&mut self) {
        *self = Pen::default();
    }

    /// Whether `point` is near enough to the first anchor to close the path.
    ///
    /// `scale` is the canvas zoom, so the target stays the same size on
    /// screen however far in or out the view is.
    pub fn would_close(&self, point: (f32, f32), scale: f32) -> bool {
        if self.anchors.len() < 2 {
            return false;
        }
        let first = self.anchors[0].point;
        let r = CLOSE_RADIUS / scale.max(0.01);
        let (dx, dy) = (point.0 - first.0, point.1 - first.1);
        dx * dx + dy * dy <= r * r
    }

    /// The pointer went down at `point`.
    pub fn press(&mut self, point: (f32, f32), scale: f32) -> PenEvent {
        if self.finished {
            *self = Pen::default();
        }

        if self.would_close(point, scale) {
            self.closed = true;
            return self.finish();
        }

        self.anchors.push(Anchor::corner(point.0, point.1));
        self.press_at = Some(point);
        self.dragging = false;
        PenEvent::Drawing
    }

    /// The pointer moved to `point`, with the button state in `down`.
    pub fn motion(&mut self, point: (f32, f32), down: bool) -> PenEvent {
        self.hover = Some(point);
        if !down {
            return if self.is_active() {
                PenEvent::Drawing
            } else {
                PenEvent::Idle
            };
        }

        let Some(press) = self.press_at else {
            return PenEvent::Idle;
        };
        let (dx, dy) = (point.0 - press.0, point.1 - press.1);
        if !self.dragging && (dx * dx + dy * dy).sqrt() < DRAG_THRESHOLD {
            // Still within the slop: this is a click, not a curve.
            return PenEvent::Drawing;
        }
        self.dragging = true;

        if let Some(last) = self.anchors.last_mut() {
            last.set_out_handle_mirrored(point.0, point.1);
        }
        PenEvent::Drawing
    }

    /// The pointer came up.
    pub fn release(&mut self) -> PenEvent {
        self.press_at = None;
        self.dragging = false;
        if self.is_active() {
            PenEvent::Drawing
        } else {
            PenEvent::Idle
        }
    }

    /// Finishes the path, closing it if the gesture asked for that.
    ///
    /// A path needs two anchors to be anything; one is discarded.
    pub fn finish(&mut self) -> PenEvent {
        if self.anchors.len() < 2 {
            self.cancel();
            return PenEvent::Idle;
        }
        self.finished = true;
        let path = Path {
            name: String::new(),
            subpaths: vec![SubPath::new(std::mem::take(&mut self.anchors), self.closed)],
        };
        let closed = self.closed;
        self.cancel();
        self.closed = closed;
        PenEvent::Completed(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn completed(e: PenEvent) -> Path {
        match e {
            PenEvent::Completed(p) => p,
            other => panic!("expected a completed path, got {other:?}"),
        }
    }

    #[test]
    fn a_click_lays_a_corner() {
        let mut pen = Pen::default();
        pen.press((10.0, 10.0), 1.0);
        pen.release();
        assert_eq!(pen.anchors().len(), 1);
        assert!(pen.anchors()[0].is_corner());
    }

    #[test]
    fn a_drag_curves_the_anchor() {
        let mut pen = Pen::default();
        pen.press((10.0, 10.0), 1.0);
        pen.motion((20.0, 10.0), true);
        pen.release();
        let a = pen.anchors()[0];
        assert!(!a.is_corner());
        assert_eq!(a.out_handle, (20.0, 10.0));
        assert_eq!(a.in_handle, (0.0, 10.0), "the handles mirror");
    }

    #[test]
    fn a_small_wobble_still_counts_as_a_click() {
        // Without the slop, a shaky hand would put a tiny curve on every
        // corner, which is impossible to clean up afterwards.
        let mut pen = Pen::default();
        pen.press((10.0, 10.0), 1.0);
        pen.motion((10.5, 10.4), true);
        pen.release();
        assert!(pen.anchors()[0].is_corner());
    }

    #[test]
    fn clicking_the_first_anchor_closes_the_path() {
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 1.0);
        pen.release();
        pen.press((40.0, 0.0), 1.0);
        pen.release();
        pen.press((40.0, 40.0), 1.0);
        pen.release();
        let path = completed(pen.press((1.0, 1.0), 1.0));
        assert_eq!(path.subpaths.len(), 1);
        assert!(path.subpaths[0].closed);
        assert_eq!(path.subpaths[0].anchors.len(), 3, "no duplicate anchor");
    }

    #[test]
    fn the_close_target_keeps_its_screen_size_when_zoomed() {
        // At 8x, six screen pixels is less than one document pixel, so a
        // click two document pixels away must not snap closed.
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 8.0);
        pen.release();
        pen.press((40.0, 0.0), 8.0);
        pen.release();
        assert!(!pen.would_close((2.0, 0.0), 8.0));
        assert!(pen.would_close((0.3, 0.2), 8.0));
        // Zoomed out, the same document distance is within the target.
        assert!(pen.would_close((2.0, 0.0), 1.0));
    }

    #[test]
    fn a_single_anchor_is_discarded() {
        let mut pen = Pen::default();
        pen.press((5.0, 5.0), 1.0);
        pen.release();
        assert_eq!(pen.finish(), PenEvent::Idle);
        assert!(!pen.is_active());
    }

    #[test]
    fn one_anchor_cannot_close_a_path() {
        let mut pen = Pen::default();
        pen.press((5.0, 5.0), 1.0);
        pen.release();
        assert!(!pen.would_close((5.0, 5.0), 1.0));
    }

    #[test]
    fn enter_finishes_an_open_path() {
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 1.0);
        pen.release();
        pen.press((10.0, 0.0), 1.0);
        pen.release();
        let path = completed(pen.finish());
        assert!(!path.subpaths[0].closed);
        assert_eq!(path.subpaths[0].anchors.len(), 2);
    }

    #[test]
    fn cancelling_leaves_nothing_behind() {
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 1.0);
        pen.motion((9.0, 9.0), true);
        pen.cancel();
        assert!(!pen.is_active());
        assert!(pen.anchors().is_empty());
        assert_eq!(pen.hover(), None);
    }

    #[test]
    fn pressing_after_finishing_starts_a_new_path() {
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 1.0);
        pen.release();
        pen.press((10.0, 0.0), 1.0);
        pen.release();
        completed(pen.finish());

        pen.press((50.0, 50.0), 1.0);
        assert_eq!(pen.anchors().len(), 1, "the old anchors are gone");
        assert_eq!(pen.anchors()[0].point, (50.0, 50.0));
    }

    #[test]
    fn hovering_tracks_the_pointer_for_the_preview() {
        let mut pen = Pen::default();
        pen.press((0.0, 0.0), 1.0);
        pen.release();
        pen.motion((33.0, 44.0), false);
        assert_eq!(pen.hover(), Some((33.0, 44.0)));
    }

    #[test]
    fn motion_without_a_press_does_nothing() {
        let mut pen = Pen::default();
        assert_eq!(pen.motion((5.0, 5.0), true), PenEvent::Idle);
        assert!(pen.anchors().is_empty());
    }

    #[test]
    fn a_closed_three_point_path_fills_as_a_triangle() {
        // End to end: the gesture should produce geometry that rasterises.
        let mut pen = Pen::default();
        pen.press((2.0, 2.0), 1.0);
        pen.release();
        pen.press((18.0, 2.0), 1.0);
        pen.release();
        pen.press((2.0, 18.0), 1.0);
        pen.release();
        pen.closed = true;
        let path = completed(pen.finish());
        let mask = path.fill_mask(20, 20).unwrap();
        assert_eq!(mask.get(4, 4), 255, "inside the triangle");
        assert_eq!(mask.get(17, 17), 0, "outside it");
    }

    #[test]
    fn every_output_mode_has_a_label() {
        for o in PenOutput::ALL {
            assert!(!o.label().is_empty());
        }
    }
}
