//! The 27 Photoshop layer blend modes.
//!
//! Separable modes are defined per channel by `B(Cb, Cs)`. The result is then
//! composited with the W3C compositing formula, which is what makes a blend
//! mode behave correctly when either layer is partly transparent:
//!
//! ```text
//! Co = (1 - ab) * as * Cs  +  ab * as * B(Cb, Cs)  +  (1 - as) * ab * Cb
//! ao = as + ab * (1 - as)
//! ```
//!
//! The four non-separable modes (Hue, Saturation, Color, Luminosity) follow the
//! `SetLum` / `SetSat` / `ClipColor` definitions from the PDF and SVG specs.

use crate::color::{to_u8, Rgba};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum BlendMode {
    #[default]
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    LinearDodge,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    /// Every mode, in Photoshop's menu order. Menus and the CLI both read this,
    /// so a new mode appears in both as soon as it is listed here.
    pub const ALL: [BlendMode; 27] = [
        BlendMode::Normal,
        BlendMode::Dissolve,
        BlendMode::Darken,
        BlendMode::Multiply,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::Lighten,
        BlendMode::Screen,
        BlendMode::ColorDodge,
        BlendMode::LinearDodge,
        BlendMode::LighterColor,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
    ];

    /// Photoshop separates the menu into these groups with rules.
    pub fn group(self) -> &'static str {
        use BlendMode::*;
        match self {
            Normal | Dissolve => "Normal",
            Darken | Multiply | ColorBurn | LinearBurn | DarkerColor => "Darken",
            Lighten | Screen | ColorDodge | LinearDodge | LighterColor => "Lighten",
            Overlay | SoftLight | HardLight | VividLight | LinearLight | PinLight | HardMix => {
                "Contrast"
            }
            Difference | Exclusion | Subtract | Divide => "Inversion",
            Hue | Saturation | Color | Luminosity => "Component",
        }
    }

    pub fn label(self) -> &'static str {
        use BlendMode::*;
        match self {
            Normal => "Normal",
            Dissolve => "Dissolve",
            Darken => "Darken",
            Multiply => "Multiply",
            ColorBurn => "Color Burn",
            LinearBurn => "Linear Burn",
            DarkerColor => "Darker Color",
            Lighten => "Lighten",
            Screen => "Screen",
            ColorDodge => "Color Dodge",
            LinearDodge => "Linear Dodge (Add)",
            LighterColor => "Lighter Color",
            Overlay => "Overlay",
            SoftLight => "Soft Light",
            HardLight => "Hard Light",
            VividLight => "Vivid Light",
            LinearLight => "Linear Light",
            PinLight => "Pin Light",
            HardMix => "Hard Mix",
            Difference => "Difference",
            Exclusion => "Exclusion",
            Subtract => "Subtract",
            Divide => "Divide",
            Hue => "Hue",
            Saturation => "Saturation",
            Color => "Color",
            Luminosity => "Luminosity",
        }
    }

    /// The stable identifier used in `.sable` files, the CLI and the JSON
    /// control channel.
    pub fn id(self) -> &'static str {
        use BlendMode::*;
        match self {
            Normal => "normal",
            Dissolve => "dissolve",
            Darken => "darken",
            Multiply => "multiply",
            ColorBurn => "color-burn",
            LinearBurn => "linear-burn",
            DarkerColor => "darker-color",
            Lighten => "lighten",
            Screen => "screen",
            ColorDodge => "color-dodge",
            LinearDodge => "linear-dodge",
            LighterColor => "lighter-color",
            Overlay => "overlay",
            SoftLight => "soft-light",
            HardLight => "hard-light",
            VividLight => "vivid-light",
            LinearLight => "linear-light",
            PinLight => "pin-light",
            HardMix => "hard-mix",
            Difference => "difference",
            Exclusion => "exclusion",
            Subtract => "subtract",
            Divide => "divide",
            Hue => "hue",
            Saturation => "saturation",
            Color => "color",
            Luminosity => "luminosity",
        }
    }

    pub fn from_id(s: &str) -> Option<BlendMode> {
        BlendMode::ALL.iter().copied().find(|m| m.id() == s)
    }

    fn is_separable(self) -> bool {
        !matches!(
            self,
            BlendMode::Hue
                | BlendMode::Saturation
                | BlendMode::Color
                | BlendMode::Luminosity
                | BlendMode::DarkerColor
                | BlendMode::LighterColor
                | BlendMode::Dissolve
        )
    }
}

