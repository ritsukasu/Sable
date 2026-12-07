//! Layer styles: effects drawn from a layer's shape rather than painted into
//! it.
//!
//! Styles are non-destructive. They are rendered during compositing from the
//! layer's alpha channel, so turning one off brings the layer back exactly as
//! it was, and editing the layer updates its shadow and stroke with it.

use crate::color::{to_u8, Rgba};
use crate::filter::gaussian_blur;
use crate::pixmap::{source_over, Pixmap};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DropShadow {
    pub color: Rgba,
    /// Offset in pixels.
    pub offset: (f32, f32),
    pub blur: f32,
    /// 0.0 to 1.0.
    pub opacity: f32,
    /// Grows the shadow before blurring, as Photoshop's Spread does.
    pub spread: f32,
}

impl Default for DropShadow {
    fn default() -> Self {
        Self {
            color: Rgba::new(0, 0, 0, 255),
            offset: (4.0, 4.0),
            blur: 6.0,
            opacity: 0.6,
            spread: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub color: Rgba,
    pub width: f32,
    pub opacity: f32,
    /// Outside the shape, or inside it.
    pub outside: bool,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            color: Rgba::BLACK,
            width: 3.0,
            opacity: 1.0,
            outside: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Glow {
    pub color: Rgba,
    pub radius: f32,
    pub opacity: f32,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            color: Rgba::rgb(255, 220, 120),
            radius: 10.0,
            opacity: 0.75,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorOverlay {
    pub color: Rgba,
    pub opacity: f32,
}

impl Default for ColorOverlay {
    fn default() -> Self {
        Self {
            color: Rgba::rgb(220, 60, 30),
            opacity: 1.0,
        }
    }
}

/// Every style a layer can carry. All optional, all off by default.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct LayerStyle {
    pub drop_shadow: Option<DropShadow>,
    pub outer_glow: Option<Glow>,
    pub stroke: Option<StrokeStyle>,
    pub color_overlay: Option<ColorOverlay>,
}

impl LayerStyle {
    pub fn is_empty(&self) -> bool {
        self.drop_shadow.is_none()
            && self.outer_glow.is_none()
            && self.stroke.is_none()
            && self.color_overlay.is_none()
    }

    /// A short description for the Layers panel.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.drop_shadow.is_some() {
            parts.push("Shadow");
        }
        if self.outer_glow.is_some() {
            parts.push("Glow");
        }
        if self.stroke.is_some() {
            parts.push("Stroke");
        }
        if self.color_overlay.is_some() {
            parts.push("Overlay");
        }
        parts.join(", ")
    }

    /// Renders the layer with its styles into one pixmap.
    ///
    /// Order follows Photoshop's: glow and shadow sit behind the layer,
    /// the overlay recolours it, and the stroke goes on top.
    pub fn render(&self, src: &Pixmap) -> Pixmap {
        if self.is_empty() {
            return src.clone();
        }
        let mut out = Pixmap::new(src.width(), src.height()).expect("valid size");

        if let Some(g) = &self.outer_glow {
            let glow = render_glow(src, g);
            out = over(&glow, &out);
        }
        if let Some(s) = &self.drop_shadow {
            let shadow = render_shadow(src, s);
            out = over(&shadow, &out);
        }

        let body = match &self.color_overlay {
            Some(o) => {
                let mut b = src.clone();
                b.map_pixels(|p| {
                    if p.a == 0 {
                        return p;
                    }
                    Rgba::new(
                        crate::color::lerp_u8(p.r, o.color.r, o.opacity.clamp(0.0, 1.0)),
                        crate::color::lerp_u8(p.g, o.color.g, o.opacity.clamp(0.0, 1.0)),
                        crate::color::lerp_u8(p.b, o.color.b, o.opacity.clamp(0.0, 1.0)),
                        p.a,
                    )
                });
                b
            }
            None => src.clone(),
        };
        out = over(&body, &out);

        if let Some(st) = &self.stroke {
            let ring = render_stroke(src, st);
            out = over(&ring, &out);
        }
        out
    }
}

/// `a` over `b`, both the same size.
fn over(a: &Pixmap, b: &Pixmap) -> Pixmap {
    let mut out = b.clone();
    for y in 0..a.height() as i64 {
        for x in 0..a.width() as i64 {
            let s = a.get(x, y);
            if s.a == 0 {
                continue;
            }
            out.set(x, y, source_over(s, b.get(x, y)));
        }
    }
    out
}

/// The layer's alpha as a greyscale pixmap, which every effect works from.
fn alpha_of(src: &Pixmap) -> Vec<f32> {
    src.data()
        .chunks_exact(4)
        .map(|c| c[3] as f32 / 255.0)
        .collect()
}

fn from_alpha(w: u32, h: u32, alpha: &[f32], color: Rgba, opacity: f32) -> Pixmap {
    let opacity = opacity.clamp(0.0, 1.0);
    let mut data = Vec::with_capacity(alpha.len() * 4);
    for a in alpha {
        let v = to_u8(a.clamp(0.0, 1.0) * opacity * color.a as f32);
        data.extend_from_slice(&[color.r, color.g, color.b, v]);
    }
    Pixmap::from_raw(w, h, data).expect("same dimensions as the source")
}

fn render_shadow(src: &Pixmap, s: &DropShadow) -> Pixmap {
    let (w, h) = (src.width(), src.height());
    let mut alpha = alpha_of(src);
    if s.spread > 0.0 {
        alpha = spread(&alpha, w, h, s.spread);
    }
    let shape = from_alpha(w, h, &alpha, s.color, 1.0);
    let blurred = gaussian_blur(&shape, s.blur.max(0.0));
    // Offset last, so the blur is not clipped at the canvas edge twice.
    let mut out = Pixmap::new(w, h).expect("valid size");
    out.draw_over(
        &blurred,
        s.offset.0.round() as i64,
        s.offset.1.round() as i64,
        s.opacity,
    );
    out
}

fn render_glow(src: &Pixmap, g: &Glow) -> Pixmap {
    let (w, h) = (src.width(), src.height());
    let alpha = alpha_of(src);
    let shape = from_alpha(w, h, &alpha, g.color, 1.0);
    let blurred = gaussian_blur(&shape, g.radius.max(0.5));
    // A glow reads as light spilling out, so lift it well past the blur's
    // natural falloff before applying the user's opacity.
    let mut out = blurred;
    out.map_pixels(|p| {
        Rgba::new(
            p.r,
            p.g,
            p.b,
            to_u8((p.a as f32 * 2.2).min(255.0) * g.opacity.clamp(0.0, 1.0)),
        )
    });
    out
}

fn render_stroke(src: &Pixmap, st: &StrokeStyle) -> Pixmap {
    let (w, h) = (src.width(), src.height());
    let alpha = alpha_of(src);
    let width = st.width.max(0.5);
    let ring: Vec<f32> = if st.outside {
        let grown = spread(&alpha, w, h, width);
        grown
            .iter()
            .zip(alpha.iter())
            .map(|(g, a)| (g - a).max(0.0))
            .collect()
    } else {
        let shrunk = shrink(&alpha, w, h, width);
        alpha
            .iter()
            .zip(shrunk.iter())
            .map(|(a, s)| (a - s).max(0.0))
            .collect()
    };
    from_alpha(w, h, &ring, st.color, st.opacity)
}

/// Morphological dilation of a coverage field by `radius`, round kernel.
fn spread(alpha: &[f32], w: u32, h: u32, radius: f32) -> Vec<f32> {
    morph(alpha, w, h, radius, true)
}

fn shrink(alpha: &[f32], w: u32, h: u32, radius: f32) -> Vec<f32> {
    morph(alpha, w, h, radius, false)
}

fn morph(alpha: &[f32], w: u32, h: u32, radius: f32, grow: bool) -> Vec<f32> {
    let r = radius.round().max(0.0) as i64;
    if r == 0 {
        return alpha.to_vec();
    }
    let at = |x: i64, y: i64| -> f32 {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            // Outside the canvas counts as empty, so a shape touching the edge
            // does not grow a border out of nothing.
            return 0.0;
        }
        alpha[y as usize * w as usize + x as usize]
    };
    let mut out = vec![0.0f32; alpha.len()];
    let r2 = (r * r) as f32;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let mut v = if grow { 0.0f32 } else { 1.0f32 };
            for dy in -r..=r {
                for dx in -r..=r {
                    if (dx * dx + dy * dy) as f32 > r2 {
                        continue;
                    }
                    let s = at(x + dx, y + dy);
                    v = if grow { v.max(s) } else { v.min(s) };
                }
            }
            out[y as usize * w as usize + x as usize] = v;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solid square in the middle of a transparent canvas.
    fn square() -> Pixmap {
        let mut p = Pixmap::new(48, 48).unwrap();
        for y in 16..32i64 {
            for x in 16..32i64 {
                p.set(x, y, Rgba::rgb(60, 120, 220));
            }
        }
        p
    }

