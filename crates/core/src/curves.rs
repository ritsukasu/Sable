//! Tone curves.
//!
//! A curve is a short list of control points that a monotone cubic spline is
//! fitted through. Monotone matters: an ordinary cubic overshoots between
//! widely spaced points, which in a tone curve shows up as a dark halo where
//! the user asked for a smooth lift.

use crate::color::to_u8;
use serde::{Deserialize, Serialize};

/// Which channel a curve applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    #[default]
    Rgb,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::Rgb, Channel::Red, Channel::Green, Channel::Blue];

    pub fn label(self) -> &'static str {
        match self {
            Channel::Rgb => "RGB",
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
        }
    }
}

/// A tone curve: control points in `0..=255` on both axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    points: Vec<(f32, f32)>,
}

impl Default for Curve {
    fn default() -> Self {
        Self::linear()
    }
}

impl Curve {
    /// The identity curve: a straight line from black to white.
    pub fn linear() -> Self {
        Self {
            points: vec![(0.0, 0.0), (255.0, 255.0)],
        }
    }

    pub fn from_points(mut points: Vec<(f32, f32)>) -> Self {
        points.retain(|p| p.0.is_finite() && p.1.is_finite());
        if points.len() < 2 {
            return Self::linear();
        }
        let mut c = Self { points };
        c.normalise();
        c
    }

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points
    }

    pub fn is_linear(&self) -> bool {
        *self == Self::linear()
    }

    /// Sorts by x, clamps into range, and merges points that share an x.
    ///
    /// Two points with the same x would divide by zero in the spline, so this
    /// is a correctness requirement, not tidying.
    fn normalise(&mut self) {
        for p in &mut self.points {
            p.0 = p.0.clamp(0.0, 255.0);
            p.1 = p.1.clamp(0.0, 255.0);
        }
        self.points
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        self.points.dedup_by(|a, b| (a.0 - b.0).abs() < 0.5);
        if self.points.len() < 2 {
            *self = Self::linear();
        }
    }

    /// Adds a control point and returns its index.
    pub fn add_point(&mut self, x: f32, y: f32) -> usize {
        self.points.push((x, y));
        self.normalise();
        self.points
            .iter()
            .position(|p| (p.0 - x.clamp(0.0, 255.0)).abs() < 0.6)
            .unwrap_or(0)
    }

    /// Moves a control point. The two end points keep their x so the curve
    /// always spans the full range.
    pub fn move_point(&mut self, index: usize, x: f32, y: f32) {
        let last = self.points.len() - 1;
        if index > last {
            return;
        }
        let new_x = if index == 0 {
            0.0
        } else if index == last {
            255.0
        } else {
            x
        };
        self.points[index] = (new_x, y.clamp(0.0, 255.0));
        self.normalise();
    }

    /// Removes a control point. The ends cannot be removed.
    pub fn remove_point(&mut self, index: usize) {
        if index == 0 || index + 1 >= self.points.len() || self.points.len() <= 2 {
            return;
        }
        self.points.remove(index);
    }

    /// Builds the 256-entry lookup table for this curve.
    pub fn lut(&self) -> [u8; 256] {
        let mut out = [0u8; 256];
        let p = &self.points;
        let n = p.len();

        // Fritsch-Carlson monotone cubic: secant slopes, then tangents limited
        // so the interpolant cannot overshoot between points.
        let mut secant = vec![0.0f32; n - 1];
        for i in 0..n - 1 {
            let dx = p[i + 1].0 - p[i].0;
            secant[i] = if dx.abs() < f32::EPSILON {
                0.0
            } else {
                (p[i + 1].1 - p[i].1) / dx
            };
        }
        let mut tangent = vec![0.0f32; n];
        tangent[0] = secant[0];
        tangent[n - 1] = secant[n - 2];
        for i in 1..n - 1 {
            tangent[i] = if secant[i - 1] * secant[i] <= 0.0 {
                // A local extremum: a flat tangent keeps the curve monotone.
                0.0
            } else {
                (secant[i - 1] + secant[i]) / 2.0
            };
        }
        for i in 0..n - 1 {
            if secant[i].abs() < f32::EPSILON {
                tangent[i] = 0.0;
                tangent[i + 1] = 0.0;
                continue;
            }
            let a = tangent[i] / secant[i];
            let b = tangent[i + 1] / secant[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                tangent[i] = t * a * secant[i];
                tangent[i + 1] = t * b * secant[i];
            }
        }

        for (v, slot) in out.iter_mut().enumerate() {
            let x = v as f32;
            let y = if x <= p[0].0 {
                p[0].1
            } else if x >= p[n - 1].0 {
                p[n - 1].1
            } else {
                let i = p
                    .windows(2)
                    .position(|w| x >= w[0].0 && x <= w[1].0)
                    .unwrap_or(0);
                let h = p[i + 1].0 - p[i].0;
                let t = (x - p[i].0) / h;
                let (t2, t3) = (t * t, t * t * t);
                // Hermite basis.
                (2.0 * t3 - 3.0 * t2 + 1.0) * p[i].1
                    + (t3 - 2.0 * t2 + t) * h * tangent[i]
                    + (-2.0 * t3 + 3.0 * t2) * p[i + 1].1
                    + (t3 - t2) * h * tangent[i + 1]
            };
            *slot = to_u8(y);
        }
        out
    }
}

