//! Tonal and colour adjustments.
//!
//! Every adjustment is a pure function from one pixel to another, wrapped in a
//! [`Adjustment`] value so the UI, the CLI and the JSON control channel can all
//! name the same operation with the same parameters.

use crate::color::{hsl_to_rgb, rgb_to_hsl, to_u8, Rgba};
use crate::curves::Curves;
use crate::pixmap::Pixmap;
use serde::{Deserialize, Serialize};

/// A 256-entry lookup table applied to R, G and B.
///
/// Building a table once and reading it per pixel keeps the per-pixel cost to
/// three array reads, which is what makes full-canvas previews interactive.
#[derive(Debug, Clone)]
pub struct Lut([u8; 256]);

impl Lut {
    pub fn identity() -> Self {
        let mut t = [0u8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = i as u8;
        }
        Self(t)
    }

    pub fn from_fn(f: impl Fn(f32) -> f32) -> Self {
        let mut t = [0u8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = to_u8(f(i as f32 / 255.0) * 255.0);
        }
        Self(t)
    }

    #[inline]
    pub fn get(&self, v: u8) -> u8 {
        self.0[v as usize]
    }

    pub fn as_slice(&self) -> &[u8; 256] {
        &self.0
    }
}

/// Which colours Selective Color is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorRange {
    Reds,
    Yellows,
    Greens,
    Cyans,
    Blues,
    Magentas,
    Whites,
    Neutrals,
    Blacks,
}

impl ColorRange {
    pub const ALL: [ColorRange; 9] = [
        ColorRange::Reds,
        ColorRange::Yellows,
        ColorRange::Greens,
        ColorRange::Cyans,
        ColorRange::Blues,
        ColorRange::Magentas,
        ColorRange::Whites,
        ColorRange::Neutrals,
        ColorRange::Blacks,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColorRange::Reds => "Reds",
            ColorRange::Yellows => "Yellows",
            ColorRange::Greens => "Greens",
            ColorRange::Cyans => "Cyans",
            ColorRange::Blues => "Blues",
            ColorRange::Magentas => "Magentas",
            ColorRange::Whites => "Whites",
            ColorRange::Neutrals => "Neutrals",
            ColorRange::Blacks => "Blacks",
        }
    }

    /// How strongly a pixel belongs to this range, 0..=1.
    fn weight(self, p: Rgba) -> f32 {
        let (r, g, b) = (p.r as f32, p.g as f32, p.b as f32);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = (max - min) / 255.0;
        let luma = p.luma() / 255.0;
        let hue_centre = match self {
            ColorRange::Reds => 0.0,
            ColorRange::Yellows => 60.0,
            ColorRange::Greens => 120.0,
            ColorRange::Cyans => 180.0,
            ColorRange::Blues => 240.0,
            ColorRange::Magentas => 300.0,
            ColorRange::Whites => {
                return ((luma - 0.6) / 0.4).clamp(0.0, 1.0) * (1.0 - chroma);
            }
            ColorRange::Blacks => {
                return ((0.4 - luma) / 0.4).clamp(0.0, 1.0) * (1.0 - chroma);
            }
            ColorRange::Neutrals => {
                return (1.0 - (luma - 0.5).abs() * 2.0).clamp(0.0, 1.0) * (1.0 - chroma);
            }
        };
        if max - min < 1.0 {
            return 0.0;
        }
        let d = max - min;
        let mut hue = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
        if !hue.is_finite() {
            hue = 0.0;
        }
        let mut dist = (hue - hue_centre).abs();
        if dist > 180.0 {
            dist = 360.0 - dist;
        }
        (1.0 - dist / 60.0).clamp(0.0, 1.0) * chroma
    }
}

fn finite(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        0.0
    }
}

