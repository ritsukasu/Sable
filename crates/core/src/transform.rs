//! Free Transform: scale, rotate, skew and move layer pixels.
//!
//! The transform is resampled by walking the *destination* and mapping each
//! pixel back through the inverse matrix. Forward mapping leaves holes
//! wherever the transform stretches, which is the classic way a rotate comes
//! out full of gaps.

use crate::color::{to_u8, Rgba};
use crate::pixmap::Pixmap;
use serde::{Deserialize, Serialize};

/// An affine transform around a pivot, in document coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// The point the rotation and scale happen around.
    pub pivot: (f32, f32),
    pub scale: (f32, f32),
    /// Degrees, clockwise.
    pub rotation: f32,
    /// Shear, in degrees.
    pub skew: (f32, f32),
    pub translate: (f32, f32),
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            pivot: (0.0, 0.0),
            scale: (1.0, 1.0),
            rotation: 0.0,
            skew: (0.0, 0.0),
            translate: (0.0, 0.0),
        }
    }
}

/// A 2x3 affine matrix, row-major: `[a, c, e, b, d, f]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// `self` followed by `next`.
    ///
    /// Order matters: this is the matrix that applies `self` to a point and
    /// then `next` to the result, which is what accumulating successive
    /// transforms on a smart object needs.
    pub fn then(&self, next: &Matrix) -> Matrix {
        Matrix {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    pub fn determinant(&self) -> f32 {
        self.a * self.d - self.b * self.c
    }

    /// The inverse, or `None` when the transform collapses the image to a
    /// line or a point (a zero scale), which cannot be undone.
    pub fn inverse(&self) -> Option<Matrix> {
        let det = self.determinant();
        if det.abs() < 1e-9 {
            return None;
        }
        let inv = 1.0 / det;
        Some(Matrix {
            a: self.d * inv,
            b: -self.b * inv,
            c: -self.c * inv,
            d: self.a * inv,
            e: (self.c * self.f - self.d * self.e) * inv,
            f: (self.b * self.e - self.a * self.f) * inv,
        })
    }
}

impl Transform {
    pub fn is_identity(&self) -> bool {
        self.scale == (1.0, 1.0)
            && self.rotation == 0.0
            && self.skew == (0.0, 0.0)
            && self.translate == (0.0, 0.0)
    }

    /// Builds the forward matrix: translate to the pivot, skew, scale, rotate,
    /// translate back, then move.
    pub fn matrix(&self) -> Matrix {
        let r = self.rotation.to_radians();
        let (sin, cos) = (r.sin(), r.cos());
        let (kx, ky) = (
            self.skew.0.to_radians().tan(),
            self.skew.1.to_radians().tan(),
        );
        let (sx, sy) = self.scale;

        // Scale then skew.
        let (m00, m01) = (sx, sy * kx);
        let (m10, m11) = (sx * ky, sy);
        // Then rotate.
        let a = cos * m00 - sin * m10;
        let c = cos * m01 - sin * m11;
        let b = sin * m00 + cos * m10;
        let d = sin * m01 + cos * m11;

        let (px, py) = self.pivot;
        let e = px + self.translate.0 - (a * px + c * py);
        let f = py + self.translate.1 - (b * px + d * py);
        Matrix { a, b, c, d, e, f }
    }

    /// Where the four corners of `(w, h)` land.
    pub fn corners(&self, w: f32, h: f32) -> [(f32, f32); 4] {
        let m = self.matrix();
        [
            m.apply(0.0, 0.0),
            m.apply(w, 0.0),
            m.apply(w, h),
            m.apply(0.0, h),
        ]
    }
}

/// Resamples `src` through `t` into a pixmap of the same size.
///
/// Bilinear sampling on premultiplied alpha: sampling straight alpha drags the
/// colour of transparent pixels into the edge and leaves a dark fringe.
pub fn transform_pixmap(src: &Pixmap, t: &Transform) -> Pixmap {
    transform_pixmap_by(src, &t.matrix())
}

/// Resamples `src` through an arbitrary matrix.
///
/// Smart objects need this: they keep one matrix that accumulates every
/// transform, and re-render from the untouched source each time, so repeated
/// scaling never compounds the blur.
pub fn transform_pixmap_by(src: &Pixmap, m: &Matrix) -> Pixmap {
    let (w, h) = (src.width(), src.height());
    let mut out = Pixmap::new(w, h).expect("same size as a valid source");
    let Some(inv) = m.inverse() else {
        // A zero scale maps everything to nothing; an empty layer is the
        // honest result rather than a panic.
        return out;
    };
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let (sx, sy) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
            let p = sample_bilinear(src, sx - 0.5, sy - 0.5);
            if p.a > 0 {
                out.set(x, y, p);
            }
        }
    }
    out
}