/// A full Curves adjustment: one curve per channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Curves {
    // An untouched channel is the identity, so leave it out of the
    // serialized form: scripts and project files stay readable.
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub rgb: Curve,
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub red: Curve,
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub green: Curve,
    #[serde(default, skip_serializing_if = "Curve::is_linear")]
    pub blue: Curve,
}

impl Curves {
    /// A Curves adjustment that shapes the composite channel and leaves the
    /// three colour channels alone.
    pub fn from_rgb(rgb: Curve) -> Self {
        Self {
            rgb,
            ..Self::default()
        }
    }

    pub fn curve(&self, c: Channel) -> &Curve {
        match c {
            Channel::Rgb => &self.rgb,
            Channel::Red => &self.red,
            Channel::Green => &self.green,
            Channel::Blue => &self.blue,
        }
    }

    pub fn curve_mut(&mut self, c: Channel) -> &mut Curve {
        match c {
            Channel::Rgb => &mut self.rgb,
            Channel::Red => &mut self.red,
            Channel::Green => &mut self.green,
            Channel::Blue => &mut self.blue,
        }
    }

    pub fn is_identity(&self) -> bool {
        self.rgb.is_linear()
            && self.red.is_linear()
            && self.green.is_linear()
            && self.blue.is_linear()
    }

