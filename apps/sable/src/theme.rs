//! Themes and layout tokens.
//!
//! The palettes follow Photoshop's four interface brightness levels, because
//! that is the look people mean when they say an editor looks professional:
//! flat mid-grey panels, a darker surround so the surround does not skew how
//! you judge colour, and one blue accent. A near-black shell with a warm
//! accent reads as a music player, not a darkroom.
//!
//! Widgets read these tokens rather than hard-coding a colour, so a theme
//! change reaches everywhere at once.

use egui::{Color32, Rounding, Stroke, Visuals};

/// The colour of text on a selected (accent-filled) row.
pub const SELECTED_TEXT: Color32 = Color32::from_rgb(252, 252, 253);

/// Spacing, sized from a 4 px base unit.
///
/// One place for the numbers keeps panels and dialogs on the same grid; the
/// alternative is every panel inventing its own padding, which is what makes
/// an interface look assembled rather than designed.
pub mod space {
    /// Everything else is a multiple of this.
    pub const BASE: f32 = 4.0;
    /// Between an icon and its label, or icon toggles in a group.
    pub const INLINE: f32 = BASE;
    /// Between rows in a panel.
    pub const ITEM: f32 = BASE * 2.0;
    /// Between sections, and between two controls sharing a row.
    pub const SECTION: f32 = BASE * 3.0;
    /// A panel's left and right inset.
    pub const PANEL_PAD: f32 = BASE * 3.0;
    /// A dialog's body inset.
    pub const DIALOG_PAD: f32 = BASE * 4.0;
    /// The height of a text field, dropdown or slider.
    pub const CONTROL_H: f32 = BASE * 6.0;
    /// A square icon toggle.
    pub const ICON_BUTTON: f32 = BASE * 6.0;
    /// OK and Cancel are never narrower than this.
    pub const DIALOG_BUTTON_W: f32 = BASE * 21.0;
    /// Compact interface type, as Photoshop uses.
    pub const TEXT_SIZE: f32 = 12.0;
}

/// One interface brightness level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Photoshop's default (second) brightness: #535353 panels, #282828 canvas.
    #[default]
    ProMedium,
    /// The darkest level: #323232 panels.
    ProDark,
    /// The third level: #B8B8B8 panels.
    ProLightGray,
    /// The lightest level: #F0F0F0 panels.
    ProLight,
    /// Square bevels and a navy selection, for people who prefer it.
    Classic,
}

/// The surfaces one theme is built from.
struct Surfaces {
    /// Panels and docks.
    panel: Color32,
    /// Menu bar, options bar and tab strips: a step darker than the panels.
    chrome: Color32,
    /// Dialogs and popups: a step lighter.
    window: Color32,
    /// Text fields and list wells.
    well: Color32,
    /// An inactive control.
    control: Color32,
    /// The surround behind the image.
    canvas: Color32,
    /// Body text.
    text: Color32,
    /// Captions and sub-labels.
    dim: Color32,
}