/// Bilinear sample at a fractional position. Outside the source it returns
/// transparency, so a rotated layer has clean edges.
pub fn sample_bilinear(src: &Pixmap, x: f32, y: f32) -> Rgba {
    if x < -1.0 || y < -1.0 || x > src.width() as f32 || y > src.height() as f32 {
        return Rgba::TRANSPARENT;
    }
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let mut acc = [0.0f32; 4];
    for (dx, dy, wgt) in [
        (0, 0, (1.0 - tx) * (1.0 - ty)),
        (1, 0, tx * (1.0 - ty)),
        (0, 1, (1.0 - tx) * ty),
        (1, 1, tx * ty),
    ] {
        if wgt <= 0.0 {
            continue;
        }
        let p = src.get(x0 + dx, y0 + dy);
        let a = p.a as f32 / 255.0 * wgt;
        acc[0] += p.r as f32 * a;
        acc[1] += p.g as f32 * a;
        acc[2] += p.b as f32 * a;
        acc[3] += a;
    }
    if acc[3] <= 1e-6 {
        return Rgba::TRANSPARENT;
    }
    Rgba::new(
        to_u8(acc[0] / acc[3]),
        to_u8(acc[1] / acc[3]),
        to_u8(acc[2] / acc[3]),
        to_u8(acc[3] * 255.0),
    )
}

#[cfg(test)]
mod tests {

    #[test]
    fn composing_two_matrices_applies_them_in_order() {
        let scale = Matrix {
            a: 2.0,
            b: 0.0,
            c: 0.0,
            d: 2.0,
            e: 0.0,
            f: 0.0,
        };
        let shift = Matrix {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 10.0,
            f: 5.0,
        };
        // Scale then shift: the shift is not scaled.
        let m = scale.then(&shift);
        assert_eq!(m.apply(3.0, 4.0), (16.0, 13.0));
        // Shift then scale: the shift is scaled too.
        let m = shift.then(&scale);
        assert_eq!(m.apply(3.0, 4.0), (26.0, 18.0));
    }

    #[test]
    fn composing_with_the_identity_changes_nothing() {
        let m = Matrix {
            a: 1.5,
            b: 0.25,
            c: -0.5,
            d: 2.0,
            e: 7.0,
            f: -3.0,
        };
        assert_eq!(m.then(&Matrix::IDENTITY), m);
        assert_eq!(Matrix::IDENTITY.then(&m), m);
    }

    #[test]
    fn composing_a_matrix_with_its_inverse_gives_the_identity() {
        let m = Matrix {
            a: 1.5,
            b: 0.25,
            c: -0.5,
            d: 2.0,
            e: 7.0,
            f: -3.0,
        };
        let back = m.then(&m.inverse().unwrap());
        for (got, want) in [
            (back.a, 1.0),
            (back.b, 0.0),
            (back.c, 0.0),
            (back.d, 1.0),
            (back.e, 0.0),
            (back.f, 0.0),
        ] {
            assert!((got - want).abs() < 1e-4, "{got} should be {want}");
        }
    }
    use super::*;