    /// Composes the per-channel curve with the master curve into one table per
    /// channel, so applying it costs three lookups per pixel.
    pub fn tables(&self) -> [[u8; 256]; 3] {
        let master = self.rgb.lut();
        let per = [self.red.lut(), self.green.lut(), self.blue.lut()];
        let mut out = [[0u8; 256]; 3];
        for c in 0..3 {
            for v in 0..256 {
                // Photoshop runs the per-channel curve first, then the master.
                out[c][v] = master[per[c][v] as usize];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_curve_is_the_identity() {
        let lut = Curve::linear().lut();
        for v in 0..=255u8 {
            assert_eq!(lut[v as usize], v, "linear curve changed {v}");
        }
    }

    #[test]
    fn identity_curves_leave_every_channel_alone() {
        let c = Curves::default();
        assert!(c.is_identity());
        for table in c.tables() {
            for (v, mapped) in table.iter().enumerate() {
                assert_eq!(*mapped, v as u8);
            }
        }
    }

    #[test]
    fn a_lifted_midpoint_brightens_mid_tones_and_keeps_the_ends() {
        let c = Curve::from_points(vec![(0.0, 0.0), (128.0, 180.0), (255.0, 255.0)]);
        let lut = c.lut();
        assert_eq!(lut[0], 0);
        assert_eq!(lut[255], 255);
        assert!(
            lut[128] >= 178 && lut[128] <= 182,
            "midpoint landed at {}",
            lut[128]
        );
    }

    #[test]
    fn the_curve_never_goes_backwards() {
        // The monotone fit is the whole point: an ordinary spline overshoots
        // here and the output would dip, showing as a halo in the image.
        let c = Curve::from_points(vec![
            (0.0, 0.0),
            (40.0, 10.0),
            (60.0, 200.0),
            (200.0, 210.0),
            (255.0, 255.0),
        ]);
        let lut = c.lut();
        for v in 1..256 {
            assert!(
                lut[v] >= lut[v - 1],
                "curve dipped at {v}: {} after {}",
                lut[v],
                lut[v - 1]
            );
        }
    }

    #[test]
    fn an_s_curve_adds_contrast() {
        let c = Curve::from_points(vec![
            (0.0, 0.0),
            (64.0, 40.0),
            (192.0, 215.0),
            (255.0, 255.0),
        ]);
        let lut = c.lut();
        assert!(lut[64] < 64, "shadows should be pushed down");
        assert!(lut[192] > 192, "highlights should be pulled up");
    }

    #[test]
    fn points_at_the_same_x_cannot_divide_by_zero() {
        let c = Curve::from_points(vec![
            (0.0, 0.0),
            (128.0, 10.0),
            (128.0, 250.0),
            (255.0, 255.0),
        ]);
        let lut = c.lut();
        // A duplicated x must not make the curve double back on itself.
        assert!(
            lut.windows(2).all(|w| w[0] <= w[1]),
            "the lookup table should never decrease"
        );
        assert_eq!(lut[0], 0);
        assert_eq!(lut[255], 255);
    }

    #[test]
    fn a_curve_needs_at_least_two_points() {
        assert_eq!(Curve::from_points(vec![]), Curve::linear());
        assert_eq!(Curve::from_points(vec![(5.0, 5.0)]), Curve::linear());
    }

    #[test]
    fn out_of_range_and_unsorted_points_are_normalised() {
        let c = Curve::from_points(vec![(300.0, -40.0), (10.0, 900.0), (-5.0, 5.0)]);
        let p = c.points();
        assert!(
            p.windows(2).all(|w| w[0].0 < w[1].0),
            "points must be sorted: {p:?}"
        );
        assert!(p
            .iter()
            .all(|q| (0.0..=255.0).contains(&q.0) && (0.0..=255.0).contains(&q.1)));
    }

    #[test]
    fn the_end_points_keep_their_x_when_moved() {
        let mut c = Curve::linear();
        c.move_point(0, 90.0, 30.0);
        assert_eq!(c.points()[0].0, 0.0, "the black end must stay at x=0");
        assert_eq!(c.points()[0].1, 30.0);
        let last = c.points().len() - 1;
        c.move_point(last, 10.0, 200.0);
        assert_eq!(
            c.points()[last].0,
            255.0,
            "the white end must stay at x=255"
        );
    }

    #[test]
    fn the_end_points_cannot_be_removed() {
        let mut c = Curve::from_points(vec![(0.0, 0.0), (100.0, 120.0), (255.0, 255.0)]);
        c.remove_point(0);
        c.remove_point(2);
        assert_eq!(c.points().len(), 3);
        c.remove_point(1);
        assert_eq!(c.points().len(), 2, "an interior point can be removed");
    }

    #[test]
    fn adding_a_point_returns_where_it_landed() {
        let mut c = Curve::linear();
        let i = c.add_point(128.0, 200.0);
        assert_eq!(c.points()[i], (128.0, 200.0));
        assert_eq!(c.points().len(), 3);
    }

    #[test]
    fn per_channel_curves_compose_with_the_master() {
        let c = Curves {
            red: Curve::from_points(vec![(0.0, 0.0), (255.0, 128.0)]),
            rgb: Curve::from_points(vec![(0.0, 0.0), (255.0, 255.0)]),
            ..Curves::default()
        };
        let t = c.tables();
        assert!(
            t[0][255] <= 130,
            "the red curve should halve white, got {}",
            t[0][255]
        );
        assert_eq!(t[1][255], 255, "green is untouched");
        assert!(!c.is_identity());
    }
}