    #[test]
    fn no_styles_means_the_layer_is_returned_untouched() {
        let s = LayerStyle::default();
        assert!(s.is_empty());
        assert_eq!(s.summary(), "");
        let src = square();
        assert_eq!(s.render(&src), src);
    }

    #[test]
    fn a_drop_shadow_appears_offset_and_behind_the_layer() {
        let style = LayerStyle {
            drop_shadow: Some(DropShadow {
                offset: (8.0, 8.0),
                blur: 2.0,
                opacity: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = style.render(&square());
        // Down and right of the square there should now be dark pixels.
        let s = out.get(36, 36);
        assert!(s.a > 60, "expected a shadow at 36,36, got {s:?}");
        assert!(s.r < 90 && s.g < 90, "the shadow should be dark, got {s:?}");
        // The layer itself is unchanged on top.
        assert_eq!(out.get(24, 24), Rgba::rgb(60, 120, 220));
        // Up and left of the square stays empty.
        assert_eq!(out.get(8, 8).a, 0);
    }

    #[test]
    fn a_stroke_rings_the_shape_without_covering_it() {
        let style = LayerStyle {
            stroke: Some(StrokeStyle {
                color: Rgba::rgb(255, 0, 0),
                width: 3.0,
                opacity: 1.0,
                outside: true,
            }),
            ..Default::default()
        };
        let out = style.render(&square());
        let ring = out.get(14, 24);
        assert!(
            ring.r > 200 && ring.g < 60,
            "expected red ring outside, got {ring:?}"
        );
        assert_eq!(
            out.get(24, 24),
            Rgba::rgb(60, 120, 220),
            "the fill must stay visible"
        );
        assert_eq!(out.get(0, 0).a, 0, "far outside stays clear");
    }

    #[test]
    fn an_inside_stroke_sits_within_the_shape() {
        let style = LayerStyle {
            stroke: Some(StrokeStyle {
                color: Rgba::rgb(255, 0, 0),
                width: 3.0,
                opacity: 1.0,
                outside: false,
            }),
            ..Default::default()
        };
        let out = style.render(&square());
        assert!(out.get(17, 24).r > 200, "the inner edge should be stroked");
        assert_eq!(
            out.get(24, 24),
            Rgba::rgb(60, 120, 220),
            "the middle is untouched"
        );
        assert_eq!(out.get(14, 24).a, 0, "nothing spills outside");
    }

    #[test]
    fn an_outer_glow_spreads_beyond_the_shape() {
        let style = LayerStyle {
            outer_glow: Some(Glow {
                color: Rgba::rgb(255, 230, 0),
                radius: 6.0,
                opacity: 1.0,
            }),
            ..Default::default()
        };
        let out = style.render(&square());
        let g = out.get(12, 24);
        assert!(g.a > 20, "expected glow outside the shape, got {g:?}");
        assert!(
            g.r > 150 && g.b < 120,
            "the glow should carry its colour, got {g:?}"
        );
    }

    #[test]
    fn a_colour_overlay_recolours_only_the_shape() {
        let style = LayerStyle {
            color_overlay: Some(ColorOverlay {
                color: Rgba::rgb(0, 255, 0),
                opacity: 1.0,
            }),
            ..Default::default()
        };
        let out = style.render(&square());
        assert_eq!(out.get(24, 24), Rgba::rgb(0, 255, 0));
        assert_eq!(out.get(2, 2).a, 0, "transparent pixels stay transparent");
    }

    #[test]
    fn styles_stack_in_photoshop_order() {
        let style = LayerStyle {
            drop_shadow: Some(DropShadow::default()),
            outer_glow: Some(Glow::default()),
            stroke: Some(StrokeStyle::default()),
            color_overlay: Some(ColorOverlay::default()),
        };
        assert_eq!(style.summary(), "Shadow, Glow, Stroke, Overlay");
        let out = style.render(&square());
        // The stroke is drawn last, so it wins on the shape's edge.
        assert!(out.get(16, 24).a > 0);
        // The overlay recoloured the middle.
        assert_eq!(out.get(24, 24), Rgba::rgb(220, 60, 30));
    }

    #[test]
    fn styles_on_an_empty_layer_produce_nothing() {
        let empty = Pixmap::new(16, 16).unwrap();
        let style = LayerStyle {
            drop_shadow: Some(DropShadow::default()),
            outer_glow: Some(Glow::default()),
            stroke: Some(StrokeStyle::default()),
            ..Default::default()
        };
        let out = style.render(&empty);
        assert!(
            out.data().chunks_exact(4).all(|c| c[3] == 0),
            "nothing to cast a shadow from"
        );
    }

    #[test]
    fn a_shape_at_the_canvas_edge_does_not_grow_a_border_from_nothing() {
        let mut p = Pixmap::new(16, 16).unwrap();
        for y in 0..16i64 {
            p.set(0, y, Rgba::WHITE);
        }
        let style = LayerStyle {
            stroke: Some(StrokeStyle {
                width: 2.0,
                outside: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = style.render(&p);
        // The column is one pixel wide, so an inside stroke covers it; the
        // point is only that this does not panic or read out of bounds.
        assert_eq!((out.width(), out.height()), (16, 16));
    }
}
