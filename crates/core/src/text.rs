//! The type tool: laying out and rasterising text into a layer.
//!
//! The engine does not own a font. Callers pass the font's bytes, because the
//! desktop app reads the user's installed fonts while the command-line tool
//! and the tests use whatever they are given. Keeping the bytes at the edge
//! means the engine has no file access and no platform font code in it.

use crate::color::{to_u8, Rgba};
use crate::pixmap::Pixmap;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TextError {
    #[error("the font data could not be parsed")]
    BadFont,
    #[error("the text is empty")]
    Empty,
    #[error("the text does not fit in an image of a workable size")]
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub const ALL: [TextAlign; 3] = [TextAlign::Left, TextAlign::Center, TextAlign::Right];

    pub fn label(self) -> &'static str {
        match self {
            TextAlign::Left => "Left",
            TextAlign::Center => "Centre",
            TextAlign::Right => "Right",
        }
    }
}

/// What a live text layer remembers, so the words stay editable instead of
/// being baked into pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayer {
    pub spec: TextSpec,
    /// The font family it was set in. The pixels are cached on the layer, so
    /// a machine without this font still shows the text; only editing needs it.
    pub font: String,
    /// The point that was clicked: the start of the first baseline. Editing
    /// re-lays the text out from here, so a longer string grows where the
    /// first one did.
    #[serde(default)]
    pub anchor: (f32, f32),
    /// Where the rendered text's top-left corner sits on the canvas.
    pub origin: (i64, i64),
}

/// Everything needed to lay out a run of text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextSpec {
    pub text: String,
    /// Cap height in pixels.
    pub size: f32,
    pub color: Rgba,
    /// Multiplier on the font's natural line height.
    pub line_height: f32,
    /// Extra space between glyphs, in pixels.
    pub tracking: f32,
    pub align: TextAlign,
}

impl Default for TextSpec {
    fn default() -> Self {
        Self {
            text: String::new(),
            size: 72.0,
            color: Rgba::BLACK,
            line_height: 1.2,
            tracking: 0.0,
            align: TextAlign::Left,
        }
    }
}

impl TextSpec {
    fn lines(&self) -> Vec<&str> {
        self.text.split('\n').collect()
    }
}

/// How much room a run of text needs, and where its first baseline sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    /// Distance from the top of the block down to the first baseline.
    pub first_baseline: f32,
    pub line_height: f32,
}

fn scaled_font(bytes: &[u8], size: f32) -> Result<(FontRef<'_>, PxScale), TextError> {
    let font = FontRef::try_from_slice(bytes).map_err(|_| TextError::BadFont)?;
    // A zero or negative size would make every advance zero and loop forever
    // in layout; clamp to something a user could still see.
    Ok((font, PxScale::from(size.clamp(1.0, 2000.0))))
}

/// Measures the text without drawing it.
pub fn measure(font_bytes: &[u8], spec: &TextSpec) -> Result<TextMetrics, TextError> {
    let (font, scale) = scaled_font(font_bytes, spec.size)?;
    let sf = font.as_scaled(scale);
    let line_h = (sf.ascent() - sf.descent() + sf.line_gap()) * spec.line_height.clamp(0.1, 10.0);
    let lines = spec.lines();
    let mut widest = 0.0f32;
    for line in &lines {
        widest = widest.max(line_width(&sf, line, spec.tracking));
    }
    Ok(TextMetrics {
        width: widest,
        height: line_h * lines.len() as f32,
        first_baseline: sf.ascent(),
        line_height: line_h,
    })
}

fn line_width<F: Font>(sf: &impl ScaleFontExt<F>, line: &str, tracking: f32) -> f32 {
    let mut w = 0.0f32;
    let mut prev = None;
    for ch in line.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, id);
        }
        w += sf.h_advance(id) + tracking;
        prev = Some(id);
    }
    // The last glyph's tracking is trailing space, not part of the run.
    if !line.is_empty() {
        w -= tracking;
    }
    w.max(0.0)
}

/// A small shim so `line_width` can take any scaled font.
trait ScaleFontExt<F: Font>: ScaleFont<F> {}
impl<F: Font, T: ScaleFont<F>> ScaleFontExt<F> for T {}