    fn dot(w: u32, h: u32, x: i64, y: i64) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        p.set(x, y, Rgba::WHITE);
        p
    }

    #[test]
    fn the_identity_transform_leaves_the_image_alone() {
        let src = Pixmap::filled(8, 8, Rgba::rgb(10, 20, 30)).unwrap();
        let t = Transform::default();
        assert!(t.is_identity());
        assert_eq!(transform_pixmap(&src, &t), src);
    }

    #[test]
    fn the_matrix_inverse_round_trips_a_point() {
        let t = Transform {
            pivot: (20.0, 15.0),
            scale: (1.7, 0.6),
            rotation: 37.0,
            skew: (12.0, -5.0),
            translate: (9.0, -4.0),
        };
        let m = t.matrix();
        let inv = m.inverse().expect("invertible");
        let (x, y) = m.apply(11.0, 23.0);
        let (bx, by) = inv.apply(x, y);
        assert!(
            (bx - 11.0).abs() < 0.01 && (by - 23.0).abs() < 0.01,
            "got {bx}, {by}"
        );
    }

    #[test]
    fn a_zero_scale_has_no_inverse_and_yields_an_empty_layer() {
        let t = Transform {
            scale: (0.0, 1.0),
            ..Default::default()
        };
        assert!(t.matrix().inverse().is_none());
        let out = transform_pixmap(&Pixmap::filled(4, 4, Rgba::WHITE).unwrap(), &t);
        assert!(out.data().chunks_exact(4).all(|c| c[3] == 0));
    }

    #[test]
    fn translation_moves_pixels_by_whole_steps_exactly() {
        let src = dot(16, 16, 4, 4);
        let t = Transform {
            translate: (3.0, 2.0),
            ..Default::default()
        };
        let out = transform_pixmap(&src, &t);
        assert_eq!(out.get(7, 6), Rgba::WHITE);
        assert_eq!(out.get(4, 4).a, 0);
    }

    #[test]
    fn a_quarter_turn_matches_the_integer_rotation() {
        // Rotating 90 degrees about the centre should agree with the exact
        // integer rotate, which is the cheap path the Image menu uses.
        let mut src = Pixmap::new(9, 9).unwrap();
        src.set(1, 4, Rgba::WHITE);
        let t = Transform {
            pivot: (4.5, 4.5),
            rotation: 90.0,
            ..Default::default()
        };
        let out = transform_pixmap(&src, &t);
        let exact = src.rotated_quarter(1);
        // The resampler may spread one pixel over two; check the bright spot
        // is where the exact rotation puts it.
        let (mut bx, mut by, mut best) = (0i64, 0i64, 0u8);
        for y in 0..9i64 {
            for x in 0..9i64 {
                if out.get(x, y).a > best {
                    best = out.get(x, y).a;
                    bx = x;
                    by = y;
                }
            }
        }
        assert_eq!(
            exact.get(bx, by).a,
            255,
            "brightest pixel at {bx},{by} disagrees"
        );
    }

    #[test]
    fn scaling_up_keeps_a_flat_colour_flat() {
        let src = Pixmap::filled(16, 16, Rgba::rgb(90, 140, 210)).unwrap();
        let t = Transform {
            pivot: (8.0, 8.0),
            scale: (1.5, 1.5),
            ..Default::default()
        };
        let out = transform_pixmap(&src, &t);
        let c = out.get(8, 8);
        assert_eq!(
            (c.r, c.g, c.b),
            (90, 140, 210),
            "flat colour drifted to {c:?}"
        );
    }

    #[test]
    fn rotation_does_not_leave_holes() {
        let src = Pixmap::filled(32, 32, Rgba::WHITE).unwrap();
        let t = Transform {
            pivot: (16.0, 16.0),
            rotation: 30.0,
            ..Default::default()
        };
        let out = transform_pixmap(&src, &t);
        // Well inside the rotated square every pixel must be covered.
        for y in 14..19i64 {
            for x in 14..19i64 {
                assert!(out.get(x, y).a > 250, "hole at {x},{y}");
            }
        }
    }

    #[test]
    fn rotation_does_not_fringe_the_edge_dark() {
        // Sampling straight alpha would pull black out of the transparent
        // surround and ring the shape with grey.
        let src = Pixmap::filled(24, 24, Rgba::rgb(255, 40, 40)).unwrap();
        let t = Transform {
            pivot: (12.0, 12.0),
            rotation: 20.0,
            ..Default::default()
        };
        let out = transform_pixmap(&src, &t);
        for y in 0..24i64 {
            for x in 0..24i64 {
                let p = out.get(x, y);
                if p.a > 10 {
                    assert!(p.r > 200 && p.g < 90, "edge pixel {x},{y} fringed to {p:?}");
                }
            }
        }
    }

    #[test]
    fn corners_report_where_the_box_lands() {
        let t = Transform {
            scale: (2.0, 2.0),
            ..Default::default()
        };
        let c = t.corners(10.0, 10.0);
        assert_eq!(c[0], (0.0, 0.0));
        assert_eq!(c[2], (20.0, 20.0));
    }

    #[test]
    fn sampling_outside_the_source_is_transparent() {
        let src = Pixmap::filled(4, 4, Rgba::WHITE).unwrap();
        assert_eq!(sample_bilinear(&src, -50.0, 0.0), Rgba::TRANSPARENT);
        assert_eq!(sample_bilinear(&src, 0.0, 99.0), Rgba::TRANSPARENT);
    }
}
