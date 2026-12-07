//! Bézier paths: the geometry behind the pen tool and vector shape layers.
//!
//! A path is a list of subpaths; a subpath is a list of anchors, each with an
//! incoming and an outgoing control handle, stored in absolute document
//! coordinates as SVG and PostScript do. Absolute handles keep flattening and
//! transforms simple — a transform maps every point the same way, with no
//! special case for handles.
//!
//! Rasterising happens by flattening to polylines and handing those to
//! [`Mask::polygon`], so a path can become a selection, a fill, or a stroke
//! with one code path.

use crate::pixmap::PixmapError;
use crate::selection::{Mask, Rect};
use crate::transform::Matrix;
use serde::{Deserialize, Serialize};

/// How finely curves are flattened, in pixels of allowed error.
///
/// A quarter of a pixel is below what an 8-bit mask can show, so going finer
/// buys nothing but time.
pub const FLATTEN_TOLERANCE: f32 = 0.25;

/// A point on a path, with the handles that shape the curves either side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// The point the curve passes through.
    pub point: (f32, f32),
    /// The control point governing the curve arriving at `point`.
    pub in_handle: (f32, f32),
    /// The control point governing the curve leaving `point`.
    pub out_handle: (f32, f32),
}

impl Anchor {
    /// A corner: both handles sit on the point, so the segments either side
    /// are straight.
    pub fn corner(x: f32, y: f32) -> Self {
        Self {
            point: (x, y),
            in_handle: (x, y),
            out_handle: (x, y),
        }
    }

    /// A smooth anchor whose handles are mirrored about the point.
    pub fn smooth(x: f32, y: f32, dx: f32, dy: f32) -> Self {
        Self {
            point: (x, y),
            in_handle: (x - dx, y - dy),
            out_handle: (x + dx, y + dy),
        }
    }

    /// Whether both handles rest on the point, making this a hard corner.
    pub fn is_corner(&self) -> bool {
        self.in_handle == self.point && self.out_handle == self.point
    }

    /// Moves the anchor and both handles by the same offset.
    pub fn translate(&mut self, dx: f32, dy: f32) {
        for p in [&mut self.point, &mut self.in_handle, &mut self.out_handle] {
            p.0 += dx;
            p.1 += dy;
        }
    }

    /// Moves the outgoing handle, and mirrors it through the point so the
    /// curve stays smooth. This is what dragging from an anchor does.
    pub fn set_out_handle_mirrored(&mut self, x: f32, y: f32) {
        self.out_handle = (x, y);
        self.in_handle = (
            self.point.0 - (x - self.point.0),
            self.point.1 - (y - self.point.1),
        );
    }

    fn mapped(&self, m: &Matrix) -> Anchor {
        Anchor {
            point: m.apply(self.point.0, self.point.1),
            in_handle: m.apply(self.in_handle.0, self.in_handle.1),
            out_handle: m.apply(self.out_handle.0, self.out_handle.1),
        }
    }
}

/// One continuous run of anchors, open or closed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SubPath {
    pub anchors: Vec<Anchor>,
    pub closed: bool,
}

impl SubPath {
    pub fn new(anchors: Vec<Anchor>, closed: bool) -> Self {
        Self { anchors, closed }
    }

    /// A closed polygon through the given corners.
    pub fn polygon(points: &[(f32, f32)]) -> Self {
        Self {
            anchors: points.iter().map(|&(x, y)| Anchor::corner(x, y)).collect(),
            closed: true,
        }
    }

    /// Flattens to a polyline, subdividing each curve until it is within
    /// `tolerance` of straight.
    pub fn flatten(&self, tolerance: f32) -> Vec<(f32, f32)> {
        let n = self.anchors.len();
        if n == 0 {
            return Vec::new();
        }
        if n == 1 {
            return vec![self.anchors[0].point];
        }

        let mut out = vec![self.anchors[0].point];
        let last = if self.closed { n } else { n - 1 };
        for i in 0..last {
            let a = &self.anchors[i];
            let b = &self.anchors[(i + 1) % n];
            flatten_cubic(
                a.point,
                a.out_handle,
                b.in_handle,
                b.point,
                tolerance,
                &mut out,
            );
        }
        out
    }

