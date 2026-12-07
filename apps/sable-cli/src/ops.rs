//! Parsing the short operation syntax used on the command line.
//!
//! An operation is `name` or `name:key=value,key=value`, for example
//! `blur:radius=4` or `levels:black=10,white=240,gamma=1.2`. Each one maps to
//! exactly one [`Command`], so the CLI cannot drift away from what the app
//! does: there is one implementation of every edit.

use anyhow::{anyhow, bail, Context, Result};
use sable_core::prelude::*;
use std::collections::BTreeMap;

/// Every operation name, with its parameters, for `--help` and the docs.
pub const CATALOG: &[(&str, &str)] = &[
    ("blur", "radius=<px>"),
    ("motion-blur", "angle=<deg>,distance=<px>"),
    ("sharpen", "amount=<0..5>,radius=<px>"),
    ("noise", "amount=<0..100>,mono=<true|false>"),
    ("pixelate", "size=<px>"),
    ("emboss", ""),
    ("find-edges", ""),
    ("vignette", "amount=<0..100>"),
    ("bulge", "amount=<-100..100>"),
    ("twirl", "angle=<-720..720>"),
    ("ripple", "amount=<-40..40>,size=<px>"),
    ("wave", "amplitude=<px>,wavelength=<px>"),
    ("high-pass", "radius=<px>"),
    ("halftone", "size=<px>"),
    ("solarize", ""),
    ("clouds", "scale=<px>"),
    (
        "brightness-contrast",
        "brightness=<-100..100>,contrast=<-100..100>",
    ),
    ("levels", "black=<0..255>,white=<0..255>,gamma=<0.1..10>"),
    ("exposure", "stops=<-5..5>"),
    (
        "hue-saturation",
        "hue=<-180..180>,saturation=<-100..100>,lightness=<-100..100>",
    ),
    ("vibrance", "amount=<-100..100>"),
    (
        "color-balance",
        "red=<-100..100>,green=<-100..100>,blue=<-100..100>",
    ),
    ("invert", ""),
    ("grayscale", ""),
    ("sepia", ""),
    ("posterize", "levels=<2..255>"),
    ("threshold", "level=<0..255>"),
    ("gradient-map", "shadow=<#hex>,highlight=<#hex>"),
    ("resize", "width=<px>,height=<px>"),
    ("canvas", "width=<px>,height=<px>,x=<px>,y=<px>"),
    ("crop", "x=<px>,y=<px>,width=<px>,height=<px>"),
    ("rotate", "turns=<0..3>"),
    ("flip", "axis=<h|v>"),
    ("fill", "color=<#hex>"),
    ("flatten", ""),
    ("content-aware-fill", "(fills the current selection)"),
    ("content-aware-scale", "width=<px>,height=<px>"),
    ("spot-heal", "x=<px>,y=<px>,size=<px>"),
    (
        "liquify",
        "x=<px>,y=<px>,radius=<px>,strength=<0..1>,mode=<push|bloat|pucker|twirl-cw|twirl-ccw|reconstruct>,steps=<n>,to-x=<px>,to-y=<px>",
    ),
    ("color-range", "color=<#hex>,fuzziness=<0..200>"),
    ("select-similar", "tolerance=<0..255> (needs a selection)"),
    ("grow-selection", "tolerance=<0..255> (needs a selection)"),
    ("smooth-selection", "radius=<px>"),
    ("refine-edge", "smooth=<px>,feather=<px>,contrast=<0..100>,shift=<px>"),
    ("shadows-highlights", "shadows=<0..100>,highlights=<0..100>"),
    ("photo-filter", "color=<#hex>,density=<0..100>"),
    (
        "black-white",
        "reds=,yellows=,greens=,cyans=,blues=,magentas= (each -200..300)",
    ),
    (
        "selective-color",
        "range=<reds|yellows|greens|cyans|blues|magentas|whites|neutrals|blacks>,cyan=,magenta=,yellow=,black= (each -100..100)",
    ),
    ("median", "radius=<1..10>"),
    ("lens-blur", "radius=<px>"),
    ("surface-blur", "radius=<px>,threshold=<0..255>"),
    ("smart-sharpen", "amount=<0..5>,radius=<px>,reduce-noise=<0..100>"),
    ("lens-correction", "distortion=<-100..100>"),
    ("perspective-crop", "x1..y4=<px corners TL,TR,BR,BL>,width=<px>,height=<px>"),
    ("perspective-warp", "from-x1..from-y4=<px>,to-x1..to-y4=<px> (corners TL,TR,BR,BL)"),
    ("match-color", "source=<image path>,intensity=<0..100>,luminance=<0..200>,neutralize=<bool>"),
    ("oil-paint", "radius=<1..8>,levels=<4..64>"),
    ("crystallize", "size=<px>"),
    ("iris-blur", "x=<px>,y=<px>,rx=<px>,ry=<px>,angle=<deg>,feather=<0..2>,radius=<px>"),
    ("tilt-shift", "x=<px>,y=<px>,angle=<deg>,focus=<px>,feather=<px>,radius=<px>"),
    ("spin-blur", "x=<px>,y=<px>,angle=<deg>"),
    ("path-blur", "x1=<px>,y1=<px>,x2=<px>,y2=<px>,speed=<px>"),
    ("gradient-stops", "kind=<linear|radial|angle|reflected|diamond>,x1=<px>,y1=<px>,x2=<px>,y2=<px>,stops=<#hex@pos;#hex@pos...>,opacity=<0..1>,reverse=<bool>"),
    ("add-comp", "name=<text>"),
    ("apply-comp", "index=<n>"),
    ("update-comp", "index=<n>"),
    ("delete-comp", "index=<n>"),
    ("add-slice", "name=<text>,x=<px>,y=<px>,width=<px>,height=<px>"),
    ("add-artboard", "name=<text>,x=<px>,y=<px>,width=<px>,height=<px>,background=<#hex>"),
    ("remove-slice", "index=<n>"),
    ("remove-artboard", "index=<n>"),
    ("red-eye", "x=<px>,y=<px>,radius=<px>,darken=<0..100>"),
    ("magic-erase", "x=<px>,y=<px>,tolerance=<0..255>,contiguous=<bool>"),
    ("background-erase", "x1=<px>,y1=<px>,x2=<px>,y2=<px>,size=<px>,tolerance=<0..255>"),
    ("mixer-brush", "x1=<px>,y1=<px>,x2=<px>,y2=<px>,size=<px>,color=<#hex>,wet=<0..100>,load=<0..100>,mix=<0..100>"),
    ("heal", "x=<px>,y=<px>,source-x=<px>,source-y=<px>,size=<px>"),
    ("patch", "dx=<px>,dy=<px> (fills the selection from that far away)"),
    ("content-aware-move", "dx=<px>,dy=<px> (moves the selection)"),
    ("merge-visible", ""),
    ("stamp-visible", ""),
    ("delete-hidden", ""),
    ("layer-via-copy", "(needs a selection)"),
    ("layer-via-cut", "(needs a selection)"),
    ("guide", "axis=<h|v>,position=<px>"),
    ("clear-guides", ""),
];