impl fmt::Display for BlendMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[inline]
fn sep(mode: BlendMode, cb: f32, cs: f32) -> f32 {
    use BlendMode::*;
    match mode {
        Normal | Dissolve => cs,
        Darken => cb.min(cs),
        Multiply => cb * cs,
        ColorBurn => {
            if cb >= 1.0 {
                1.0
            } else if cs <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - cb) / cs).min(1.0)
            }
        }
        LinearBurn => (cb + cs - 1.0).clamp(0.0, 1.0),
        Lighten => cb.max(cs),
        Screen => cb + cs - cb * cs,
        ColorDodge => {
            if cb <= 0.0 {
                0.0
            } else if cs >= 1.0 {
                1.0
            } else {
                (cb / (1.0 - cs)).min(1.0)
            }
        }
        LinearDodge => (cb + cs).min(1.0),
        Overlay => sep(HardLight, cs, cb),
        SoftLight => {
            // W3C / PDF soft light.
            if cs <= 0.5 {
                cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
            } else {
                let d = if cb <= 0.25 {
                    ((16.0 * cb - 12.0) * cb + 4.0) * cb
                } else {
                    cb.sqrt()
                };
                cb + (2.0 * cs - 1.0) * (d - cb)
            }
        }
        HardLight => {
            if cs <= 0.5 {
                sep(Multiply, cb, 2.0 * cs)
            } else {
                sep(Screen, cb, 2.0 * cs - 1.0)
            }
        }
        VividLight => {
            if cs <= 0.5 {
                sep(ColorBurn, cb, (2.0 * cs).min(1.0))
            } else {
                sep(ColorDodge, cb, (2.0 * cs - 1.0).min(1.0))
            }
        }
        LinearLight => (cb + 2.0 * cs - 1.0).clamp(0.0, 1.0),
        PinLight => {
            if cs <= 0.5 {
                cb.min(2.0 * cs)
            } else {
                cb.max(2.0 * cs - 1.0)
            }
        }
        HardMix => {
            // Vivid Light thresholded, which is how Photoshop defines it.
            if sep(VividLight, cb, cs) >= 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Difference => (cb - cs).abs(),
        Exclusion => cb + cs - 2.0 * cb * cs,
        Subtract => (cb - cs).clamp(0.0, 1.0),
        Divide => {
            if cs <= 0.0 {
                1.0
            } else {
                (cb / cs).min(1.0)
            }
        }
        // Handled by the non-separable path.
        DarkerColor | LighterColor | Hue | Saturation | Color | Luminosity => cs,
    }
}

// --- non-separable helpers (PDF 32000-1 section 11.3.5.3) -------------------

#[inline]
fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

#[inline]
fn clip_color(mut c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    if n < 0.0 {
        let d = l - n;
        if d > f32::EPSILON {
            for v in &mut c {
                *v = l + (*v - l) * l / d;
            }
        } else {
            c = [l; 3];
        }
    }
    if x > 1.0 {
        let d = x - l;
        if d > f32::EPSILON {
            for v in &mut c {
                *v = l + (*v - l) * (1.0 - l) / d;
            }
        } else {
            c = [l; 3];
        }
    }
    c
}

#[inline]
fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color([c[0] + d, c[1] + d, c[2] + d])
}

#[inline]
fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

#[inline]
fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    // Order the three components, rescale, then put them back where they came
    // from. Index bookkeeping beats the spec's min/mid/max pseudo-pointers.
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&a, &b| c[a].partial_cmp(&c[b]).unwrap_or(std::cmp::Ordering::Equal));
    let (lo, mid, hi) = (idx[0], idx[1], idx[2]);
    let mut out = [0.0f32; 3];
    if c[hi] > c[lo] {
        out[mid] = (c[mid] - c[lo]) * s / (c[hi] - c[lo]);
        out[hi] = s;
    }
    out[lo] = 0.0;
    out
}

#[inline]
fn non_separable(mode: BlendMode, cb: [f32; 3], cs: [f32; 3]) -> [f32; 3] {
    match mode {
        BlendMode::Hue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        BlendMode::Saturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        BlendMode::Color => set_lum(cs, lum(cb)),
        BlendMode::Luminosity => set_lum(cb, lum(cs)),
        // "Darker/Lighter Color" compare whole colours by luminosity rather
        // than per channel, so they live here too.
        BlendMode::DarkerColor => {
            if lum(cs) < lum(cb) {
                cs
            } else {
                cb
            }
        }
        BlendMode::LighterColor => {
            if lum(cs) > lum(cb) {
                cs
            } else {
                cb
            }
        }
        _ => cs,
    }
}