    /// The box containing every anchor and handle.
    ///
    /// Handles count: a curve can bulge past its anchors, and a bound that
    /// clipped the bulge would crop the shape when it is rasterised.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut it = self.anchors.iter().flat_map(|a| {
            [a.point, a.in_handle, a.out_handle]
                .into_iter()
                .collect::<Vec<_>>()
        });
        let first = it.next()?;
        let mut b = (first.0, first.1, first.0, first.1);
        for (x, y) in it {
            b.0 = b.0.min(x);
            b.1 = b.1.min(y);
            b.2 = b.2.max(x);
            b.3 = b.3.max(y);
        }
        Some(b)
    }
}

/// A whole path: one or more subpaths, with a name for the Paths panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Path {
    pub name: String,
    pub subpaths: Vec<SubPath>,
}

impl Path {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            subpaths: Vec::new(),
        }
    }

    /// A rectangle, as the shape tools draw one.
    pub fn rect(name: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            name: name.into(),
            subpaths: vec![SubPath::polygon(&[
                (x, y),
                (x + w, y),
                (x + w, y + h),
                (x, y + h),
            ])],
        }
    }

    /// An ellipse, drawn as four cubic segments.
    ///
    /// 0.5522847 is the usual circle constant: the handle length, as a
    /// fraction of the radius, that puts a cubic Bézier within a thousandth of
    /// a true quarter circle.
    pub fn ellipse(name: impl Into<String>, cx: f32, cy: f32, rx: f32, ry: f32) -> Self {
        const K: f32 = 0.552_284_7;
        let (hx, hy) = (rx * K, ry * K);
        let anchors = vec![
            Anchor {
                point: (cx, cy - ry),
                in_handle: (cx - hx, cy - ry),
                out_handle: (cx + hx, cy - ry),
            },
            Anchor {
                point: (cx + rx, cy),
                in_handle: (cx + rx, cy - hy),
                out_handle: (cx + rx, cy + hy),
            },
            Anchor {
                point: (cx, cy + ry),
                in_handle: (cx + hx, cy + ry),
                out_handle: (cx - hx, cy + ry),
            },
            Anchor {
                point: (cx - rx, cy),
                in_handle: (cx - rx, cy + hy),
                out_handle: (cx - rx, cy - hy),
            },
        ];
        Self {
            name: name.into(),
            subpaths: vec![SubPath::new(anchors, true)],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.subpaths.iter().all(|s| s.anchors.is_empty())
    }

    /// Every anchor across every subpath, for hit-testing and editing.
    pub fn anchor_count(&self) -> usize {
        self.subpaths.iter().map(|s| s.anchors.len()).sum()
    }

    /// Flattens every subpath to a polyline.
    pub fn flatten(&self, tolerance: f32) -> Vec<Vec<(f32, f32)>> {
        self.subpaths
            .iter()
            .map(|s| s.flatten(tolerance))
            .filter(|p| p.len() >= 2)
            .collect()
    }

    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        self.subpaths
            .iter()
            .filter_map(|s| s.bounds())
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// The integer box the path covers, clamped to a canvas of `w` by `h`.
    pub fn pixel_bounds(&self, w: u32, h: u32) -> Option<Rect> {
        let (x0, y0, x1, y1) = self.bounds()?;
        let r = Rect::from_corners(x0, y0, x1, y1);
        let clamped = r.intersect(&Rect::new(0, 0, w, h));
        (!clamped.is_empty()).then_some(clamped)
    }

    /// Maps every point through `m`.
    ///
    /// This is what makes a shape layer resolution-independent: scaling the
    /// layer transforms the geometry and re-rasterises, rather than
    /// resampling pixels.
    pub fn transformed(&self, m: &Matrix) -> Path {
        Path {
            name: self.name.clone(),
            subpaths: self
                .subpaths
                .iter()
                .map(|s| SubPath {
                    anchors: s.anchors.iter().map(|a| a.mapped(m)).collect(),
                    closed: s.closed,
                })
                .collect(),
        }
    }

    /// Moves the whole path.
    pub fn translate(&mut self, dx: f32, dy: f32) {
        for sub in &mut self.subpaths {
            for a in &mut sub.anchors {
                a.translate(dx, dy);
            }
        }
    }

    /// Rasterises the filled interior into a mask of `w` by `h`.
    ///
    /// Subpaths combine by exclusive-or, which is the even-odd rule: an inner
    /// subpath punches a hole, so a letter "o" comes out with its counter.
    pub fn fill_mask(&self, w: u32, h: u32) -> Result<Mask, PixmapError> {
        let mut out = Mask::new(w, h, 0)?;
        for poly in self.flatten(FLATTEN_TOLERANCE) {
            let part = Mask::polygon(w, h, &poly)?;
            let dst = out.data_mut();
            for (d, s) in dst.iter_mut().zip(part.data()) {
                // Even-odd: coverage inside an odd number of subpaths stays.
                *d = (*d).max(*s) - (*d).min(*s);
            }
        }
        Ok(out)
    }

    /// Rasterises a stroke of `width` pixels centred on the path.
    ///
    /// Each flattened segment is drawn as a quad, with a disc at every joint
    /// so corners stay filled whatever the angle.
    pub fn stroke_mask(&self, w: u32, h: u32, width: f32) -> Result<Mask, PixmapError> {
        let mut out = Mask::new(w, h, 0)?;
        let half = (width / 2.0).max(0.5);

        for poly in self.flatten(FLATTEN_TOLERANCE) {
            for pair in poly.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = (dx * dx + dy * dy).sqrt();
                if len < 1e-6 {
                    continue;
                }
                let (nx, ny) = (-dy / len * half, dx / len * half);
                let quad = [
                    (a.0 + nx, a.1 + ny),
                    (b.0 + nx, b.1 + ny),
                    (b.0 - nx, b.1 - ny),
                    (a.0 - nx, a.1 - ny),
                ];
                let seg = Mask::polygon(w, h, &quad)?;
                union_into(&mut out, &seg);
            }
            for &(cx, cy) in &poly {
                stamp_disc(&mut out, cx, cy, half);
            }
        }
        Ok(out)
    }
}