pub fn catalog_help() -> String {
    let mut s = String::from("Operations (use with --op, repeatable):\n");
    for (name, params) in CATALOG {
        if params.is_empty() {
            s.push_str(&format!("  {name}\n"));
        } else {
            s.push_str(&format!("  {name}:{params}\n"));
        }
    }
    s.push_str("\nExample: --op blur:radius=3 --op levels:black=12,white=243\n");
    s
}

struct Args {
    name: String,
    map: BTreeMap<String, String>,
}

impl Args {
    fn parse(spec: &str) -> Result<Args> {
        let (name, rest) = match spec.split_once(':') {
            Some((n, r)) => (n.trim(), r),
            None => (spec.trim(), ""),
        };
        if name.is_empty() {
            bail!("empty operation name in {spec:?}");
        }
        let mut map = BTreeMap::new();
        for pair in rest.split(',').filter(|p| !p.trim().is_empty()) {
            let (k, v) = pair
                .split_once('=')
                .ok_or_else(|| anyhow!("{pair:?} should look like key=value"))?;
            map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        Ok(Args {
            name: name.to_ascii_lowercase(),
            map,
        })
    }

    fn text(&self, key: &str) -> Result<String> {
        self.map
            .get(key)
            .cloned()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| anyhow!("this operation needs {key}=<text>"))
    }

    fn need_u32(&self, key: &str) -> Result<u32> {
        if !self.map.contains_key(key) {
            bail!("this operation needs {key}=<pixels>");
        }
        self.u32(key, 0)
    }

    fn f32(&self, key: &str, default: f32) -> Result<f32> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .with_context(|| format!("{key}={v:?} is not a number")),
        }
    }

    fn u32(&self, key: &str, default: u32) -> Result<u32> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .with_context(|| format!("{key}={v:?} is not a whole number")),
        }
    }

    fn i64(&self, key: &str, default: i64) -> Result<i64> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .with_context(|| format!("{key}={v:?} is not a whole number")),
        }
    }

    fn u8(&self, key: &str, default: u8) -> Result<u8> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .with_context(|| format!("{key}={v:?} is not 0..255")),
        }
    }

    fn bool(&self, key: &str, default: bool) -> Result<bool> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => match v.to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" | "on" => Ok(true),
                "false" | "no" | "0" | "off" => Ok(false),
                other => bail!("{key}={other:?} should be true or false"),
            },
        }
    }

    /// Four corners named `<prefix>x1`, `<prefix>y1` ... `<prefix>y4`.
    fn quad(&self, prefix: &str) -> Result<[(f32, f32); 4]> {
        let mut q = [(0.0, 0.0); 4];
        for (i, corner) in q.iter_mut().enumerate() {
            let n = i + 1;
            let get = |axis: &str| -> Result<f32> {
                let key = format!("{prefix}{axis}{n}");
                let v = self
                    .map
                    .get(&key)
                    .ok_or_else(|| anyhow!("{} needs {key}=<px>", self.name))?;
                v.parse()
                    .with_context(|| format!("{key}={v:?} is not a number"))
            };
            *corner = (get("x")?, get("y")?);
        }
        Ok(q)
    }

    fn color(&self, key: &str, default: Rgba) -> Result<Rgba> {
        match self.map.get(key) {
            None => Ok(default),
            Some(v) => Rgba::from_hex(v).ok_or_else(|| anyhow!("{key}={v:?} is not a hex colour")),
        }
    }

    /// Rejects parameters we do not understand, rather than ignoring a typo
    /// and silently producing the wrong image.
    fn reject_unknown(&self, allowed: &[&str]) -> Result<()> {
        for k in self.map.keys() {
            if !allowed.contains(&k.as_str()) {
                bail!(
                    "{} has no parameter {k:?} (expected: {})",
                    self.name,
                    if allowed.is_empty() {
                        "none".into()
                    } else {
                        allowed.join(", ")
                    }
                );
            }
        }
        Ok(())
    }
}