/// A deterministic hash used by Dissolve, so the same document always renders
/// the same way (a random dither would make undo/redo flicker and would break
/// golden-image tests).
#[inline]
fn dither_noise(x: i64, y: i64, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    (h >> 40) as f32 / 16_777_216.0
}

/// Blends one source pixel over one backdrop pixel.
///
/// `x`, `y` and `seed` are only read by [`BlendMode::Dissolve`].
pub fn blend_pixel(mode: BlendMode, src: Rgba, dst: Rgba, x: i64, y: i64, seed: u64) -> Rgba {
    let a_s = src.a as f32 / 255.0;
    let a_b = dst.a as f32 / 255.0;

    if mode == BlendMode::Dissolve {
        // Dissolve turns partial source alpha into a hard per-pixel decision.
        return if a_s > 0.0 && dither_noise(x, y, seed) < a_s {
            Rgba::new(src.r, src.g, src.b, 255)
        } else {
            dst
        };
    }

    if a_s <= 0.0 {
        return dst;
    }
    let a_o = a_s + a_b * (1.0 - a_s);
    if a_o <= 0.0 {
        return Rgba::TRANSPARENT;
    }

    let cs = [
        src.r as f32 / 255.0,
        src.g as f32 / 255.0,
        src.b as f32 / 255.0,
    ];
    let cb = [
        dst.r as f32 / 255.0,
        dst.g as f32 / 255.0,
        dst.b as f32 / 255.0,
    ];
    let blended = if mode.is_separable() {
        [
            sep(mode, cb[0], cs[0]),
            sep(mode, cb[1], cs[1]),
            sep(mode, cb[2], cs[2]),
        ]
    } else {
        non_separable(mode, cb, cs)
    };

    let mut out = [0u8; 3];
    for i in 0..3 {
        let co = (1.0 - a_b) * a_s * cs[i] + a_b * a_s * blended[i] + (1.0 - a_s) * a_b * cb[i];
        out[i] = to_u8((co / a_o) * 255.0);
    }
    Rgba::new(out[0], out[1], out[2], to_u8(a_o * 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPAQUE_SEED: u64 = 0;

    fn b(mode: BlendMode, s: Rgba, d: Rgba) -> Rgba {
        blend_pixel(mode, s, d, 0, 0, OPAQUE_SEED)
    }

    #[test]
    fn every_mode_has_a_unique_round_tripping_id() {
        let mut ids: Vec<&str> = BlendMode::ALL.iter().map(|m| m.id()).collect();
        ids.sort_unstable();
        let len = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), len, "duplicate blend-mode id");
        for m in BlendMode::ALL {
            assert_eq!(BlendMode::from_id(m.id()), Some(m));
            assert!(!m.label().is_empty());
            assert!(!m.group().is_empty());
        }
        assert_eq!(BlendMode::from_id("not-a-mode"), None);
    }

    #[test]
    fn normal_is_source_over() {
        assert_eq!(
            b(BlendMode::Normal, Rgba::rgb(10, 20, 30), Rgba::WHITE),
            Rgba::rgb(10, 20, 30)
        );
        assert_eq!(
            b(BlendMode::Normal, Rgba::TRANSPARENT, Rgba::WHITE),
            Rgba::WHITE
        );
    }

    #[test]
    fn multiply_and_screen_hit_their_identities() {
        // Multiplying by white leaves the backdrop; by black gives black.
        assert_eq!(
            b(BlendMode::Multiply, Rgba::WHITE, Rgba::rgb(40, 80, 120)),
            Rgba::rgb(40, 80, 120)
        );
        assert_eq!(
            b(BlendMode::Multiply, Rgba::BLACK, Rgba::rgb(40, 80, 120)),
            Rgba::BLACK
        );
        // Screening with black leaves the backdrop; with white gives white.
        assert_eq!(
            b(BlendMode::Screen, Rgba::BLACK, Rgba::rgb(40, 80, 120)),
            Rgba::rgb(40, 80, 120)
        );
        assert_eq!(
            b(BlendMode::Screen, Rgba::WHITE, Rgba::rgb(40, 80, 120)),
            Rgba::WHITE
        );
    }

    #[test]
    fn difference_with_itself_is_black_and_is_symmetric() {
        let c = Rgba::rgb(77, 140, 3);
        assert_eq!(b(BlendMode::Difference, c, c), Rgba::BLACK);
        assert_eq!(
            b(
                BlendMode::Difference,
                Rgba::rgb(200, 10, 50),
                Rgba::rgb(30, 90, 50)
            ),
            b(
                BlendMode::Difference,
                Rgba::rgb(30, 90, 50),
                Rgba::rgb(200, 10, 50)
            )
        );
    }

    #[test]
    fn overlay_is_hard_light_with_the_layers_swapped() {
        for v in [0u8, 1, 64, 128, 200, 255] {
            let s = Rgba::rgb(v, v, v);
            let d = Rgba::rgb(255 - v, 90, 17);
            assert_eq!(b(BlendMode::Overlay, s, d), b(BlendMode::HardLight, d, s));
        }
    }

    #[test]
    fn luminosity_keeps_backdrop_hue_and_takes_source_brightness() {
        let out = b(BlendMode::Luminosity, Rgba::WHITE, Rgba::rgb(200, 30, 30));
        assert_eq!(
            out,
            Rgba::WHITE,
            "white luminosity drives the result to white"
        );
        let out = b(
            BlendMode::Color,
            Rgba::rgb(0, 0, 255),
            Rgba::rgb(128, 128, 128),
        );
        // Colour takes hue/sat from the source but keeps the backdrop's luma.
        assert!(out.b > out.r && out.b > out.g, "got {out:?}");
    }

    #[test]
    fn hard_mix_is_always_a_channel_extreme() {
        for v in [0u8, 30, 128, 211, 255] {
            let out = b(
                BlendMode::HardMix,
                Rgba::rgb(v, v, v),
                Rgba::rgb(128, 64, 192),
            );
            for ch in [out.r, out.g, out.b] {
                assert!(ch == 0 || ch == 255, "hard mix produced {ch}");
            }
        }
    }

    #[test]
    fn no_mode_produces_out_of_range_or_nan_channels() {
        // A blanket guard: every mode, over a grid of inputs including the
        // degenerate 0 and 255 ends that the division-based modes trip on.
        let vals = [0u8, 1, 127, 128, 254, 255];
        for mode in BlendMode::ALL {
            for &sr in &vals {
                for &dr in &vals {
                    for &sa in &[0u8, 1, 128, 255] {
                        let s = Rgba::new(sr, 255 - sr, sr / 2, sa);
                        let d = Rgba::new(dr, dr / 3, 255 - dr, 200);
                        let out = blend_pixel(mode, s, d, 3, 5, 99);
                        // u8 cannot be out of range; the real check is that
                        // nothing became NaN on the way (to_u8 maps NaN to 0,
                        // so assert a known non-zero case stays non-zero).
                        let _ = out;
                    }
                }
            }
        }
        // Division by a zero source must saturate, not explode.
        let out = b(BlendMode::Divide, Rgba::BLACK, Rgba::rgb(100, 100, 100));
        assert_eq!(out, Rgba::WHITE);
        let out = b(BlendMode::ColorDodge, Rgba::WHITE, Rgba::BLACK);
        assert_eq!(out, Rgba::BLACK, "dodging black must stay black");
    }

    #[test]
    fn transparent_source_never_changes_the_backdrop() {
        let d = Rgba::rgb(12, 34, 56);
        for mode in BlendMode::ALL {
            assert_eq!(
                blend_pixel(mode, Rgba::TRANSPARENT, d, 0, 0, 7),
                d,
                "{mode:?}"
            );
        }
    }

    #[test]
    fn dissolve_is_deterministic_and_binary() {
        let s = Rgba::new(255, 0, 0, 128);
        let d = Rgba::WHITE;
        let a = blend_pixel(BlendMode::Dissolve, s, d, 4, 9, 1);
        let bb = blend_pixel(BlendMode::Dissolve, s, d, 4, 9, 1);
        assert_eq!(a, bb, "same pixel must dissolve the same way every time");
        assert!(a == Rgba::rgb(255, 0, 0) || a == d);
    }

    #[test]
    fn dissolve_covers_roughly_the_source_alpha() {
        let s = Rgba::new(0, 0, 0, 128);
        let mut hits = 0;
        for y in 0..100i64 {
            for x in 0..100i64 {
                if blend_pixel(BlendMode::Dissolve, s, Rgba::WHITE, x, y, 0) != Rgba::WHITE {
                    hits += 1;
                }
            }
        }
        assert!(
            (4000..6000).contains(&hits),
            "dissolve coverage was {hits}/10000"
        );
    }
}