/// Keeps the greater coverage of the two masks.
fn union_into(dst: &mut Mask, src: &Mask) {
    for (d, s) in dst.data_mut().iter_mut().zip(src.data()) {
        *d = (*d).max(*s);
    }
}

/// Draws a filled, antialiased disc, for the joints and caps of a stroke.
fn stamp_disc(mask: &mut Mask, cx: f32, cy: f32, r: f32) {
    let (w, h) = (mask.width() as i64, mask.height() as i64);
    let x0 = ((cx - r).floor() as i64).max(0);
    let x1 = ((cx + r).ceil() as i64).min(w - 1);
    let y0 = ((cy - r).floor() as i64).max(0);
    let y1 = ((cy + r).ceil() as i64).min(h - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            // One pixel of feather at the rim, so a stroke does not stair-step.
            let cover = ((r - d) + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                let v = (cover * 255.0).round() as u8;
                mask.set(x, y, mask.get(x, y).max(v));
            }
        }
    }
}

/// Subdivides a cubic until it is flat to within `tolerance`, appending the
/// points after `p0` (the caller has already emitted that).
fn flatten_cubic(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    tolerance: f32,
    out: &mut Vec<(f32, f32)>,
) {
    // Flatness is how far the control points stray from the chord. The
    // textbook estimate instead measures them against the thirds of the
    // chord, which reports a straight segment whose handles rest on its
    // anchors as sharply curved and subdivides it seventeen times.
    if control_deviation(p0, p1, p2, p3) <= tolerance || out.len() > 100_000 {
        out.push(p3);
        return;
    }

    // de Casteljau split at the midpoint.
    let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let p01 = mid(p0, p1);
    let p12 = mid(p1, p2);
    let p23 = mid(p2, p3);
    let p012 = mid(p01, p12);
    let p123 = mid(p12, p23);
    let centre = mid(p012, p123);

    flatten_cubic(p0, p01, p012, centre, tolerance, out);
    flatten_cubic(centre, p123, p23, p3, tolerance, out);
}