/// Turns one `name:key=value` spec into a command.
pub fn parse_op(spec: &str) -> Result<Command> {
    let a = Args::parse(spec)?;
    let cmd = match a.name.as_str() {
        "blur" | "gaussian-blur" => {
            a.reject_unknown(&["radius"])?;
            Command::ApplyFilter {
                filter: Filter::GaussianBlur {
                    radius: a.f32("radius", 4.0)?,
                },
            }
        }
        "motion-blur" => {
            a.reject_unknown(&["angle", "distance"])?;
            Command::ApplyFilter {
                filter: Filter::MotionBlur {
                    angle: a.f32("angle", 0.0)?,
                    distance: a.f32("distance", 12.0)?,
                },
            }
        }
        "sharpen" => {
            a.reject_unknown(&["amount", "radius"])?;
            Command::ApplyFilter {
                filter: Filter::Sharpen {
                    amount: a.f32("amount", 1.0)?,
                    radius: a.f32("radius", 2.0)?,
                },
            }
        }
        "noise" => {
            a.reject_unknown(&["amount", "mono", "monochrome"])?;
            Command::ApplyFilter {
                filter: Filter::AddNoise {
                    amount: a.f32("amount", 15.0)?,
                    monochrome: a.bool("mono", a.bool("monochrome", true)?)?,
                },
            }
        }
        "pixelate" => {
            a.reject_unknown(&["size"])?;
            Command::ApplyFilter {
                filter: Filter::Pixelate {
                    size: a.u32("size", 8)?,
                },
            }
        }
        "emboss" => {
            a.reject_unknown(&[])?;
            Command::ApplyFilter {
                filter: Filter::Emboss,
            }
        }
        "find-edges" | "edges" => {
            a.reject_unknown(&[])?;
            Command::ApplyFilter {
                filter: Filter::FindEdges,
            }
        }
        "vignette" => {
            a.reject_unknown(&["amount"])?;
            Command::ApplyFilter {
                filter: Filter::Vignette {
                    amount: a.f32("amount", 50.0)?,
                },
            }
        }
        "twirl" => {
            a.reject_unknown(&["angle"])?;
            Command::ApplyFilter {
                filter: Filter::Twirl {
                    angle: a.f32("angle", 120.0)?,
                },
            }
        }
        "ripple" => {
            a.reject_unknown(&["amount", "size"])?;
            Command::ApplyFilter {
                filter: Filter::Ripple {
                    amount: a.f32("amount", 6.0)?,
                    size: a.f32("size", 24.0)?,
                },
            }
        }
        "wave" => {
            a.reject_unknown(&["amplitude", "wavelength"])?;
            Command::ApplyFilter {
                filter: Filter::Wave {
                    amplitude: a.f32("amplitude", 8.0)?,
                    wavelength: a.f32("wavelength", 60.0)?,
                },
            }
        }
        "high-pass" => {
            a.reject_unknown(&["radius"])?;
            Command::ApplyFilter {
                filter: Filter::HighPass {
                    radius: a.f32("radius", 4.0)?,
                },
            }
        }
        "halftone" => {
            a.reject_unknown(&["size"])?;
            Command::ApplyFilter {
                filter: Filter::Halftone {
                    size: a.u32("size", 8)?,
                },
            }
        }
        "solarize" => {
            a.reject_unknown(&[])?;
            Command::ApplyFilter {
                filter: Filter::Solarize,
            }
        }
        "clouds" => {
            a.reject_unknown(&["scale"])?;
            Command::ApplyFilter {
                filter: Filter::Clouds {
                    scale: a.f32("scale", 80.0)?,
                },
            }
        }
        "bulge" | "pinch" => {
            a.reject_unknown(&["amount"])?;
            Command::ApplyFilter {
                filter: Filter::Bulge {
                    amount: a.f32("amount", 40.0)?,
                },
            }
        }
        "brightness-contrast" | "bc" => {
            a.reject_unknown(&["brightness", "contrast"])?;
            Command::Adjust {
                adjustment: Adjustment::BrightnessContrast {
                    brightness: a.f32("brightness", 0.0)?,
                    contrast: a.f32("contrast", 0.0)?,
                },
            }
        }
        "levels" => {
            a.reject_unknown(&["black", "white", "gamma"])?;
            Command::Adjust {
                adjustment: Adjustment::Levels {
                    black: a.u8("black", 0)?,
                    white: a.u8("white", 255)?,
                    gamma: a.f32("gamma", 1.0)?,
                },
            }
        }
        "exposure" => {
            a.reject_unknown(&["stops"])?;
            Command::Adjust {
                adjustment: Adjustment::Exposure {
                    stops: a.f32("stops", 0.0)?,
                },
            }
        }
        "hue-saturation" | "hsl" => {
            a.reject_unknown(&["hue", "saturation", "lightness"])?;
            Command::Adjust {
                adjustment: Adjustment::HueSaturation {
                    hue: a.f32("hue", 0.0)?,
                    saturation: a.f32("saturation", 0.0)?,
                    lightness: a.f32("lightness", 0.0)?,
                },
            }
        }
        "vibrance" => {
            a.reject_unknown(&["amount"])?;
            Command::Adjust {
                adjustment: Adjustment::Vibrance {
                    amount: a.f32("amount", 25.0)?,
                },
            }
        }
        "color-balance" => {
            a.reject_unknown(&["red", "green", "blue"])?;
            Command::Adjust {
                adjustment: Adjustment::ColorBalance {
                    red: a.f32("red", 0.0)?,
                    green: a.f32("green", 0.0)?,
                    blue: a.f32("blue", 0.0)?,
                },
            }
        }
        "invert" => {
            a.reject_unknown(&[])?;
            Command::Adjust {
                adjustment: Adjustment::Invert,
            }
        }
        "grayscale" | "greyscale" | "desaturate" => {
            a.reject_unknown(&[])?;
            Command::Adjust {
                adjustment: Adjustment::Desaturate,
            }
        }
        "sepia" => {
            a.reject_unknown(&[])?;
            Command::Adjust {
                adjustment: Adjustment::Sepia,
            }
        }
        "posterize" => {
            a.reject_unknown(&["levels"])?;
            Command::Adjust {
                adjustment: Adjustment::Posterize {
                    levels: a.u8("levels", 4)?,
                },
            }
        }
        "threshold" => {
            a.reject_unknown(&["level"])?;
            Command::Adjust {
                adjustment: Adjustment::Threshold {
                    level: a.u8("level", 128)?,
                },
            }
        }
        "gradient-map" => {
            a.reject_unknown(&["shadow", "highlight"])?;
            Command::Adjust {
                adjustment: Adjustment::GradientMap {
                    shadow: a.color("shadow", Rgba::BLACK)?,
                    highlight: a.color("highlight", Rgba::WHITE)?,
                },
            }
        }
        "resize" => {
            a.reject_unknown(&["width", "height"])?;
            let (w, h) = (a.u32("width", 0)?, a.u32("height", 0)?);
            if w == 0 || h == 0 {
                bail!("resize needs width= and height= (both above zero)");
            }
            Command::Resize {
                width: w,
                height: h,
            }
        }
        "canvas" => {
            a.reject_unknown(&["width", "height", "x", "y"])?;
            let (w, h) = (a.u32("width", 0)?, a.u32("height", 0)?);
            if w == 0 || h == 0 {
                bail!("canvas needs width= and height= (both above zero)");
            }
            Command::ResizeCanvas {
                width: w,
                height: h,
                offset: (a.i64("x", 0)?, a.i64("y", 0)?),
            }
        }
        "crop" => {
            a.reject_unknown(&["x", "y", "width", "height"])?;
            let (w, h) = (a.u32("width", 0)?, a.u32("height", 0)?);
            if w == 0 || h == 0 {
                bail!("crop needs width= and height= (both above zero)");
            }
            Command::Crop {
                rect: Rect::new(a.i64("x", 0)?, a.i64("y", 0)?, w, h),
            }
        }
        "rotate" => {
            a.reject_unknown(&["turns", "degrees"])?;
            let turns = match a.map.get("degrees") {
                Some(d) => {
                    let deg: i32 = d.parse().with_context(|| format!("degrees={d:?}"))?;
                    if deg % 90 != 0 {
                        bail!("rotate only supports multiples of 90 degrees");
                    }
                    deg / 90
                }
                None => a.i64("turns", 1)? as i32,
            };
            Command::Rotate {
                quarter_turns: turns,
            }
        }
        "flip" => {
            a.reject_unknown(&["axis"])?;
            let axis = a
                .map
                .get("axis")
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| "h".into());
            match axis.as_str() {
                "h" | "horizontal" | "x" => Command::Flip { horizontal: true },
                "v" | "vertical" | "y" => Command::Flip { horizontal: false },
                other => bail!("flip axis should be h or v, not {other:?}"),
            }
        }
        "fill" => {
            a.reject_unknown(&["color", "colour"])?;
            let c = match a.map.get("colour") {
                Some(v) => {
                    Rgba::from_hex(v).ok_or_else(|| anyhow!("colour={v:?} is not a hex colour"))?
                }
                None => a.color("color", Rgba::BLACK)?,
            };
            Command::Fill { color: c }
        }
        "flatten" => {
            a.reject_unknown(&[])?;
            Command::Flatten
        }
        "content-aware-fill" => {
            a.reject_unknown(&[])?;
            Command::ContentAwareFill
        }
        "content-aware-scale" => {
            a.reject_unknown(&["width", "height"])?;
            let (w, h) = (a.u32("width", 0)?, a.u32("height", 0)?);
            if w == 0 || h == 0 {
                bail!("content-aware-scale needs width= and height= (both above zero)");
            }
            Command::ContentAwareScale {
                width: w,
                height: h,
            }
        }
        "spot-heal" => {
            a.reject_unknown(&["x", "y", "size"])?;
            Command::SpotHeal {
                points: vec![(a.f32("x", 0.0)?, a.f32("y", 0.0)?)],
                size: a.f32("size", 20.0)?,
                seed: 1,
            }
        }
        "color-range" => {
            a.reject_unknown(&["color", "fuzziness"])?;
            Command::SelectColorRange {
                color: a.color("color", Rgba::rgb(255, 0, 0))?,
                fuzziness: a.u32("fuzziness", 40)?.min(255) as u8,
                mode: sable_core::selection::SelectionOp::Replace,
            }
        }
        "select-similar" | "grow-selection" => {
            a.reject_unknown(&["tolerance"])?;
            let tolerance = a.u32("tolerance", 32)?.min(255) as u8;
            if a.name == "select-similar" {
                Command::SelectSimilar { tolerance }
            } else {
                Command::GrowSelection { tolerance }
            }
        }
        "smooth-selection" => {
            a.reject_unknown(&["radius"])?;
            Command::SmoothSelection {
                radius: a.u32("radius", 3)?,
            }
        }
        "refine-edge" => {
            a.reject_unknown(&["smooth", "feather", "contrast", "shift"])?;
            Command::RefineEdge {
                smooth: a.u32("smooth", 0)?,
                feather: a.u32("feather", 0)?,
                contrast: a.f32("contrast", 0.0)?,
                shift: a.i64("shift", 0)?.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            }
        }
        "shadows-highlights" => {
            a.reject_unknown(&["shadows", "highlights"])?;
            Command::Adjust {
                adjustment: Adjustment::ShadowsHighlights {
                    shadows: a.f32("shadows", 35.0)?,
                    highlights: a.f32("highlights", 0.0)?,
                },
            }
        }
        "photo-filter" => {
            a.reject_unknown(&["color", "density"])?;
            Command::Adjust {
                adjustment: Adjustment::PhotoFilter {
                    color: a.color("color", Rgba::rgb(236, 138, 0))?,
                    density: a.f32("density", 25.0)?,
                },
            }
        }
        "black-white" => {
            a.reject_unknown(&["reds", "yellows", "greens", "cyans", "blues", "magentas"])?;
            Command::Adjust {
                adjustment: Adjustment::BlackWhite {
                    reds: a.f32("reds", 40.0)?,
                    yellows: a.f32("yellows", 60.0)?,
                    greens: a.f32("greens", 40.0)?,
                    cyans: a.f32("cyans", 60.0)?,
                    blues: a.f32("blues", 20.0)?,
                    magentas: a.f32("magentas", 80.0)?,
                },
            }
        }
        "selective-color" => {
            use sable_core::adjust::ColorRange;
            a.reject_unknown(&["range", "cyan", "magenta", "yellow", "black"])?;
            let name = a.map.get("range").map(|s| s.to_ascii_lowercase());
            let range = match name.as_deref() {
                None => ColorRange::Reds,
                Some(n) => ColorRange::ALL
                    .into_iter()
                    .find(|r| r.label().eq_ignore_ascii_case(n))
                    .ok_or_else(|| anyhow!("range={n:?} is not a colour range"))?,
            };
            Command::Adjust {
                adjustment: Adjustment::SelectiveColor {
                    range,
                    cyan: a.f32("cyan", 0.0)?,
                    magenta: a.f32("magenta", 0.0)?,
                    yellow: a.f32("yellow", 0.0)?,
                    black: a.f32("black", 0.0)?,
                },
            }
        }
        "median" => {
            a.reject_unknown(&["radius"])?;
            Command::ApplyFilter {
                filter: Filter::Median {
                    radius: a.u32("radius", 2)?,
                },
            }
        }
        "lens-blur" => {
            a.reject_unknown(&["radius"])?;
            Command::ApplyFilter {
                filter: Filter::LensBlur {
                    radius: a.f32("radius", 6.0)?,
                },
            }
        }
        "surface-blur" => {
            a.reject_unknown(&["radius", "threshold"])?;
            Command::ApplyFilter {
                filter: Filter::SurfaceBlur {
                    radius: a.f32("radius", 4.0)?,
                    threshold: a.f32("threshold", 30.0)?,
                },
            }
        }
        "smart-sharpen" => {
            a.reject_unknown(&["amount", "radius", "reduce-noise"])?;
            Command::ApplyFilter {
                filter: Filter::SmartSharpen {
                    amount: a.f32("amount", 1.5)?,
                    radius: a.f32("radius", 1.5)?,
                    reduce_noise: a.f32("reduce-noise", 20.0)?,
                },
            }
        }
        "lens-correction" => {
            a.reject_unknown(&["distortion"])?;
            Command::ApplyFilter {
                filter: Filter::LensCorrection {
                    distortion: a.f32("distortion", 10.0)?,
                },
            }
        }
        "perspective-crop" => {
            let keys = [
                "x1", "y1", "x2", "y2", "x3", "y3", "x4", "y4", "width", "height",
            ];
            a.reject_unknown(&keys)?;
            Command::PerspectiveCrop {
                quad: a.quad("")?,
                width: a.u32("width", 100)?,
                height: a.u32("height", 100)?,
            }
        }
        "perspective-warp" => {
            let keys: Vec<String> = ["from-", "to-"]
                .iter()
                .flat_map(|p| (1..=4).flat_map(move |i| [format!("{p}x{i}"), format!("{p}y{i}")]))
                .collect();
            let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
            a.reject_unknown(&refs)?;
            Command::PerspectiveWarp {
                from: a.quad("from-")?,
                to: a.quad("to-")?,
            }
        }
        "match-color" => {
            a.reject_unknown(&["source", "intensity", "luminance", "neutralize"])?;
            let path = a
                .map
                .get("source")
                .ok_or_else(|| anyhow!("match-color needs source=<image path>"))?;
            let doc = sable_io::open_any(std::path::Path::new(path))
                .with_context(|| format!("could not read the source image {path:?}"))?;
            Command::MatchColor {
                source: doc.composite()?,
                intensity: a.f32("intensity", 100.0)?,
                luminance: a.f32("luminance", 100.0)?,
                neutralize: a.bool("neutralize", false)?,
            }
        }
        "add-comp" => {
            a.reject_unknown(&["name"])?;
            Command::AddComp {
                name: a.text("name")?,
            }
        }
        "apply-comp" => {
            a.reject_unknown(&["index"])?;
            Command::ApplyComp {
                index: a.u32("index", 0)? as usize,
            }
        }
        "update-comp" => {
            a.reject_unknown(&["index"])?;
            Command::UpdateComp {
                index: a.u32("index", 0)? as usize,
            }
        }
        "delete-comp" => {
            a.reject_unknown(&["index"])?;
            Command::DeleteComp {
                index: a.u32("index", 0)? as usize,
            }
        }
        "remove-slice" => {
            a.reject_unknown(&["index"])?;
            Command::RemoveSlice {
                index: a.u32("index", 0)? as usize,
            }
        }
        "remove-artboard" => {
            a.reject_unknown(&["index"])?;
            Command::RemoveArtboard {
                index: a.u32("index", 0)? as usize,
            }
        }
        "add-slice" | "add-artboard" => {
            a.reject_unknown(&["name", "x", "y", "width", "height", "background"])?;
            let region = sable_core::regions::Region {
                name: a.text("name")?,
                x: a.i64("x", 0)? as i32,
                y: a.i64("y", 0)? as i32,
                width: a.need_u32("width")?,
                height: a.need_u32("height")?,
                background: match a.map.get("background") {
                    Some(h) => Some(
                        Rgba::from_hex(h).ok_or_else(|| anyhow!("{h:?} is not a hex colour"))?,
                    ),
                    None => None,
                },
            };
            if a.name == "add-slice" {
                Command::AddSlice { region }
            } else {
                Command::AddArtboard { region }
            }
        }
        "oil-paint" => {
            a.reject_unknown(&["radius", "levels"])?;
            Command::ApplyFilter {
                filter: Filter::OilPaint {
                    radius: a.u32("radius", 3)?,
                    levels: a.u32("levels", 20)?,
                },
            }
        }
        "crystallize" => {
            a.reject_unknown(&["size"])?;
            Command::ApplyFilter {
                filter: Filter::Crystallize {
                    size: a.u32("size", 20)?,
                },
            }
        }
        "iris-blur" => {
            a.reject_unknown(&["x", "y", "rx", "ry", "angle", "feather", "radius"])?;
            Command::BlurGallery {
                spec: sable_core::blurgallery::BlurSpec::Iris {
                    center: (a.f32("x", 0.0)?, a.f32("y", 0.0)?),
                    rx: a.f32("rx", 100.0)?,
                    ry: a.f32("ry", 100.0)?,
                    angle: a.f32("angle", 0.0)?,
                    feather: a.f32("feather", 0.5)?,
                    radius: a.f32("radius", 20.0)?,
                },
            }
        }
        "tilt-shift" => {
            a.reject_unknown(&["x", "y", "angle", "focus", "feather", "radius"])?;
            Command::BlurGallery {
                spec: sable_core::blurgallery::BlurSpec::TiltShift {
                    center: (a.f32("x", 0.0)?, a.f32("y", 0.0)?),
                    angle: a.f32("angle", 0.0)?,
                    focus: a.f32("focus", 100.0)?,
                    feather: a.f32("feather", 80.0)?,
                    radius: a.f32("radius", 20.0)?,
                },
            }
        }
        "spin-blur" => {
            a.reject_unknown(&["x", "y", "angle"])?;
            Command::BlurGallery {
                spec: sable_core::blurgallery::BlurSpec::Spin {
                    center: (a.f32("x", 0.0)?, a.f32("y", 0.0)?),
                    angle: a.f32("angle", 20.0)?,
                },
            }
        }
        "path-blur" => {
            a.reject_unknown(&["x1", "y1", "x2", "y2", "speed"])?;
            Command::BlurGallery {
                spec: sable_core::blurgallery::BlurSpec::Path {
                    points: vec![
                        (a.f32("x1", 0.0)?, a.f32("y1", 0.0)?),
                        (a.f32("x2", 100.0)?, a.f32("y2", 0.0)?),
                    ],
                    speed: a.f32("speed", 25.0)?,
                },
            }
        }
        "gradient-stops" => {
            a.reject_unknown(&[
                "kind", "x1", "y1", "x2", "y2", "stops", "opacity", "reverse",
            ])?;
            let kind = match a.map.get("kind").map(String::as_str).unwrap_or("linear") {
                "linear" => GradientKind::Linear,
                "radial" => GradientKind::Radial,
                "angle" => GradientKind::Angle,
                "reflected" => GradientKind::Reflected,
                "diamond" => GradientKind::Diamond,
                other => bail!("unknown gradient kind {other:?}"),
            };
            let text = a
                .map
                .get("stops")
                .ok_or_else(|| anyhow!("gradient-stops needs stops=#hex@pos;#hex@pos"))?;
            let mut stops = Vec::new();
            for part in text.split(';').filter(|p| !p.is_empty()) {
                let (hex, pos) = part
                    .split_once('@')
                    .ok_or_else(|| anyhow!("a stop looks like #ff0000@0.5, not {part:?}"))?;
                stops.push(sable_core::paint::GradientStop {
                    pos: pos
                        .parse()
                        .with_context(|| format!("{pos:?} is not a position"))?,
                    color: Rgba::from_hex(hex)
                        .ok_or_else(|| anyhow!("{hex:?} is not a hex colour"))?,
                });
            }
            Command::GradientStops {
                kind,
                from: (a.f32("x1", 0.0)?, a.f32("y1", 0.0)?),
                to: (a.f32("x2", 100.0)?, a.f32("y2", 0.0)?),
                stops,
                opacity: a.f32("opacity", 1.0)?,
                reverse: a.bool("reverse", false)?,
            }
        }
        "red-eye" => {
            a.reject_unknown(&["x", "y", "radius", "darken"])?;
            Command::RedEye {
                x: a.f32("x", 0.0)?,
                y: a.f32("y", 0.0)?,
                radius: a.f32("radius", 10.0)?,
                darken: a.f32("darken", 70.0)?,
            }
        }
        "magic-erase" => {
            a.reject_unknown(&["x", "y", "tolerance", "contiguous"])?;
            Command::MagicEraser {
                x: a.i64("x", 0)?,
                y: a.i64("y", 0)?,
                tolerance: a.u8("tolerance", 32)?,
                contiguous: a.bool("contiguous", true)?,
            }
        }
        "background-erase" => {
            a.reject_unknown(&["x1", "y1", "x2", "y2", "size", "tolerance"])?;
            let (x1, y1) = (a.f32("x1", 0.0)?, a.f32("y1", 0.0)?);
            Command::BackgroundErase {
                points: vec![(x1, y1, 1.0), (a.f32("x2", x1)?, a.f32("y2", y1)?, 1.0)],
                brush: Brush {
                    size: a.f32("size", 30.0)?,
                    ..Brush::default()
                },
                tolerance: a.u8("tolerance", 32)?,
            }
        }
        "mixer-brush" => {
            a.reject_unknown(&[
                "x1", "y1", "x2", "y2", "size", "color", "wet", "load", "mix",
            ])?;
            let (x1, y1) = (a.f32("x1", 0.0)?, a.f32("y1", 0.0)?);
            Command::MixerBrush {
                points: vec![(x1, y1, 1.0), (a.f32("x2", x1)?, a.f32("y2", y1)?, 1.0)],
                brush: Brush {
                    size: a.f32("size", 30.0)?,
                    ..Brush::default()
                },
                color: a.color("color", Rgba::BLACK)?,
                wetness: a.f32("wet", 60.0)?,
                load: a.f32("load", 80.0)?,
                mix: a.f32("mix", 70.0)?,
            }
        }
        "heal" => {
            a.reject_unknown(&["x", "y", "source-x", "source-y", "size"])?;
            let (x, y) = (a.f32("x", 0.0)?, a.f32("y", 0.0)?);
            Command::HealFrom {
                points: vec![(x, y)],
                size: a.f32("size", 20.0)?,
                offset: (a.f32("source-x", x)? - x, a.f32("source-y", y)? - y),
                seed: 1,
            }
        }
        "patch" => {
            a.reject_unknown(&["dx", "dy"])?;
            Command::Patch {
                dx: a.i64("dx", 0)?,
                dy: a.i64("dy", 0)?,
            }
        }
        "content-aware-move" => {
            a.reject_unknown(&["dx", "dy"])?;
            Command::ContentAwareMove {
                dx: a.i64("dx", 0)?,
                dy: a.i64("dy", 0)?,
            }
        }
        "merge-visible" => {
            a.reject_unknown(&[])?;
            Command::MergeVisible
        }
        "stamp-visible" => {
            a.reject_unknown(&[])?;
            Command::StampVisible
        }
        "delete-hidden" => {
            a.reject_unknown(&[])?;
            Command::DeleteHiddenLayers
        }
        "layer-via-copy" | "layer-via-cut" => {
            a.reject_unknown(&[])?;
            Command::LayerViaSelection {
                cut: a.name == "layer-via-cut",
            }
        }
        "liquify" => {
            use sable_core::liquify::{Mode, Stroke};
            a.reject_unknown(&[
                "x", "y", "to-x", "to-y", "radius", "strength", "mode", "steps",
            ])?;
            let mode = match a.map.get("mode").map(|m| m.to_ascii_lowercase()).as_deref() {
                None | Some("push") | Some("forward-warp") => Mode::Push,
                Some("bloat") => Mode::Bloat,
                Some("pucker") => Mode::Pucker,
                Some("twirl-cw") | Some("twirl") => Mode::TwirlClockwise,
                Some("twirl-ccw") => Mode::TwirlCounterClockwise,
                Some("reconstruct") => Mode::Reconstruct,
                Some(other) => bail!(
                    "liquify mode should be push, bloat, pucker, twirl-cw, twirl-ccw or \
                     reconstruct, not {other:?}"
                ),
            };
            let from = (a.f32("x", 0.0)?, a.f32("y", 0.0)?);
            let radius = a.f32("radius", 40.0)?;
            let strength = a.f32("strength", 0.6)?;
            let stroke = if a.map.contains_key("to-x") || a.map.contains_key("to-y") {
                let to = (a.f32("to-x", from.0)?, a.f32("to-y", from.1)?);
                Stroke {
                    mode,
                    points: vec![from, to],
                    radius,
                    strength,
                    steps: 1,
                }
            } else {
                Stroke::dab(mode, from, radius, strength, a.u32("steps", 1)?)
            };
            Command::Liquify {
                strokes: vec![stroke],
                frozen: Vec::new(),
            }
        }
        "guide" => {
            a.reject_unknown(&["axis", "position"])?;
            let position = match a.map.get("position") {
                Some(_) => a.f32("position", 0.0)?,
                None => bail!("guide needs position="),
            };
            let vertical = match a.map.get("axis").map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("v") | Some("vertical") | Some("x") => true,
                Some("h") | Some("horizontal") | Some("y") => false,
                Some(other) => bail!("guide axis should be h or v, not {other:?}"),
                None => bail!("guide needs axis=h or axis=v"),
            };
            Command::AddGuide { vertical, position }
        }
        "clear-guides" => {
            a.reject_unknown(&[])?;
            Command::ClearGuides
        }
        other => bail!("unknown operation {other:?}\n\n{}", catalog_help()),
    };
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_entry_parses_with_its_defaults() {
        for (name, params) in CATALOG {
            // Names that need arguments are listed with them; supply a value.
            let spec = match *name {
                "resize" => "resize:width=10,height=10".to_string(),
                "canvas" => "canvas:width=10,height=10".to_string(),
                "crop" => "crop:x=0,y=0,width=5,height=5".to_string(),
                "content-aware-scale" => "content-aware-scale:width=5,height=5".to_string(),
                "spot-heal" => "spot-heal:x=1,y=1".to_string(),
                "liquify" => "liquify:x=1,y=1".to_string(),
                "guide" => "guide:axis=v,position=3".to_string(),
                "perspective-crop" => "perspective-crop:x1=0,y1=0,x2=9,y2=0,x3=9,y3=9,x4=0,y4=9,width=5,height=5".to_string(),
                "perspective-warp" => "perspective-warp:from-x1=0,from-y1=0,from-x2=9,from-y2=0,from-x3=9,from-y3=9,from-x4=0,from-y4=9,to-x1=1,to-y1=0,to-x2=9,to-y2=0,to-x3=9,to-y3=9,to-x4=0,to-y4=9".to_string(),
                "add-comp" => "add-comp:name=Draft".to_string(),
                "add-slice" | "add-artboard" => format!("{name}:name=a,width=4,height=4"),
                "gradient-stops" => {
                    "gradient-stops:stops=#000000@0;#ffffff@1,x2=9".to_string()
                }
                "match-color" => continue, // reads a file; covered below
                _ => name.to_string(),
            };
            parse_op(&spec).unwrap_or_else(|e| panic!("{name} ({params}) failed: {e}"));
        }
    }

    #[test]
    fn perspective_ops_read_their_corners_and_match_color_reads_its_file() {
        assert!(matches!(
            parse_op("perspective-crop:x1=1,y1=2,x2=9,y2=2,x3=9,y3=9,x4=1,y4=9,width=8,height=7")
                .unwrap(),
            Command::PerspectiveCrop {
                width: 8,
                height: 7,
                ..
            }
        ));
        assert!(
            parse_op("perspective-crop:x1=1").is_err(),
            "missing corners are named"
        );
        assert!(parse_op("match-color").is_err(), "needs a source");
        assert!(parse_op("match-color:source=/definitely/not/here.png").is_err());
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("warm.png");
        sable_io::raster::save_pixmap(
            &Pixmap::filled(3, 3, Rgba::rgb(200, 100, 50)).unwrap(),
            &p,
            sable_io::ExportFormat::Png,
        )
        .unwrap();
        let cmd = parse_op(&format!("match-color:source={},intensity=50", p.display())).unwrap();
        assert!(matches!(cmd, Command::MatchColor { intensity, .. } if intensity == 50.0));
    }

    #[test]
    fn comp_and_region_ops_are_read() {
        assert!(matches!(
            parse_op("add-comp:name=Draft").unwrap(),
            Command::AddComp { .. }
        ));
        assert!(matches!(
            parse_op("apply-comp:index=1").unwrap(),
            Command::ApplyComp { index: 1 }
        ));
        assert!(parse_op("add-comp").is_err(), "a comp needs a name");
        assert!(matches!(
            parse_op("add-slice:name=a,x=1,y=2,width=3,height=4").unwrap(),
            Command::AddSlice { .. }
        ));
        assert!(matches!(
            parse_op("add-artboard:name=a,width=3,height=4,background=#ff0000").unwrap(),
            Command::AddArtboard { region } if region.background.is_some()
        ));
        assert!(
            parse_op("add-slice:name=a,width=3").is_err(),
            "needs a height"
        );
    }

    #[test]
    fn the_painting_ops_are_read() {
        assert!(matches!(
            parse_op("magic-erase:x=3,y=4,tolerance=10,contiguous=false").unwrap(),
            Command::MagicEraser {
                x: 3,
                y: 4,
                tolerance: 10,
                contiguous: false
            }
        ));
        assert!(matches!(
            parse_op("mixer-brush:x1=1,y1=2,x2=9,y2=2,color=#0000ff").unwrap(),
            Command::MixerBrush { .. }
        ));
        assert!(parse_op("red-eye:radius=nope").is_err());
        assert!(parse_op("background-erase:colour=red").is_err());
    }

    #[test]
    fn parameters_are_read() {
        assert_eq!(
            parse_op("blur:radius=7.5").unwrap(),
            Command::ApplyFilter {
                filter: Filter::GaussianBlur { radius: 7.5 }
            }
        );
        assert_eq!(
            parse_op("levels:black=10,white=240,gamma=1.5").unwrap(),
            Command::Adjust {
                adjustment: Adjustment::Levels {
                    black: 10,
                    white: 240,
                    gamma: 1.5
                }
            }
        );
    }

    #[test]
    fn the_retouch_and_layer_ops_parse_to_their_commands() {
        assert_eq!(
            parse_op("patch:dx=-12,dy=7").unwrap(),
            Command::Patch { dx: -12, dy: 7 }
        );
        assert_eq!(
            parse_op("content-aware-move:dx=30,dy=0").unwrap(),
            Command::ContentAwareMove { dx: 30, dy: 0 }
        );
        assert_eq!(
            parse_op("heal:x=20,y=10,source-x=50,source-y=40,size=12").unwrap(),
            Command::HealFrom {
                points: vec![(20.0, 10.0)],
                size: 12.0,
                offset: (30.0, 30.0),
                seed: 1
            }
        );
        assert_eq!(parse_op("merge-visible").unwrap(), Command::MergeVisible);
        assert_eq!(parse_op("stamp-visible").unwrap(), Command::StampVisible);
        assert_eq!(
            parse_op("delete-hidden").unwrap(),
            Command::DeleteHiddenLayers
        );
        assert_eq!(
            parse_op("layer-via-cut").unwrap(),
            Command::LayerViaSelection { cut: true }
        );
    }

    #[test]
    fn the_selection_adjustment_and_filter_ops_parse() {
        use sable_core::adjust::ColorRange;
        assert_eq!(
            parse_op("color-range:color=#ff0000,fuzziness=50").unwrap(),
            Command::SelectColorRange {
                color: Rgba::rgb(255, 0, 0),
                fuzziness: 50,
                mode: sable_core::selection::SelectionOp::Replace
            }
        );
        assert_eq!(
            parse_op("select-similar:tolerance=10").unwrap(),
            Command::SelectSimilar { tolerance: 10 }
        );
        assert_eq!(
            parse_op("grow-selection:tolerance=10").unwrap(),
            Command::GrowSelection { tolerance: 10 }
        );
        assert_eq!(
            parse_op("smooth-selection:radius=4").unwrap(),
            Command::SmoothSelection { radius: 4 }
        );
        assert_eq!(
            parse_op("refine-edge:smooth=2,feather=3,contrast=50,shift=-1").unwrap(),
            Command::RefineEdge {
                smooth: 2,
                feather: 3,
                contrast: 50.0,
                shift: -1
            }
        );
        assert_eq!(
            parse_op("selective-color:range=blues,cyan=20,black=-10").unwrap(),
            Command::Adjust {
                adjustment: Adjustment::SelectiveColor {
                    range: ColorRange::Blues,
                    cyan: 20.0,
                    magenta: 0.0,
                    yellow: 0.0,
                    black: -10.0
                }
            }
        );
        assert!(parse_op("selective-color:range=purple").is_err());
        assert_eq!(
            parse_op("median:radius=3").unwrap(),
            Command::ApplyFilter {
                filter: Filter::Median { radius: 3 }
            }
        );
        assert!(matches!(
            parse_op("shadows-highlights:shadows=40").unwrap(),
            Command::Adjust {
                adjustment: Adjustment::ShadowsHighlights { .. }
            }
        ));
        assert!(matches!(
            parse_op("black-white:reds=80").unwrap(),
            Command::Adjust {
                adjustment: Adjustment::BlackWhite { reds, .. }
            } if reds == 80.0
        ));
        assert!(matches!(
            parse_op("photo-filter:color=#ec8a00,density=30").unwrap(),
            Command::Adjust {
                adjustment: Adjustment::PhotoFilter { .. }
            }
        ));
        for name in [
            "lens-blur",
            "surface-blur",
            "smart-sharpen",
            "lens-correction",
        ] {
            assert!(parse_op(name).is_ok(), "{name} should parse with defaults");
        }
    }

    #[test]
    fn names_and_keys_are_case_insensitive_and_space_tolerant() {
        assert_eq!(
            parse_op(" BLUR : RADIUS = 3 ").unwrap(),
            parse_op("blur:radius=3").unwrap()
        );
    }

    #[test]
    fn a_typo_in_a_parameter_is_an_error_not_a_silent_default() {
        let e = parse_op("blur:radus=4").unwrap_err().to_string();
        assert!(e.contains("radus"), "{e}");
    }

    #[test]
    fn an_unknown_operation_lists_the_catalogue() {
        let e = parse_op("sharpenn").unwrap_err().to_string();
        assert!(e.contains("unknown operation"), "{e}");
        assert!(
            e.contains("blur:radius"),
            "the error should show what is available"
        );
    }

    #[test]
    fn malformed_specs_are_rejected() {
        assert!(parse_op("blur:radius").is_err(), "missing = should fail");
        assert!(
            parse_op("blur:radius=abc").is_err(),
            "non-numeric should fail"
        );
        assert!(parse_op("").is_err(), "empty should fail");
        assert!(parse_op("resize").is_err(), "resize needs a size");
        assert!(
            parse_op("rotate:degrees=45").is_err(),
            "only right angles are supported"
        );
    }

    #[test]
    fn colours_accept_hex_with_or_without_hash() {
        assert_eq!(
            parse_op("fill:color=ff0000").unwrap(),
            Command::Fill {
                color: Rgba::rgb(255, 0, 0)
            }
        );
        assert!(parse_op("fill:color=notacolour").is_err());
    }

    #[test]
    fn booleans_accept_the_usual_spellings() {
        for v in ["true", "yes", "1", "on"] {
            assert_eq!(
                parse_op(&format!("noise:amount=5,mono={v}")).unwrap(),
                Command::ApplyFilter {
                    filter: Filter::AddNoise {
                        amount: 5.0,
                        monochrome: true
                    }
                }
            );
        }
        assert!(parse_op("noise:mono=maybe").is_err());
    }

    #[test]
    fn rotate_accepts_turns_or_degrees() {
        assert_eq!(
            parse_op("rotate:turns=2").unwrap(),
            Command::Rotate { quarter_turns: 2 }
        );
        assert_eq!(
            parse_op("rotate:degrees=180").unwrap(),
            Command::Rotate { quarter_turns: 2 }
        );
    }

    #[test]
    fn the_retouching_operations_parse() {
        use sable_core::liquify::{Mode, Stroke};
        assert_eq!(
            parse_op("content-aware-scale:width=40,height=30").unwrap(),
            Command::ContentAwareScale {
                width: 40,
                height: 30
            }
        );
        assert_eq!(
            parse_op("content-aware-fill").unwrap(),
            Command::ContentAwareFill
        );
        assert_eq!(
            parse_op("spot-heal:x=10,y=12,size=20").unwrap(),
            Command::SpotHeal {
                points: vec![(10.0, 12.0)],
                size: 20.0,
                seed: 1
            }
        );
        assert_eq!(
            parse_op("liquify:mode=bloat,x=5,y=6,radius=30,strength=0.5,steps=4").unwrap(),
            Command::Liquify {
                strokes: vec![Stroke::dab(Mode::Bloat, (5.0, 6.0), 30.0, 0.5, 4)],
                frozen: Vec::new()
            }
        );
        assert!(parse_op("liquify:mode=melt,x=1,y=1").is_err());
        assert_eq!(
            parse_op("liquify:x=0,y=0,to-x=20,to-y=0,radius=15").unwrap(),
            Command::Liquify {
                strokes: vec![Stroke::push(&[(0.0, 0.0), (20.0, 0.0)], 15.0, 0.6)],
                frozen: Vec::new()
            }
        );
    }

    #[test]
    fn guide_operations_parse() {
        assert_eq!(
            parse_op("guide:axis=v,position=120").unwrap(),
            Command::AddGuide {
                vertical: true,
                position: 120.0
            }
        );
        assert_eq!(
            parse_op("guide:axis=h,position=7.5").unwrap(),
            Command::AddGuide {
                vertical: false,
                position: 7.5
            }
        );
        assert_eq!(parse_op("clear-guides").unwrap(), Command::ClearGuides);
        assert!(parse_op("guide:axis=d,position=1").is_err());
        assert!(
            parse_op("guide:axis=v").is_err(),
            "a guide needs a position"
        );
    }

    #[test]
    fn flip_axis_aliases_work() {
        assert_eq!(
            parse_op("flip:axis=vertical").unwrap(),
            Command::Flip { horizontal: false }
        );
        assert_eq!(
            parse_op("flip").unwrap(),
            Command::Flip { horizontal: true }
        );
        assert!(parse_op("flip:axis=diagonal").is_err());
    }
}