/// Rasterises the text into a pixmap of exactly the size it needs.
///
/// Returns the pixmap and the offset from the requested anchor to the
/// pixmap's top-left, so the caller can place it under the cursor.
pub fn render(font_bytes: &[u8], spec: &TextSpec) -> Result<(Pixmap, (f32, f32)), TextError> {
    if spec.text.trim().is_empty() {
        return Err(TextError::Empty);
    }
    let (font, scale) = scaled_font(font_bytes, spec.size)?;
    let sf = font.as_scaled(scale);
    let m = measure(font_bytes, spec)?;

    // Pad for glyphs that overhang their advance width, and for descenders.
    let pad = (spec.size * 0.35).ceil().max(4.0);
    let w = (m.width + pad * 2.0).ceil();
    let h = (m.height + pad * 2.0).ceil();
    if w < 1.0
        || h < 1.0
        || w > crate::pixmap::MAX_SIDE as f32
        || h > crate::pixmap::MAX_SIDE as f32
    {
        return Err(TextError::TooLarge);
    }
    let mut out = Pixmap::new(w as u32, h as u32).map_err(|_| TextError::TooLarge)?;

    for (i, line) in spec.lines().iter().enumerate() {
        let lw = line_width(&sf, line, spec.tracking);
        let x_start = pad
            + match spec.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => (m.width - lw) / 2.0,
                TextAlign::Right => m.width - lw,
            };
        let baseline = pad + m.first_baseline + m.line_height * i as f32;

        let mut caret = x_start;
        let mut prev = None;
        for ch in line.chars() {
            let id = sf.glyph_id(ch);
            if let Some(p) = prev {
                caret += sf.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    if coverage <= 0.0 {
                        return;
                    }
                    let px = bounds.min.x as i64 + gx as i64;
                    let py = bounds.min.y as i64 + gy as i64;
                    let existing = out.get(px, py);
                    // Glyphs can overlap at tight tracking; take the stronger
                    // coverage rather than letting alpha add up past opaque.
                    let a = to_u8(coverage.clamp(0.0, 1.0) * spec.color.a as f32);
                    if a > existing.a {
                        out.set(
                            px,
                            py,
                            Rgba::new(spec.color.r, spec.color.g, spec.color.b, a),
                        );
                    }
                });
            }
            caret += sf.h_advance(id) + spec.tracking;
            prev = Some(id);
        }
    }

    // The anchor the caller clicked is the first baseline at the left edge.
    Ok((out, (-pad, -(pad + m.first_baseline))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font is needed to test text. The workspace does not bundle one, so
    /// the tests look for a common system font and skip cleanly without it.
    fn font_bytes() -> Option<Vec<u8>> {
        let candidates = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "C:/Windows/Fonts/arial.ttf",
        ];
        candidates.iter().find_map(|p| std::fs::read(p).ok())
    }

    #[test]
    fn bad_font_data_is_an_error_not_a_panic() {
        let spec = TextSpec {
            text: "hi".into(),
            ..Default::default()
        };
        assert_eq!(
            render(b"not a font", &spec).unwrap_err(),
            TextError::BadFont
        );
        assert_eq!(
            measure(b"not a font", &spec).unwrap_err(),
            TextError::BadFont
        );
    }

    #[test]
    fn empty_text_is_rejected() {
        let Some(f) = font_bytes() else { return };
        let spec = TextSpec {
            text: "   \n ".into(),
            ..Default::default()
        };
        assert_eq!(render(&f, &spec).unwrap_err(), TextError::Empty);
    }

    #[test]
    fn text_rasterises_to_visible_pixels() {
        let Some(f) = font_bytes() else { return };
        let spec = TextSpec {
            text: "Hamburg".into(),
            size: 48.0,
            color: Rgba::BLACK,
            ..Default::default()
        };
        let (px, _) = render(&f, &spec).unwrap();
        let ink = px.data().chunks_exact(4).filter(|c| c[3] > 0).count();
        assert!(ink > 200, "expected ink, got {ink} covered pixels");
        assert!(
            px.width() > 60 && px.height() > 20,
            "got {}x{}",
            px.width(),
            px.height()
        );
    }

    #[test]
    fn a_longer_string_is_wider() {
        let Some(f) = font_bytes() else { return };
        let a = measure(
            &f,
            &TextSpec {
                text: "i".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let b = measure(
            &f,
            &TextSpec {
                text: "immense".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(b.width > a.width);
    }

    #[test]
    fn a_bigger_size_makes_bigger_text() {
        let Some(f) = font_bytes() else { return };
        let small = measure(
            &f,
            &TextSpec {
                text: "Ag".into(),
                size: 24.0,
                ..Default::default()
            },
        )
        .unwrap();
        let big = measure(
            &f,
            &TextSpec {
                text: "Ag".into(),
                size: 96.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            big.width > small.width * 3.0,
            "{} vs {}",
            big.width,
            small.width
        );
        assert!(big.height > small.height * 3.0);
    }

    #[test]
    fn multiple_lines_stack_downwards() {
        let Some(f) = font_bytes() else { return };
        let one = measure(
            &f,
            &TextSpec {
                text: "one".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let three = measure(
            &f,
            &TextSpec {
                text: "one\ntwo\nthree".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            (three.height - one.height * 3.0).abs() < 1.0,
            "{} vs {}",
            three.height,
            one.height
        );
    }

    #[test]
    fn alignment_moves_a_short_line_within_the_block() {
        let Some(f) = font_bytes() else { return };
        let ink_centre = |align: TextAlign| {
            let spec = TextSpec {
                text: "i\nwidest line here".into(),
                size: 32.0,
                align,
                ..Default::default()
            };
            let (px, _) = render(&f, &spec).unwrap();
            // Centre of mass of the first line's ink.
            let mut sum = 0.0;
            let mut n = 0.0;
            for y in 0..(px.height() as i64 / 2) {
                for x in 0..px.width() as i64 {
                    if px.get(x, y).a > 0 {
                        sum += x as f32;
                        n += 1.0;
                    }
                }
            }
            if n == 0.0 {
                0.0
            } else {
                sum / n
            }
        };
        let left = ink_centre(TextAlign::Left);
        let centre = ink_centre(TextAlign::Center);
        let right = ink_centre(TextAlign::Right);
        assert!(left < centre && centre < right, "{left} {centre} {right}");
    }

    #[test]
    fn tracking_widens_a_run() {
        let Some(f) = font_bytes() else { return };
        let tight = measure(
            &f,
            &TextSpec {
                text: "aaaa".into(),
                tracking: 0.0,
                ..Default::default()
            },
        )
        .unwrap();
        let loose = measure(
            &f,
            &TextSpec {
                text: "aaaa".into(),
                tracking: 10.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            (loose.width - tight.width - 30.0).abs() < 1.0,
            "three gaps of 10px expected"
        );
    }

    #[test]
    fn a_zero_size_is_clamped_rather_than_looping() {
        let Some(f) = font_bytes() else { return };
        let spec = TextSpec {
            text: "x".into(),
            size: 0.0,
            ..Default::default()
        };
        let m = measure(&f, &spec).unwrap();
        assert!(m.height > 0.0);
    }

    #[test]
    fn the_anchor_offset_puts_the_baseline_where_it_was_clicked() {
        let Some(f) = font_bytes() else { return };
        let spec = TextSpec {
            text: "Ay".into(),
            size: 40.0,
            ..Default::default()
        };
        let (_, offset) = render(&f, &spec).unwrap();
        // The pixmap's top-left is up and to the left of the click point.
        assert!(offset.0 < 0.0 && offset.1 < 0.0, "got {offset:?}");
    }

    #[test]
    fn the_colour_is_carried_into_the_glyphs() {
        let Some(f) = font_bytes() else { return };
        let spec = TextSpec {
            text: "M".into(),
            size: 64.0,
            color: Rgba::rgb(220, 30, 30),
            ..Default::default()
        };
        let (px, _) = render(&f, &spec).unwrap();
        let solid = px
            .data()
            .chunks_exact(4)
            .find(|c| c[3] > 200)
            .expect("some solid ink");
        assert_eq!((solid[0], solid[1], solid[2]), (220, 30, 30));
    }
}