/// The furthest either control point lies from the chord `p0`–`p3`.
fn control_deviation(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) -> f32 {
    let (cx, cy) = (p3.0 - p0.0, p3.1 - p0.1);
    let chord = (cx * cx + cy * cy).sqrt();

    // A closed loop can bring the endpoints together; with no chord to
    // measure against, fall back to the distance from the shared endpoint.
    if chord < 1e-6 {
        let d = |p: (f32, f32)| {
            let (dx, dy) = (p.0 - p0.0, p.1 - p0.1);
            (dx * dx + dy * dy).sqrt()
        };
        return d(p1).max(d(p2));
    }

    let perpendicular = |p: (f32, f32)| {
        let (dx, dy) = (p.0 - p0.0, p.1 - p0.1);
        (cx * dy - cy * dx).abs() / chord
    };
    perpendicular(p1).max(perpendicular(p2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_anchor_has_no_handles() {
        let a = Anchor::corner(3.0, 4.0);
        assert!(a.is_corner());
        assert_eq!(a.point, (3.0, 4.0));
    }

    #[test]
    fn a_smooth_anchor_mirrors_its_handles() {
        let a = Anchor::smooth(10.0, 10.0, 4.0, 0.0);
        assert_eq!(a.in_handle, (6.0, 10.0));
        assert_eq!(a.out_handle, (14.0, 10.0));
        assert!(!a.is_corner());
    }

    #[test]
    fn dragging_a_handle_keeps_the_other_mirrored() {
        let mut a = Anchor::corner(10.0, 10.0);
        a.set_out_handle_mirrored(16.0, 13.0);
        assert_eq!(a.out_handle, (16.0, 13.0));
        assert_eq!(a.in_handle, (4.0, 7.0));
    }

    #[test]
    fn a_straight_segment_flattens_to_its_endpoints() {
        // Both handles on their anchors means the segment is a line, and
        // subdividing a line adds nothing.
        let sub = SubPath::new(
            vec![Anchor::corner(0.0, 0.0), Anchor::corner(100.0, 0.0)],
            false,
        );
        let flat = sub.flatten(FLATTEN_TOLERANCE);
        assert_eq!(flat, vec![(0.0, 0.0), (100.0, 0.0)]);
    }

    #[test]
    fn a_curve_flattens_to_points_along_it() {
        let sub = SubPath::new(
            vec![
                Anchor {
                    point: (0.0, 0.0),
                    in_handle: (0.0, 0.0),
                    out_handle: (0.0, 50.0),
                },
                Anchor {
                    point: (100.0, 0.0),
                    in_handle: (100.0, 50.0),
                    out_handle: (100.0, 0.0),
                },
            ],
            false,
        );
        let flat = sub.flatten(FLATTEN_TOLERANCE);
        assert!(flat.len() > 8, "a curve needs subdividing: {}", flat.len());
        assert_eq!(flat.first().copied(), Some((0.0, 0.0)));
        assert_eq!(flat.last().copied(), Some((100.0, 0.0)));
        // The curve bulges downward; its middle should sit near y = 37.5.
        let mid = flat[flat.len() / 2];
        assert!(mid.1 > 30.0 && mid.1 < 40.0, "unexpected bulge: {mid:?}");
    }

    #[test]
    fn a_tighter_tolerance_produces_more_points() {
        let sub = SubPath::new(
            vec![
                Anchor {
                    point: (0.0, 0.0),
                    in_handle: (0.0, 0.0),
                    out_handle: (0.0, 80.0),
                },
                Anchor {
                    point: (100.0, 0.0),
                    in_handle: (100.0, 80.0),
                    out_handle: (100.0, 0.0),
                },
            ],
            false,
        );
        assert!(sub.flatten(0.05).len() > sub.flatten(2.0).len());
    }

    #[test]
    fn closing_a_subpath_adds_the_segment_back_to_the_start() {
        let open = SubPath::new(
            vec![
                Anchor::corner(0.0, 0.0),
                Anchor::corner(10.0, 0.0),
                Anchor::corner(10.0, 10.0),
            ],
            false,
        );
        let mut closed = open.clone();
        closed.closed = true;
        assert_eq!(closed.flatten(0.25).len(), open.flatten(0.25).len() + 1);
    }

    #[test]
    fn a_filled_rectangle_covers_its_interior() {
        let p = Path::rect("r", 2.0, 2.0, 6.0, 6.0);
        let m = p.fill_mask(12, 12).unwrap();
        assert_eq!(m.get(5, 5), 255, "the middle should be solid");
        assert_eq!(m.get(0, 0), 0, "outside should be clear");
    }

    #[test]
    fn an_inner_subpath_punches_a_hole() {
        // Even-odd: a ring, not a disc. This is what makes the counter of an
        // "o" come out as a hole rather than filling in.
        let mut p = Path::rect("ring", 0.0, 0.0, 20.0, 20.0);
        p.subpaths.push(SubPath::polygon(&[
            (6.0, 6.0),
            (14.0, 6.0),
            (14.0, 14.0),
            (6.0, 14.0),
        ]));
        let m = p.fill_mask(20, 20).unwrap();
        assert_eq!(m.get(2, 10), 255, "the ring itself is filled");
        assert_eq!(m.get(10, 10), 0, "the middle is a hole");
    }

    #[test]
    fn an_ellipse_is_round() {
        let p = Path::ellipse("e", 20.0, 20.0, 15.0, 15.0);
        let m = p.fill_mask(40, 40).unwrap();
        assert_eq!(m.get(20, 20), 255, "the centre is inside");
        assert_eq!(m.get(20, 7), 255, "a point just inside the top edge");
        assert_eq!(m.get(2, 2), 0, "the corner is outside a circle");
    }

    #[test]
    fn a_stroke_covers_the_line_and_not_the_interior() {
        let p = Path::rect("r", 4.0, 4.0, 12.0, 12.0);
        let m = p.stroke_mask(20, 20, 3.0).unwrap();
        assert!(m.get(10, 4) > 200, "the top edge should be inked");
        assert_eq!(m.get(10, 10), 0, "a stroke must not fill the shape");
    }

    #[test]
    fn a_stroke_fills_its_corners() {
        // The regression this guards: drawing each segment as a quad alone
        // leaves a notch at every joint, most visible on a right angle.
        let p = Path::rect("r", 5.0, 5.0, 10.0, 10.0);
        let m = p.stroke_mask(20, 20, 4.0).unwrap();
        assert!(m.get(5, 5) > 200, "the corner itself should be inked");
    }

    #[test]
    fn bounds_include_the_handles() {
        // A curve can bulge past its anchors, so bounds taken from anchors
        // alone would crop the shape when it is rasterised.
        let sub = SubPath::new(
            vec![
                Anchor {
                    point: (0.0, 0.0),
                    in_handle: (0.0, 0.0),
                    out_handle: (0.0, 60.0),
                },
                Anchor::corner(10.0, 0.0),
            ],
            false,
        );
        let p = Path {
            name: "c".into(),
            subpaths: vec![sub],
        };
        let (_, _, _, y1) = p.bounds().unwrap();
        assert!(y1 >= 60.0, "handles must count toward the bounds");
    }

    #[test]
    fn transforming_a_path_moves_every_handle_with_it() {
        let p = Path::rect("r", 0.0, 0.0, 10.0, 10.0);
        let m = crate::transform::Matrix {
            a: 2.0,
            b: 0.0,
            c: 0.0,
            d: 2.0,
            e: 5.0,
            f: 5.0,
        };
        let t = p.transformed(&m);
        let (x0, y0, x1, y1) = t.bounds().unwrap();
        assert_eq!((x0, y0, x1, y1), (5.0, 5.0, 25.0, 25.0));
    }

    #[test]
    fn scaling_a_path_stays_sharp() {
        // The point of a vector layer: enlarging transforms the geometry and
        // re-rasterises, so the edge is as crisp as at any other size.
        let small = Path::ellipse("e", 10.0, 10.0, 8.0, 8.0);
        let m = crate::transform::Matrix {
            a: 4.0,
            b: 0.0,
            c: 0.0,
            d: 4.0,
            e: 0.0,
            f: 0.0,
        };
        let big = small.transformed(&m);
        let mask = big.fill_mask(80, 80).unwrap();
        // Walk in from the left edge: the transition should take about a
        // pixel, not the several a 4x upscale of pixels would smear it over.
        let row = 40;
        let edge: Vec<u8> = (4..12).map(|x| mask.get(x, row)).collect();
        let soft = edge.iter().filter(|v| **v > 10 && **v < 245).count();
        assert!(soft <= 2, "edge should stay sharp, got {edge:?}");
    }

    #[test]
    fn pixel_bounds_are_clamped_to_the_canvas() {
        let p = Path::rect("r", -50.0, -50.0, 500.0, 500.0);
        let r = p.pixel_bounds(32, 24).unwrap();
        assert_eq!((r.x, r.y, r.w, r.h), (0, 0, 32, 24));
    }

    #[test]
    fn a_path_entirely_off_canvas_has_no_pixel_bounds() {
        let p = Path::rect("r", 500.0, 500.0, 10.0, 10.0);
        assert!(p.pixel_bounds(32, 24).is_none());
    }

    #[test]
    fn an_empty_path_rasterises_to_nothing() {
        let p = Path::new("empty");
        assert!(p.is_empty());
        let m = p.fill_mask(8, 8).unwrap();
        assert!(m.is_empty());
    }

    #[test]
    fn a_single_anchor_is_not_a_shape() {
        let p = Path {
            name: "dot".into(),
            subpaths: vec![SubPath::new(vec![Anchor::corner(4.0, 4.0)], false)],
        };
        assert_eq!(p.anchor_count(), 1);
        assert!(p.flatten(0.25).is_empty(), "one point is not a polyline");
    }

    #[test]
    fn a_path_round_trips_through_serde() {
        let p = Path::ellipse("e", 5.0, 6.0, 7.0, 8.0);
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Path>(&json).unwrap(), p);
    }
}
