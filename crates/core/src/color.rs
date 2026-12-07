//! Colour primitives.
//!
//! Pixels are straight (non-premultiplied) 8-bit RGBA. Straight alpha keeps the
//! round trip through PNG lossless and keeps blend-mode maths readable; the
//! compositor premultiplies internally where it needs to.

use serde::{Deserialize, Serialize};

/// An 8-bit straight-alpha RGBA colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);
    pub const BLACK: Rgba = Rgba::new(0, 0, 0, 255);
    pub const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub const fn from_array(a: [u8; 4]) -> Self {
        Self::new(a[0], a[1], a[2], a[3])
    }

    /// Rec. 601 luma, the weighting Photoshop uses for Desaturate and for the
    /// luminosity family of blend modes.
    pub fn luma(self) -> f32 {
        0.299 * self.r as f32 + 0.587 * self.g as f32 + 0.114 * self.b as f32
    }

    /// Parses `#rgb`, `#rrggbb` or `#rrggbbaa`, with or without the leading `#`.
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        match s.len() {
            3 => {
                let d = |i: usize| u8::from_str_radix(&s[i..i + 1], 16).ok().map(|v| v * 17);
                Some(Self::rgb(d(0)?, d(1)?, d(2)?))
            }
            6 => Some(Self::rgb(b(0)?, b(2)?, b(4)?)),
            8 => Some(Self::new(b(0)?, b(2)?, b(4)?, b(6)?)),
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Clamps and rounds a float channel to 8 bits.
#[inline]
pub fn to_u8(v: f32) -> u8 {
    // `clamp` first so NaN cannot reach the cast (NaN as u8 is 0, which would
    // silently turn a bad filter value into black rather than flagging it).
    if v.is_nan() {
        return 0;
    }
    v.clamp(0.0, 255.0).round() as u8
}

/// Linear interpolation between two 8-bit channels, `t` in `0..=1`.
#[inline]
pub fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    to_u8(a as f32 + (b as f32 - a as f32) * t)
}

/// RGB in `0..=255` to HSL with hue in `0..1`, saturation and lightness in `0..1`.
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h, s, l)
}

/// Inverse of [`rgb_to_hsl`]. Hue wraps, saturation and lightness are clamped.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s == 0.0 {
        let v = to_u8(l * 255.0);
        return (v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let f = |mut t: f32| {
        t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        to_u8(v * 255.0)
    };
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_hex_length() {
        assert_eq!(Rgba::from_hex("#f00"), Some(Rgba::rgb(255, 0, 0)));
        assert_eq!(Rgba::from_hex("00ff00"), Some(Rgba::rgb(0, 255, 0)));
        assert_eq!(Rgba::from_hex("#0000ff80"), Some(Rgba::new(0, 0, 255, 128)));
        assert_eq!(Rgba::from_hex("#xyz"), None);
        assert_eq!(Rgba::from_hex("12345"), None);
    }

    #[test]
    fn hex_round_trips() {
        let c = Rgba::rgb(18, 52, 86);
        assert_eq!(Rgba::from_hex(&c.to_hex()), Some(c));
    }

    #[test]
    fn hsl_round_trips_within_one_step() {
        for &(r, g, b) in &[
            (255, 0, 0),
            (12, 200, 90),
            (7, 7, 7),
            (255, 255, 255),
            (0, 0, 0),
        ] {
            let (h, s, l) = rgb_to_hsl(r, g, b);
            let (r2, g2, b2) = hsl_to_rgb(h, s, l);
            assert!(
                (r as i32 - r2 as i32).abs() <= 1
                    && (g as i32 - g2 as i32).abs() <= 1
                    && (b as i32 - b2 as i32).abs() <= 1,
                "{:?} -> {:?}",
                (r, g, b),
                (r2, g2, b2)
            );
        }
    }

    #[test]
    fn to_u8_is_total() {
        assert_eq!(to_u8(f32::NAN), 0);
        assert_eq!(to_u8(-5.0), 0);
        assert_eq!(to_u8(900.0), 255);
        assert_eq!(to_u8(127.6), 128);
    }
}