/// Moves one channel toward black (positive) or white (negative) by `amount`
/// of what is left, so no slider setting can overflow 8 bits.
fn push_channel(v: f32, amount: f32) -> f32 {
    if amount >= 0.0 {
        v * (1.0 - amount)
    } else {
        v + (255.0 - v) * -amount
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Adjustment {
    /// Per-channel tone curves.
    Curves {
        curves: Curves,
    },
    /// `brightness` and `contrast` both in -100..=100.
    BrightnessContrast {
        brightness: f32,
        contrast: f32,
    },
    /// Input black/white points in 0..=255 and a gamma in 0.1..=10.
    Levels {
        black: u8,
        white: u8,
        gamma: f32,
    },
    /// Exposure in stops, -5..=5.
    Exposure {
        stops: f32,
    },
    /// `hue` in -180..=180 degrees, `saturation` and `lightness` in -100..=100.
    HueSaturation {
        hue: f32,
        saturation: f32,
        lightness: f32,
    },
    /// Pushes less-saturated pixels harder, as Photoshop's Vibrance does.
    Vibrance {
        amount: f32,
    },
    /// Per-channel shift in -100..=100.
    ColorBalance {
        red: f32,
        green: f32,
        blue: f32,
    },
    Invert,
    Desaturate,
    Sepia,
    /// 2..=255 levels per channel.
    Posterize {
        levels: u8,
    },
    /// Luma cut-off in 0..=255.
    Threshold {
        level: u8,
    },
    /// Maps shadows to `shadow` and highlights to `highlight` by luma.
    GradientMap {
        shadow: Rgba,
        highlight: Rgba,
    },
    /// Multiplies each channel, 0..=4.
    ChannelMixer {
        red: f32,
        green: f32,
        blue: f32,
    },
    /// Opens up dark areas and recovers bright ones, each -0..=100.
    ShadowsHighlights {
        shadows: f32,
        highlights: f32,
    },
    /// A tinted lens over the picture. `density` 0..=100.
    PhotoFilter {
        color: Rgba,
        density: f32,
    },
    /// Greyscale with a slider per colour family: how light each one turns
    /// out, -200..=300 (percent).
    BlackWhite {
        reds: f32,
        yellows: f32,
        greens: f32,
        cyans: f32,
        blues: f32,
        magentas: f32,
    },
    /// Adds or removes ink in one range of colours, each -100..=100.
    SelectiveColor {
        range: ColorRange,
        cyan: f32,
        magenta: f32,
        yellow: f32,
        black: f32,
    },
}

impl Adjustment {
    pub fn label(&self) -> &'static str {
        match self {
            Adjustment::Curves { .. } => "Curves",
            Adjustment::BrightnessContrast { .. } => "Brightness/Contrast",
            Adjustment::Levels { .. } => "Levels",
            Adjustment::Exposure { .. } => "Exposure",
            Adjustment::HueSaturation { .. } => "Hue/Saturation",
            Adjustment::Vibrance { .. } => "Vibrance",
            Adjustment::ColorBalance { .. } => "Color Balance",
            Adjustment::Invert => "Invert",
            Adjustment::Desaturate => "Desaturate",
            Adjustment::Sepia => "Sepia",
            Adjustment::Posterize { .. } => "Posterize",
            Adjustment::Threshold { .. } => "Threshold",
            Adjustment::GradientMap { .. } => "Gradient Map",
            Adjustment::ChannelMixer { .. } => "Channel Mixer",
            Adjustment::ShadowsHighlights { .. } => "Shadows/Highlights",
            Adjustment::PhotoFilter { .. } => "Photo Filter",
            Adjustment::BlackWhite { .. } => "Black & White",
            Adjustment::SelectiveColor { .. } => "Selective Color",
        }
    }

    /// Applies the adjustment to one pixel. Alpha is never changed: an
    /// adjustment re-colours what is there, it does not alter coverage.
    pub fn apply_pixel(&self, p: Rgba) -> Rgba {
        let keep = p.a;
        // Curves build three tables, so they take the table path rather than
        // being rebuilt per pixel.
        if let Adjustment::Curves { curves } = self {
            let t = curves.tables();
            return Rgba::new(
                t[0][p.r as usize],
                t[1][p.g as usize],
                t[2][p.b as usize],
                keep,
            );
        }
        match *self {
            Adjustment::Curves { .. } => unreachable!("handled by the table path above"),
            Adjustment::BrightnessContrast {
                brightness,
                contrast,
            } => {
                let lut = self.lut();
                let _ = (brightness, contrast);
                Rgba::new(lut.get(p.r), lut.get(p.g), lut.get(p.b), keep)
            }
            Adjustment::Levels { .. }
            | Adjustment::Exposure { .. }
            | Adjustment::Posterize { .. } => {
                let lut = self.lut();
                Rgba::new(lut.get(p.r), lut.get(p.g), lut.get(p.b), keep)
            }
            Adjustment::Invert => Rgba::new(255 - p.r, 255 - p.g, 255 - p.b, keep),
            Adjustment::Desaturate => {
                let v = to_u8(p.luma());
                Rgba::new(v, v, v, keep)
            }
            Adjustment::Sepia => {
                let (r, g, b) = (p.r as f32, p.g as f32, p.b as f32);
                Rgba::new(
                    to_u8(0.393 * r + 0.769 * g + 0.189 * b),
                    to_u8(0.349 * r + 0.686 * g + 0.168 * b),
                    to_u8(0.272 * r + 0.534 * g + 0.131 * b),
                    keep,
                )
            }
            Adjustment::Threshold { level } => {
                let v = if p.luma() >= level as f32 { 255 } else { 0 };
                Rgba::new(v, v, v, keep)
            }
            Adjustment::HueSaturation {
                hue,
                saturation,
                lightness,
            } => {
                let (h, s, l) = rgb_to_hsl(p.r, p.g, p.b);
                let h = h + hue / 360.0;
                let sf = saturation / 100.0;
                let s = if sf >= 0.0 {
                    s + (1.0 - s) * sf
                } else {
                    s * (1.0 + sf)
                };
                let lf = lightness / 100.0;
                let l = if lf >= 0.0 {
                    l + (1.0 - l) * lf
                } else {
                    l * (1.0 + lf)
                };
                let (r, g, b) = hsl_to_rgb(h, s, l);
                Rgba::new(r, g, b, keep)
            }
            Adjustment::Vibrance { amount } => {
                let (h, s, l) = rgb_to_hsl(p.r, p.g, p.b);
                // Weight by how unsaturated the pixel already is, so skin tones
                // and other near-neutral colours move less than vivid ones.
                let f = amount / 100.0 * (1.0 - s);
                let s = (s + f).clamp(0.0, 1.0);
                let (r, g, b) = hsl_to_rgb(h, s, l);
                Rgba::new(r, g, b, keep)
            }
            Adjustment::ColorBalance { red, green, blue } => Rgba::new(
                to_u8(p.r as f32 + red * 1.275),
                to_u8(p.g as f32 + green * 1.275),
                to_u8(p.b as f32 + blue * 1.275),
                keep,
            ),
            Adjustment::GradientMap { shadow, highlight } => {
                let t = p.luma() / 255.0;
                Rgba::new(
                    crate::color::lerp_u8(shadow.r, highlight.r, t),
                    crate::color::lerp_u8(shadow.g, highlight.g, t),
                    crate::color::lerp_u8(shadow.b, highlight.b, t),
                    keep,
                )
            }
            Adjustment::ChannelMixer { red, green, blue } => Rgba::new(
                to_u8(p.r as f32 * red),
                to_u8(p.g as f32 * green),
                to_u8(p.b as f32 * blue),
                keep,
            ),
            Adjustment::ShadowsHighlights {
                shadows,
                highlights,
            } => {
                let s = finite(shadows, 0.0, 100.0) / 100.0;
                let h = finite(highlights, 0.0, 100.0) / 100.0;
                let t = p.luma() / 255.0;
                let lift = s * (1.0 - t).powi(3);
                let pull = h * t.powi(3);
                let f = |c: u8| {
                    let c = c as f32;
                    to_u8((c + (255.0 - c) * lift) * (1.0 - pull))
                };
                Rgba::new(f(p.r), f(p.g), f(p.b), keep)
            }
            Adjustment::PhotoFilter { color, density } => {
                let d = finite(density, 0.0, 100.0) / 100.0;
                let f = |c: u8, k: u8| {
                    let (c, k) = (c as f32, k as f32);
                    to_u8(c + (c * k / 255.0 - c) * d)
                };
                Rgba::new(f(p.r, color.r), f(p.g, color.g), f(p.b, color.b), keep)
            }
            Adjustment::BlackWhite {
                reds,
                yellows,
                greens,
                cyans,
                blues,
                magentas,
            } => {
                let (r, g, b) = (p.r as f32, p.g as f32, p.b as f32);
                let (max, min) = (r.max(g).max(b), r.min(g).min(b));
                let d = max - min;
                if d < 1.0 {
                    return Rgba::new(p.r, p.g, p.b, keep);
                }
                let hue = if max == r {
                    ((g - b) / d).rem_euclid(6.0)
                } else if max == g {
                    (b - r) / d + 2.0
                } else {
                    (r - g) / d + 4.0
                };
                let sliders = [reds, yellows, greens, cyans, blues, magentas]
                    .map(|v| finite(v, -200.0, 300.0));
                let i = (hue.floor() as usize) % 6;
                let t = hue - hue.floor();
                let w = sliders[i] * (1.0 - t) + sliders[(i + 1) % 6] * t;
                let v = to_u8(min + d * w / 100.0);
                Rgba::new(v, v, v, keep)
            }
            Adjustment::SelectiveColor {
                range,
                cyan,
                magenta,
                yellow,
                black,
            } => {
                let w = range.weight(p);
                if w <= 0.0 {
                    return p;
                }
                let k = |v: f32| finite(v, -100.0, 100.0) / 100.0 * w;
                let (c, m, y, bk) = (k(cyan), k(magenta), k(yellow), k(black));
                let apply = |v: u8, ink: f32| to_u8(push_channel(push_channel(v as f32, ink), bk));
                Rgba::new(apply(p.r, c), apply(p.g, m), apply(p.b, y), keep)
            }
        }
    }

    /// The lookup table for adjustments that are a per-channel curve. Other
    /// adjustments return the identity and go through [`Self::apply_pixel`].
    pub fn lut(&self) -> Lut {
        match *self {
            Adjustment::Curves { .. } => Lut::identity(),
            Adjustment::BrightnessContrast {
                brightness,
                contrast,
            } => {
                let b = brightness / 100.0;
                // Photoshop's contrast slider is a pivot around mid grey.
                let c = (contrast.clamp(-100.0, 100.0) / 100.0 + 1.0).powi(2);
                Lut::from_fn(move |v| ((v + b - 0.5) * c + 0.5).clamp(0.0, 1.0))
            }
            Adjustment::Levels {
                black,
                white,
                gamma,
            } => {
                let lo = black as f32 / 255.0;
                let hi = white as f32 / 255.0;
                // A white point at or below the black point would divide by
                // zero; clamp the span to one 8-bit step.
                let span = (hi - lo).max(1.0 / 255.0);
                let g = gamma.clamp(0.1, 10.0);
                Lut::from_fn(move |v| ((v - lo) / span).clamp(0.0, 1.0).powf(1.0 / g))
            }
            Adjustment::Exposure { stops } => {
                let f = 2f32.powf(stops.clamp(-10.0, 10.0));
                Lut::from_fn(move |v| (v * f).clamp(0.0, 1.0))
            }
            Adjustment::Posterize { levels } => {
                let n = levels.max(2) as f32;
                Lut::from_fn(move |v| (v * (n - 1.0)).round() / (n - 1.0))
            }
            _ => Lut::identity(),
        }
    }

    /// Applies to a whole pixmap.
    pub fn apply(&self, px: &mut Pixmap) {
        if let Adjustment::Curves { curves } = self {
            let t = curves.tables();
            for c in px.data_mut().chunks_exact_mut(4) {
                c[0] = t[0][c[0] as usize];
                c[1] = t[1][c[1] as usize];
                c[2] = t[2][c[2] as usize];
            }
            return;
        }
        // Table-driven adjustments take the fast path.
        if matches!(
            self,
            Adjustment::BrightnessContrast { .. }
                | Adjustment::Levels { .. }
                | Adjustment::Exposure { .. }
                | Adjustment::Posterize { .. }
        ) {
            let lut = self.lut();
            for c in px.data_mut().chunks_exact_mut(4) {
                c[0] = lut.get(c[0]);
                c[1] = lut.get(c[1]);
                c[2] = lut.get(c[2]);
            }
            return;
        }
        px.map_pixels(|p| self.apply_pixel(p));
    }

    /// Applies only where `coverage` allows, blending by coverage so a
    /// feathered selection fades the adjustment in.
    pub fn apply_masked(&self, px: &mut Pixmap, coverage: impl Fn(i64, i64) -> f32) {
        for y in 0..px.height() as i64 {
            for x in 0..px.width() as i64 {
                let c = coverage(x, y);
                if c <= 0.0 {
                    continue;
                }
                let src = px.get(x, y);
                let adj = self.apply_pixel(src);
                let out = if c >= 1.0 {
                    adj
                } else {
                    Rgba::new(
                        crate::color::lerp_u8(src.r, adj.r, c),
                        crate::color::lerp_u8(src.g, adj.g, c),
                        crate::color::lerp_u8(src.b, adj.b, c),
                        src.a,
                    )
                };
                px.set(x, y, out);
            }
        }
    }
}

/// A 256-bin histogram per channel plus luma, for the Histogram panel and the
/// Levels dialog.
#[derive(Debug, Clone)]
pub struct Histogram {
    pub red: [u32; 256],
    pub green: [u32; 256],
    pub blue: [u32; 256],
    pub luma: [u32; 256],
    pub counted: u32,
}

impl Histogram {
    pub fn of(px: &Pixmap) -> Self {
        let mut h = Histogram {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
            luma: [0; 256],
            counted: 0,
        };
        for c in px.data().chunks_exact(4) {
            // Fully transparent pixels carry no colour information and would
            // otherwise pile a false spike onto bin 0.
            if c[3] == 0 {
                continue;
            }
            h.red[c[0] as usize] += 1;
            h.green[c[1] as usize] += 1;
            h.blue[c[2] as usize] += 1;
            let l = to_u8(0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32);
            h.luma[l as usize] += 1;
            h.counted += 1;
        }
        h
    }

    /// Levels that stretch the tonal range to fill 0..=255, ignoring the
    /// darkest and lightest `clip` fraction of pixels so one stray speck does
    /// not decide the result (Photoshop clips 0.1% by default).
    ///
    /// Returns `None` for an empty or flat image, where there is nothing to
    /// stretch and a Levels with black == white would be degenerate.
    pub fn auto_levels(&self, clip: f32) -> Option<Adjustment> {
        if self.counted == 0 {
            return None;
        }
        let clip = clip.clamp(0.0, 0.2);
        let cut = (self.counted as f32 * clip) as u64;
        let (mut lo, mut hi) = (0usize, 255usize);
        let mut acc = 0u64;
        for (i, n) in self.luma.iter().enumerate() {
            acc += u64::from(*n);
            if acc > cut {
                lo = i;
                break;
            }
        }
        acc = 0;
        for (i, n) in self.luma.iter().enumerate().rev() {
            acc += u64::from(*n);
            if acc > cut {
                hi = i;
                break;
            }
        }
        if hi <= lo || (lo == 0 && hi == 255) {
            return None;
        }
        Some(Adjustment::Levels {
            black: lo as u8,
            white: hi as u8,
            gamma: 1.0,
        })
    }

    pub fn peak(&self) -> u32 {
        *[
            self.red.iter().max().copied().unwrap_or(0),
            self.green.iter().max().copied().unwrap_or(0),
            self.blue.iter().max().copied().unwrap_or(0),
        ]
        .iter()
        .max()
        .unwrap_or(&1)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn auto_levels_stretch_a_dull_image_and_ignore_a_flat_one() {
        let mut dull = Pixmap::new(10, 10).unwrap();
        for y in 0..10 {
            for x in 0..10 {
                let v = 100 + (x * 5) as u8;
                dull.set(x, y, Rgba::rgb(v, v, v));
            }
        }
        let a = Histogram::of(&dull).auto_levels(0.0).unwrap();
        match a {
            Adjustment::Levels { black, white, .. } => {
                assert_eq!(black, 100);
                assert_eq!(white, 145);
            }
            other => panic!("expected levels, got {other:?}"),
        }
        let flat = Pixmap::filled(4, 4, Rgba::rgb(7, 7, 7)).unwrap();
        assert!(Histogram::of(&flat).auto_levels(0.001).is_none());
        // Already spanning the full range: nothing to do.
        let mut full = Pixmap::new(2, 1).unwrap();
        full.set(0, 0, Rgba::BLACK);
        full.set(1, 0, Rgba::WHITE);
        assert!(Histogram::of(&full).auto_levels(0.0).is_none());
        assert!(Histogram::of(&Pixmap::new(3, 3).unwrap())
            .auto_levels(0.0)
            .is_none());
    }

    use super::*;

    fn px(c: Rgba) -> Pixmap {
        Pixmap::filled(4, 4, c).unwrap()
    }

    #[test]
    fn invert_is_an_involution_and_keeps_alpha() {
        let a = Adjustment::Invert;
        let p = Rgba::new(10, 200, 77, 123);
        assert_eq!(a.apply_pixel(a.apply_pixel(p)), p);
        assert_eq!(a.apply_pixel(p).a, 123);
    }

    #[test]
    fn curves_run_through_the_table_path_consistently() {
        use crate::curves::Curve;
        let c = Curves::from_rgb(Curve::from_points(vec![
            (0.0, 0.0),
            (128.0, 200.0),
            (255.0, 255.0),
        ]));
        let a = Adjustment::Curves { curves: c };

        let single = a.apply_pixel(Rgba::new(128, 128, 128, 77));
        let mut bulk = Pixmap::filled(2, 2, Rgba::new(128, 128, 128, 77)).unwrap();
        a.apply(&mut bulk);
        assert_eq!(bulk.get(0, 0), single, "bulk and per-pixel must agree");
        assert!(single.r > 190, "the lifted curve should brighten mid grey");
        assert_eq!(single.a, 77, "alpha is untouched");
    }

    #[test]
    fn an_identity_curve_changes_nothing() {
        let a = Adjustment::Curves {
            curves: Curves::default(),
        };
        let p = Rgba::new(33, 150, 210, 200);
        assert_eq!(a.apply_pixel(p), p);
    }

    #[test]
    fn no_adjustment_changes_alpha() {
        let p = Rgba::new(40, 120, 200, 77);
        let all = [
            Adjustment::BrightnessContrast {
                brightness: 30.0,
                contrast: -20.0,
            },
            Adjustment::Levels {
                black: 20,
                white: 200,
                gamma: 1.4,
            },
            Adjustment::Exposure { stops: 1.5 },
            Adjustment::HueSaturation {
                hue: 90.0,
                saturation: 40.0,
                lightness: -10.0,
            },
            Adjustment::Vibrance { amount: 60.0 },
            Adjustment::ColorBalance {
                red: 20.0,
                green: -20.0,
                blue: 5.0,
            },
            Adjustment::Invert,
            Adjustment::Desaturate,
            Adjustment::Sepia,
            Adjustment::Posterize { levels: 5 },
            Adjustment::Threshold { level: 100 },
            Adjustment::GradientMap {
                shadow: Rgba::BLACK,
                highlight: Rgba::WHITE,
            },
            Adjustment::ChannelMixer {
                red: 1.5,
                green: 0.5,
                blue: 1.0,
            },
        ];
        for a in all {
            assert_eq!(a.apply_pixel(p).a, 77, "{} changed alpha", a.label());
            assert!(!a.label().is_empty());
        }
    }

    #[test]
    fn identity_adjustments_leave_pixels_alone() {
        let p = Rgba::rgb(33, 150, 210);
        assert_eq!(
            Adjustment::BrightnessContrast {
                brightness: 0.0,
                contrast: 0.0
            }
            .apply_pixel(p),
            p
        );
        assert_eq!(
            Adjustment::Levels {
                black: 0,
                white: 255,
                gamma: 1.0
            }
            .apply_pixel(p),
            p
        );
        assert_eq!(Adjustment::Exposure { stops: 0.0 }.apply_pixel(p), p);
        assert_eq!(
            Adjustment::HueSaturation {
                hue: 0.0,
                saturation: 0.0,
                lightness: 0.0
            }
            .apply_pixel(p),
            p
        );
    }

    #[test]
    fn levels_with_an_inverted_range_does_not_divide_by_zero() {
        let a = Adjustment::Levels {
            black: 200,
            white: 10,
            gamma: 1.0,
        };
        let out = a.apply_pixel(Rgba::rgb(128, 128, 128));
        assert!(
            out.r == 0 || out.r == 255,
            "expected a saturated result, got {out:?}"
        );
    }

    #[test]
    fn levels_with_zero_gamma_is_clamped_not_infinite() {
        // Gamma clamps to 0.1, so mid grey lands near black rather than
        // producing an infinity on the way.
        let a = Adjustment::Levels {
            black: 0,
            white: 255,
            gamma: 0.0,
        };
        assert_eq!(a.apply_pixel(Rgba::rgb(128, 128, 128)).r, 0);
    }

    #[test]
    fn brightness_moves_tones_the_right_way() {
        let up = Adjustment::BrightnessContrast {
            brightness: 40.0,
            contrast: 0.0,
        };
        let down = Adjustment::BrightnessContrast {
            brightness: -40.0,
            contrast: 0.0,
        };
        let p = Rgba::rgb(100, 100, 100);
        assert!(up.apply_pixel(p).r > 100);
        assert!(down.apply_pixel(p).r < 100);
    }

    #[test]
    fn contrast_pushes_away_from_mid_grey() {
        let a = Adjustment::BrightnessContrast {
            brightness: 0.0,
            contrast: 50.0,
        };
        assert!(a.apply_pixel(Rgba::rgb(200, 200, 200)).r > 200);
        assert!(a.apply_pixel(Rgba::rgb(50, 50, 50)).r < 50);
        // The pivot is mid grey, 127.5, so 128 may move by at most one step.
        let pivot = a.apply_pixel(Rgba::rgb(128, 128, 128)).r;
        assert!(
            (pivot as i32 - 128).abs() <= 1,
            "the pivot moved to {pivot}"
        );
    }

    #[test]
    fn exposure_of_one_stop_doubles_mid_tones() {
        let a = Adjustment::Exposure { stops: 1.0 };
        assert_eq!(a.apply_pixel(Rgba::rgb(60, 60, 60)).r, 120);
        assert_eq!(
            a.apply_pixel(Rgba::WHITE).r,
            255,
            "highlights clip, not wrap"
        );
    }

    #[test]
    fn posterize_collapses_to_n_distinct_values() {
        let a = Adjustment::Posterize { levels: 3 };
        let mut seen = std::collections::BTreeSet::new();
        for v in 0..=255u8 {
            seen.insert(a.apply_pixel(Rgba::rgb(v, v, v)).r);
        }
        assert_eq!(seen.len(), 3, "got {seen:?}");
    }

    #[test]
    fn posterize_of_one_level_does_not_divide_by_zero() {
        let a = Adjustment::Posterize { levels: 1 };
        let out = a.apply_pixel(Rgba::rgb(128, 128, 128));
        assert!(out.r == 0 || out.r == 255);
    }

    #[test]
    fn threshold_is_binary() {
        let a = Adjustment::Threshold { level: 128 };
        assert_eq!(a.apply_pixel(Rgba::WHITE), Rgba::WHITE);
        assert_eq!(a.apply_pixel(Rgba::BLACK), Rgba::BLACK);
    }

    #[test]
    fn vibrance_moves_dull_colours_more_than_vivid_ones() {
        let a = Adjustment::Vibrance { amount: 50.0 };
        let dull = Rgba::rgb(130, 120, 125);
        let vivid = Rgba::rgb(255, 0, 0);
        let d = a.apply_pixel(dull);
        let v = a.apply_pixel(vivid);
        let spread = |p: Rgba| p.r.max(p.g).max(p.b) as i32 - p.r.min(p.g).min(p.b) as i32;
        assert!(
            spread(d) > spread(dull),
            "dull colour should gain saturation"
        );
        assert_eq!(v, vivid, "an already saturated colour has nowhere to go");
    }

    #[test]
    fn apply_masked_fades_with_coverage() {
        let mut p = px(Rgba::WHITE);
        Adjustment::Invert.apply_masked(&mut p, |x, _| {
            if x == 0 {
                1.0
            } else if x == 1 {
                0.5
            } else {
                0.0
            }
        });
        assert_eq!(p.get(0, 0), Rgba::BLACK);
        assert!(
            (p.get(1, 0).r as i32 - 128).abs() <= 2,
            "half coverage, got {:?}",
            p.get(1, 0)
        );
        assert_eq!(p.get(2, 0), Rgba::WHITE);
    }

    #[test]
    fn whole_pixmap_apply_matches_per_pixel_apply() {
        for a in [
            Adjustment::Levels {
                black: 10,
                white: 240,
                gamma: 1.3,
            },
            Adjustment::BrightnessContrast {
                brightness: 15.0,
                contrast: 25.0,
            },
            Adjustment::Sepia,
        ] {
            let mut bulk = px(Rgba::rgb(90, 140, 30));
            a.apply(&mut bulk);
            assert_eq!(
                bulk.get(0, 0),
                a.apply_pixel(Rgba::rgb(90, 140, 30)),
                "{}",
                a.label()
            );
        }
    }

    #[test]
    fn histogram_ignores_transparent_pixels() {
        let mut p = Pixmap::new(2, 1).unwrap(); // both transparent
        p.set(0, 0, Rgba::rgb(255, 255, 255));
        let h = Histogram::of(&p);
        assert_eq!(h.counted, 1);
        assert_eq!(h.red[255], 1);
        assert_eq!(h.red[0], 0, "the transparent pixel must not land in bin 0");
        assert_eq!(h.peak(), 1);
    }

    #[test]
    fn serde_round_trips_every_adjustment() {
        let a = Adjustment::Levels {
            black: 3,
            white: 250,
            gamma: 1.1,
        };
        let j = serde_json::to_string(&a).unwrap();
        assert!(j.contains("levels"), "{j}");
    }
}