impl Theme {
    pub const ALL: [Theme; 5] = [
        Theme::ProMedium,
        Theme::ProDark,
        Theme::ProLightGray,
        Theme::ProLight,
        Theme::Classic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Theme::ProMedium => "Pro (Medium Gray)",
            Theme::ProDark => "Pro (Dark)",
            Theme::ProLightGray => "Pro (Light Gray)",
            Theme::ProLight => "Pro (Light)",
            Theme::Classic => "Classic",
        }
    }

    fn surfaces(self) -> Surfaces {
        let rgb = Color32::from_rgb;
        match self {
            Theme::ProDark => Surfaces {
                panel: rgb(0x32, 0x32, 0x32),
                chrome: rgb(0x2b, 0x2b, 0x2b),
                window: rgb(0x3a, 0x3a, 0x3a),
                well: rgb(0x26, 0x26, 0x26),
                control: rgb(0x44, 0x44, 0x44),
                canvas: rgb(0x1d, 0x1d, 0x1d),
                text: rgb(0xe3, 0xe3, 0xe3),
                dim: rgb(0xa8, 0xa8, 0xa8),
            },
            Theme::ProMedium => Surfaces {
                panel: rgb(0x53, 0x53, 0x53),
                chrome: rgb(0x45, 0x45, 0x45),
                window: rgb(0x5b, 0x5b, 0x5b),
                well: rgb(0x3b, 0x3b, 0x3b),
                control: rgb(0x66, 0x66, 0x66),
                canvas: rgb(0x28, 0x28, 0x28),
                text: rgb(0xef, 0xef, 0xef),
                dim: rgb(0xc2, 0xc2, 0xc2),
            },
            Theme::ProLightGray => Surfaces {
                panel: rgb(0xb8, 0xb8, 0xb8),
                chrome: rgb(0xa8, 0xa8, 0xa8),
                window: rgb(0xc4, 0xc4, 0xc4),
                well: rgb(0xd2, 0xd2, 0xd2),
                control: rgb(0xc9, 0xc9, 0xc9),
                canvas: rgb(0x8f, 0x8f, 0x8f),
                text: rgb(0x14, 0x14, 0x14),
                dim: rgb(0x3f, 0x3f, 0x3f),
            },
            Theme::ProLight => Surfaces {
                panel: rgb(0xf0, 0xf0, 0xf0),
                chrome: rgb(0xe0, 0xe0, 0xe0),
                window: rgb(0xf7, 0xf7, 0xf7),
                well: rgb(0xff, 0xff, 0xff),
                control: rgb(0xe4, 0xe4, 0xe4),
                canvas: rgb(0xc0, 0xc0, 0xc0),
                text: rgb(0x14, 0x14, 0x14),
                dim: rgb(0x44, 0x44, 0x44),
            },
            Theme::Classic => Surfaces {
                panel: rgb(0xd4, 0xd0, 0xc8),
                chrome: rgb(0xc8, 0xc4, 0xbc),
                window: rgb(0xd4, 0xd0, 0xc8),
                well: rgb(0xff, 0xff, 0xff),
                control: rgb(0xdf, 0xdc, 0xd4),
                canvas: rgb(0x80, 0x80, 0x80),
                text: rgb(0x00, 0x00, 0x00),
                dim: rgb(0x40, 0x40, 0x40),
            },
        }
    }

    /// The surround behind the canvas.
    pub fn canvas_backdrop(self) -> Color32 {
        self.surfaces().canvas
    }

    /// Menu bar, options bar and status bar.
    pub fn chrome(self) -> Color32 {
        self.surfaces().chrome
    }

    /// Captions and sub-labels.
    pub fn dim_text(self) -> Color32 {
        self.surfaces().dim
    }

    /// The accent behind text: the selected layer, the active tool button.
    ///
    /// Spectrum's blue-500 (#378ef0) is the colour Photoshop is known for, but
    /// white on it is only 3.26:1 — below the 4.5:1 floor for body text, and a
    /// layer name is body text. This is blue-700, which clears it at 5.35:1.
    /// [`Theme::accent_bright`] keeps the brighter blue for thin marks.
    pub fn accent(self) -> Color32 {
        match self {
            Theme::ProMedium | Theme::ProDark | Theme::ProLightGray | Theme::ProLight => {
                Color32::from_rgb(0x0d, 0x66, 0xd0)
            }
            Theme::Classic => Color32::from_rgb(0x0a, 0x24, 0x6a),
        }
    }

    /// The accent for lines and marks that carry no text on top: focus rings,
    /// the active tool's outline, links, the selection marquee.
    pub fn accent_bright(self) -> Color32 {
        match self {
            Theme::Classic => Color32::from_rgb(0x0a, 0x24, 0x6a),
            _ => Color32::from_rgb(0x37, 0x8e, 0xf0),
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, Theme::ProLightGray | Theme::ProLight | Theme::Classic)
    }

    pub fn apply(self, ctx: &egui::Context) {
        let s = self.surfaces();
        let accent = self.accent();
        let mut v = if self.is_light() {
            Visuals::light()
        } else {
            Visuals::dark()
        };

        v.panel_fill = s.panel;
        v.window_fill = s.window;
        v.extreme_bg_color = s.well;
        v.faint_bg_color = s.chrome;
        v.code_bg_color = s.well;

        v.widgets.noninteractive.bg_fill = s.panel;
        v.widgets.noninteractive.weak_bg_fill = s.panel;
        v.widgets.inactive.bg_fill = s.control;
        v.widgets.inactive.weak_bg_fill = s.control;
        v.widgets.hovered.bg_fill = lift(s.control, if self.is_light() { -14 } else { 18 });
        v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
        v.widgets.active.bg_fill = accent;
        v.widgets.active.weak_bg_fill = accent;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent_bright());
        v.widgets.open.bg_fill = lift(s.control, if self.is_light() { -8 } else { 10 });

        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, s.text);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, s.text);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, s.text);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, SELECTED_TEXT);
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, s.text);

        let edge = Stroke::new(
            1.0_f32,
            lift(s.panel, if self.is_light() { -28 } else { -16 }),
        );
        v.widgets.noninteractive.bg_stroke = edge;
        v.widgets.inactive.bg_stroke = edge;
        v.window_stroke = edge;

        v.selection.bg_fill = accent;
        v.selection.stroke = Stroke::new(1.0_f32, SELECTED_TEXT);
        v.hyperlink_color = self.accent_bright();

        // Photoshop's chrome is close to square. Rounded cards are a different
        // product's language and were part of what made this look generic.
        let r = Rounding::same(if self == Theme::Classic { 0.0 } else { 2.0 });
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.rounding = r;
        }
        v.window_rounding = Rounding::same(if self == Theme::Classic { 0.0 } else { 4.0 });
        v.window_shadow = egui::epaint::Shadow {
            offset: egui::Vec2::new(0.0_f32, 4.0_f32),
            blur: 16.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if self.is_light() { 48 } else { 96 }),
        };
        v.popup_shadow = v.window_shadow;

        // egui keeps one Visuals per system theme and follows the desktop, so
        // setting only the current slot leaves the app light on a light
        // desktop however the theme is set. Pin the preference and fill both.
        let want = if self.is_light() {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        };
        ctx.set_theme(want);
        ctx.set_visuals_of(egui::Theme::Dark, v.clone());
        ctx.set_visuals_of(egui::Theme::Light, v.clone());
        ctx.set_visuals(v);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::Vec2::new(space::ITEM, space::INLINE + 1.0);
        style.spacing.button_padding = egui::Vec2::new(space::ITEM, space::INLINE);
        style.spacing.menu_margin = egui::Margin::same(space::INLINE);
        style.spacing.window_margin = egui::Margin::same(space::DIALOG_PAD);
        style.spacing.slider_width = 130.0_f32;
        style.spacing.interact_size.y = space::CONTROL_H;
        style.spacing.icon_width = 14.0_f32;
        style.spacing.indent = space::SECTION;
        for font in style.text_styles.values_mut() {
            font.size = match font.size {
                s if s >= 18.0_f32 => 16.0_f32,
                s if s >= 14.0_f32 => 13.0_f32,
                _ => space::TEXT_SIZE,
            };
        }
        ctx.set_style(style);
    }
}

