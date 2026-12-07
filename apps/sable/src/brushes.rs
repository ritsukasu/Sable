//! Brush presets.
//!
//! A preset is a brush plus its dynamics under a name. The set below is
//! small on purpose: these are the tips that cover most work, and a long
//! default list is the thing people scroll past rather than read.

use sable_core::paint::{Brush, BrushDynamics};

pub struct BrushPreset {
    pub name: &'static str,
    /// One line on what it is for, shown as a tooltip.
    pub about: &'static str,
    pub brush: Brush,
}

/// Builds a preset without repeating every default field.
const fn preset(
    name: &'static str,
    about: &'static str,
    size: f32,
    hardness: f32,
    spacing: f32,
    dynamics: BrushDynamics,
) -> BrushPreset {
    BrushPreset {
        name,
        about,
        brush: Brush {
            size,
            hardness,
            opacity: 1.0,
            flow: 1.0,
            spacing,
            dynamics,
        },
    }
}

const ROUND: BrushDynamics = BrushDynamics {
    roundness: 1.0,
    angle: 0.0,
    size_jitter: 0.0,
    scatter: 0.0,
    angle_jitter: 0.0,
    flow_jitter: 0.0,
};

pub const PRESETS: &[BrushPreset] = &[
    preset(
        "Hard Round",
        "A crisp edge, for masks and clean shapes",
        24.0,
        1.0,
        0.08,
        ROUND,
    ),
    preset(
        "Soft Round",
        "A wide falloff, for blending and dodging",
        48.0,
        0.0,
        0.08,
        ROUND,
    ),
    preset(
        "Pencil",
        "Small and hard, for detail work at high zoom",
        4.0,
        1.0,
        0.05,
        ROUND,
    ),
    preset(
        "Flat Nib",
        "A chisel tip: thick one way, thin the other",
        32.0,
        0.9,
        0.05,
        BrushDynamics {
            roundness: 0.2,
            angle: 45.0,
            ..ROUND
        },
    ),
    preset(
        "Calligraphy",
        "A flat nib that turns slightly as it goes",
        28.0,
        1.0,
        0.04,
        BrushDynamics {
            roundness: 0.15,
            angle: 30.0,
            angle_jitter: 12.0,
            ..ROUND
        },
    ),
    preset(
        "Spatter",
        "Scattered dabs of varying size, for texture",
        36.0,
        0.7,
        0.35,
        BrushDynamics {
            size_jitter: 0.7,
            scatter: 0.9,
            flow_jitter: 0.5,
            ..ROUND
        },
    ),
    preset(
        "Dry Brush",
        "Broken coverage, as a loaded brush running out",
        40.0,
        0.5,
        0.18,
        BrushDynamics {
            roundness: 0.6,
            size_jitter: 0.5,
            scatter: 0.3,
            flow_jitter: 0.75,
            ..ROUND
        },
    ),
    preset(
        "Airbrush",
        "Very soft and closely spaced, for gradual build-up",
        64.0,
        0.0,
        0.03,
        BrushDynamics {
            flow_jitter: 0.2,
            ..ROUND
        },
    ),
];

/// The preset whose settings match `brush`, if any.
///
/// Used to show which preset is selected; changing any slider should make the
/// selection fall away rather than silently claiming the preset is still in
/// force.
pub fn matching(brush: &Brush) -> Option<usize> {
    PRESETS.iter().position(|p| p.brush == *brush)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_named_and_described() {
        for p in PRESETS {
            assert!(!p.name.is_empty());
            assert!(!p.about.is_empty(), "{} has no description", p.name);
        }
    }

    #[test]
    fn preset_names_are_unique() {
        let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len());
    }

    #[test]
    fn every_preset_is_usable() {
        for p in PRESETS {
            assert!(p.brush.size > 0.0, "{} has no size", p.name);
            assert!(
                (0.0..=1.0).contains(&p.brush.hardness),
                "{} hardness out of range",
                p.name
            );
            assert!(
                p.brush.spacing > 0.0 && p.brush.spacing <= 1.0,
                "{} spacing out of range",
                p.name
            );
            assert!(
                p.brush.dynamics.roundness > 0.0 && p.brush.dynamics.roundness <= 1.0,
                "{} roundness out of range",
                p.name
            );
        }
    }

    #[test]
    fn presets_are_distinct_from_one_another() {
        for (i, a) in PRESETS.iter().enumerate() {
            for b in &PRESETS[i + 1..] {
                assert_ne!(a.brush, b.brush, "{} and {} are the same", a.name, b.name);
            }
        }
    }

    #[test]
    fn selecting_a_preset_then_editing_it_drops_the_match() {
        // Otherwise the panel would keep highlighting "Soft Round" after the
        // user had changed it into something else.
        let mut b = PRESETS[1].brush;
        assert_eq!(matching(&b), Some(1));
        b.size += 1.0;
        assert_eq!(matching(&b), None);
    }

    #[test]
    fn the_default_brush_need_not_be_a_preset() {
        // Just checking `matching` copes with a brush that is not in the list.
        let odd = Brush {
            size: 123.0,
            ..Brush::default()
        };
        assert_eq!(matching(&odd), None);
    }
}