/// Moves a grey up or down by `d`, clamped. Keeps related surfaces in step
/// without a second table of hand-picked values.
fn lift(c: Color32, d: i16) -> Color32 {
    let f = |v: u8| (v as i16 + d).clamp(0, 255) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: Color32) -> f32 {
        let ch = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }

    /// WCAG contrast ratio, 1.0 to 21.0.
    fn ratio(a: Color32, b: Color32) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        let (hi, lo) = if x > y { (x, y) } else { (y, x) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn body_text_is_readable_on_every_surface() {
        for t in Theme::ALL {
            let s = t.surfaces();
            for (name, bg) in [
                ("panel", s.panel),
                ("chrome", s.chrome),
                ("window", s.window),
                ("well", s.well),
                ("control", s.control),
            ] {
                let r = ratio(s.text, bg);
                assert!(
                    r >= 4.5,
                    "{}: body text on {name} is {r:.2}:1, below 4.5:1",
                    t.label()
                );
            }
        }
    }

    #[test]
    fn captions_stay_legible_on_their_panel() {
        // A sub-label may be quieter than body text, but it is still text:
        // hold it to the 3:1 floor for secondary content.
        for t in Theme::ALL {
            let s = t.surfaces();
            let r = ratio(s.dim, s.panel);
            assert!(r >= 3.0, "{}: caption is {r:.2}:1 on the panel", t.label());
        }
    }

    #[test]
    fn selected_text_is_readable_on_the_accent() {
        // The regression this guards: egui draws selected text in
        // `selection.stroke`, and setting that to the accent put
        // accent-coloured text on an accent background, which made every
        // selected layer name invisible. Read the visuals the theme applies,
        // not the constant it is built from.
        for t in Theme::ALL {
            let ctx = egui::Context::default();
            t.apply(&ctx);
            let text = ctx.style().visuals.selection.stroke.color;
            let r = ratio(text, t.accent());
            assert!(
                r >= 4.5,
                "{}: selected text is {r:.2}:1 on the accent",
                t.label()
            );
        }
    }

    #[test]
    fn the_canvas_surround_is_darker_than_its_panels() {
        // Photoshop's surround is always a step darker than the chrome, so a
        // bright image is judged against a neutral, not against the interface.
        for t in Theme::ALL {
            let s = t.surfaces();
            assert!(
                luminance(s.canvas) < luminance(s.panel),
                "{}: the surround is not darker than the panels",
                t.label()
            );
        }
    }

    #[test]
    fn applying_a_theme_sets_its_own_panel_colours() {
        let ctx = egui::Context::default();
        Theme::ProLight.apply(&ctx);
        let light = ctx.style().visuals.panel_fill;
        Theme::ProMedium.apply(&ctx);
        let dark = ctx.style().visuals.panel_fill;
        assert_ne!(light, dark, "switching themes must change the panels");
    }

    #[test]
    fn a_dark_theme_wins_over_a_light_system_preference() {
        // The regression this guards: egui keeps one Visuals per system theme
        // and follows the desktop. Setting only the current slot left the whole
        // app rendering light on a light desktop.
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        Theme::ProMedium.apply(&ctx);
        let fill = ctx.style().visuals.panel_fill;
        assert!(luminance(fill) < 0.25, "the dark theme came out light");
        assert!(ctx.style().visuals.dark_mode);
    }

    #[test]
    fn a_light_theme_wins_over_a_dark_system_preference() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Dark);
        Theme::ProLight.apply(&ctx);
        assert!(luminance(ctx.style().visuals.panel_fill) > 0.6);
    }

    #[test]
    fn the_brightness_levels_are_ordered() {
        // The four Pro themes are Photoshop's brightness slider; they should
        // step in one direction.
        let order = [
            Theme::ProDark,
            Theme::ProMedium,
            Theme::ProLightGray,
            Theme::ProLight,
        ];
        for pair in order.windows(2) {
            let (a, b) = (pair[0].surfaces().panel, pair[1].surfaces().panel);
            assert!(
                luminance(a) < luminance(b),
                "{} should be darker than {}",
                pair[0].label(),
                pair[1].label()
            );
        }
    }

    #[test]
    fn every_theme_has_a_label_and_distinct_backdrop() {
        let mut seen = Vec::new();
        for t in Theme::ALL {
            assert!(!t.label().is_empty());
            assert!(
                !seen.contains(&t.canvas_backdrop()),
                "{} repeats a backdrop",
                t.label()
            );
            seen.push(t.canvas_backdrop());
        }
    }

    #[test]
    fn the_spacing_scale_is_built_from_the_base_unit() {
        for v in [
            space::INLINE,
            space::ITEM,
            space::SECTION,
            space::PANEL_PAD,
            space::DIALOG_PAD,
            space::CONTROL_H,
            space::ICON_BUTTON,
        ] {
            assert_eq!(v % space::BASE, 0.0, "{v} is not a multiple of the base");
        }
    }
}
