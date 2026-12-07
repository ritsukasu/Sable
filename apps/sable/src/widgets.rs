//! Custom widgets: the curve editor and the colour picker.
//!
//! Both are drawn by hand rather than assembled from stock controls, because
//! what makes them usable is direct manipulation — dragging a point on the
//! curve, or picking a colour out of a saturation field.

use egui::{Color32, Pos2, Rect, Response, Sense, Stroke, Vec2};
use sable_core::color::{hsl_to_rgb, rgb_to_hsl};
use sable_core::curves::Curve;
use sable_core::prelude::*;

/// How close a click must be, in curve units, to grab an existing point.
const GRAB_RADIUS: f32 = 12.0;

/// An interactive tone-curve editor.
///
/// Drag a point to move it, click empty space to add one, and alt-click or
/// double-click a point to remove it. Returns true when the curve changed.
pub fn curve_editor(
    ui: &mut egui::Ui,
    curve: &mut Curve,
    histogram: Option<&[u32; 256]>,
    accent: Color32,
    state: &mut CurveEditState,
) -> bool {
    let size = Vec2::splat(ui.available_width().min(260.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();

    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);

    // Curve space is 0..255 on both axes, with y increasing upwards.
    let to_screen = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * (x / 255.0),
            rect.bottom() - rect.height() * (y / 255.0),
        )
    };
    let to_curve = |p: Pos2| {
        (
            ((p.x - rect.left()) / rect.width() * 255.0).clamp(0.0, 255.0),
            ((rect.bottom() - p.y) / rect.height() * 255.0).clamp(0.0, 255.0),
        )
    };

    // The histogram sits behind the curve, which is how you know which tones
    // the curve is actually moving.
    if let Some(h) = histogram {
        let peak = h.iter().copied().max().unwrap_or(1).max(1) as f32;
        let fill = visuals.weak_text_color().gamma_multiply(0.35);
        for (i, &v) in h.iter().enumerate() {
            if v == 0 {
                continue;
            }
            // Square root keeps small counts visible next to a big spike.
            let t = (v as f32 / peak).sqrt();
            let x = rect.left() + rect.width() * (i as f32 / 255.0);
            let w = (rect.width() / 256.0).max(1.0);
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - rect.height() * t),
                    Pos2::new(x + w, rect.bottom()),
                ),
                0.0,
                fill,
            );
        }
    }

    // Grid and the no-change diagonal.
    let grid = Stroke::new(1.0_f32, visuals.weak_text_color().gamma_multiply(0.3));
    for i in 1..4 {
        let f = i as f32 / 4.0;
        painter.line_segment(
            [
                Pos2::new(rect.left() + rect.width() * f, rect.top()),
                Pos2::new(rect.left() + rect.width() * f, rect.bottom()),
            ],
            grid,
        );
        painter.line_segment(
            [
                Pos2::new(rect.left(), rect.top() + rect.height() * f),
                Pos2::new(rect.right(), rect.top() + rect.height() * f),
            ],
            grid,
        );
    }
    painter.line_segment(
        [to_screen(0.0, 0.0), to_screen(255.0, 255.0)],
        Stroke::new(1.0_f32, visuals.weak_text_color().gamma_multiply(0.5)),
    );

    // The curve itself, sampled from the lookup table it will actually apply.
    let lut = curve.lut();
    let points: Vec<Pos2> = (0..=255)
        .map(|v| to_screen(v as f32, lut[v as usize] as f32))
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(2.0_f32, accent)));

    let mut changed = false;

    // Interaction.
    if let Some(pos) = response.interact_pointer_pos() {
        let (cx, cy) = to_curve(pos);
        let nearest = curve
            .points()
            .iter()
            .enumerate()
            .map(|(i, p)| (i, ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        if response.drag_started() || (response.clicked() && state.dragging.is_none()) {
            let modifiers = ui.input(|i| i.modifiers);
            match nearest {
                Some((i, d)) if d <= GRAB_RADIUS => {
                    if modifiers.alt || response.double_clicked() {
                        curve.remove_point(i);
                        changed = true;
                        state.dragging = None;
                    } else {
                        state.dragging = Some(i);
                    }
                }
                _ => {
                    // Clicking empty space adds a point there.
                    let i = curve.add_point(cx, cy);
                    state.dragging = Some(i);
                    changed = true;
                }
            }
        }
        if response.dragged() {
            if let Some(i) = state.dragging {
                curve.move_point(i, cx, cy);
                changed = true;
            }
        }
    }
    if response.drag_stopped() {
        state.dragging = None;
    }

    // Control points on top, so they are always grabbable.
    for (i, p) in curve.points().iter().enumerate() {
        let at = to_screen(p.0, p.1);
        let active = state.dragging == Some(i);
        painter.circle_filled(at, if active { 5.5 } else { 4.0 }, accent);
        painter.circle_stroke(
            at,
            if active { 5.5 } else { 4.0 },
            Stroke::new(1.5_f32, Color32::WHITE),
        );
    }

    changed
}

/// Which control point a curve editor is currently dragging.
#[derive(Debug, Default, Clone, Copy)]
pub struct CurveEditState {
    pub dragging: Option<usize>,
}

/// A saturation/value field with a hue strip, a hex field and swatches.
///
/// Returns true when the colour changed.
pub fn color_picker(ui: &mut egui::Ui, color: &mut Rgba, state: &mut ColorPickerState) -> bool {
    color_picker_sized(ui, color, state, 150.0)
}

/// The picker with a caller-chosen field height.
///
/// The dialog can afford a large saturation/lightness field; the dock cannot,
/// because every pixel it takes comes off the Layers panel below it.
pub fn color_picker_sized(
    ui: &mut egui::Ui,
    color: &mut Rgba,
    state: &mut ColorPickerState,
    field_height: f32,
) -> bool {
    let mut changed = false;

    // The picker keeps its own hue so that dragging to pure black or white
    // does not throw the hue away and snap the field back to red.
    let (h, s, l) = rgb_to_hsl(color.r, color.g, color.b);
    if !state.editing {
        state.hue = if s > 0.001 { h } else { state.hue };
        state.sat = s;
        state.light = l;
    }

    let field_size = Vec2::new(ui.available_width().min(220.0), field_height);
    let (field, field_resp) = ui.allocate_exact_size(field_size, Sense::click_and_drag());
    let painter = ui.painter_at(field);

    // Saturation across, lightness down, drawn as a coarse mesh of cells.
    let cells = 24;
    for iy in 0..cells {
        for ix in 0..cells {
            let fx = ix as f32 / (cells - 1) as f32;
            let fy = iy as f32 / (cells - 1) as f32;
            let (r, g, b) = hsl_to_rgb(state.hue, fx, 1.0 - fy);
            let cell = Rect::from_min_size(
                Pos2::new(
                    field.left() + field.width() * (ix as f32 / cells as f32),
                    field.top() + field.height() * (iy as f32 / cells as f32),
                ),
                Vec2::new(
                    field.width() / cells as f32 + 1.0,
                    field.height() / cells as f32 + 1.0,
                ),
            );
            painter.rect_filled(cell, 0.0, Color32::from_rgb(r, g, b));
        }
    }
    painter.rect_stroke(
        field,
        3.0,
        Stroke::new(1.0_f32, Color32::from_black_alpha(80)),
    );

    if let Some(p) = field_resp.interact_pointer_pos() {
        if field_resp.dragged() || field_resp.clicked() {
            state.editing = true;
            state.sat = ((p.x - field.left()) / field.width()).clamp(0.0, 1.0);
            state.light = 1.0 - ((p.y - field.top()) / field.height()).clamp(0.0, 1.0);
            let (r, g, b) = hsl_to_rgb(state.hue, state.sat, state.light);
            *color = Rgba::rgb(r, g, b);
            changed = true;
        }
    }
    if field_resp.drag_stopped() {
        state.editing = false;
    }

    // The current position in the field.
    let marker = Pos2::new(
        field.left() + field.width() * state.sat,
        field.top() + field.height() * (1.0 - state.light),
    );
    painter.circle_stroke(marker, 6.0, Stroke::new(2.0_f32, Color32::WHITE));
    painter.circle_stroke(
        marker,
        7.5,
        Stroke::new(1.0_f32, Color32::from_black_alpha(140)),
    );

    // Hue strip.
    ui.add_space(6.0);
    let (hue_rect, hue_resp) =
        ui.allocate_exact_size(Vec2::new(field_size.x, 16.0), Sense::click_and_drag());
    let hp = ui.painter_at(hue_rect);
    let steps = 48;
    for i in 0..steps {
        let f = i as f32 / steps as f32;
        let (r, g, b) = hsl_to_rgb(f, 1.0, 0.5);
        hp.rect_filled(
            Rect::from_min_size(
                Pos2::new(hue_rect.left() + hue_rect.width() * f, hue_rect.top()),
                Vec2::new(hue_rect.width() / steps as f32 + 1.0, hue_rect.height()),
            ),
            0.0,
            Color32::from_rgb(r, g, b),
        );
    }
    hp.rect_stroke(
        hue_rect,
        3.0,
        Stroke::new(1.0_f32, Color32::from_black_alpha(80)),
    );
    if let Some(p) = hue_resp.interact_pointer_pos() {
        if hue_resp.dragged() || hue_resp.clicked() {
            state.editing = true;
            state.hue = ((p.x - hue_rect.left()) / hue_rect.width()).clamp(0.0, 1.0);
            let (r, g, b) = hsl_to_rgb(state.hue, state.sat, state.light);
            *color = Rgba::rgb(r, g, b);
            changed = true;
        }
    }
    if hue_resp.drag_stopped() {
        state.editing = false;
    }
    let hx = hue_rect.left() + hue_rect.width() * state.hue;
    hp.line_segment(
        [
            Pos2::new(hx, hue_rect.top()),
            Pos2::new(hx, hue_rect.bottom()),
        ],
        Stroke::new(2.0_f32, Color32::WHITE),
    );

    // Hex field and a preview chip.
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (chip, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
        ui.painter()
            .rect_filled(chip, 3.0, Color32::from_rgb(color.r, color.g, color.b));
        ui.painter().rect_stroke(
            chip,
            3.0,
            Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
        );
        ui.label("Hex");
        if state.hex.is_empty() || !state.hex_focused {
            state.hex = color.to_hex();
        }
        let resp = ui.add(egui::TextEdit::singleline(&mut state.hex).desired_width(84.0));
        state.hex_focused = resp.has_focus();
        if resp.changed() {
            if let Some(c) = Rgba::from_hex(&state.hex) {
                *color = c;
                state.editing = false;
                changed = true;
            }
        }
    });

    // RGB readouts, which a hex field alone does not give you for nudging.
    ui.horizontal(|ui| {
        for (label, ch) in [("R", 0), ("G", 1), ("B", 2)] {
            let mut v = match ch {
                0 => color.r,
                1 => color.g,
                _ => color.b,
            };
            ui.label(label);
            if ui
                .add(egui::DragValue::new(&mut v).range(0..=255).speed(1.0))
                .changed()
            {
                match ch {
                    0 => color.r = v,
                    1 => color.g = v,
                    _ => color.b = v,
                }
                state.editing = false;
                changed = true;
            }
        }
    });

    // A fixed set of swatches, so common colours are one click away.
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for hex in SWATCHES {
            let c = Rgba::from_hex(hex).expect("built-in swatches are valid");
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            ui.painter()
                .rect_filled(r, 3.0, Color32::from_rgb(c.r, c.g, c.b));
            ui.painter()
                .rect_stroke(r, 3.0, Stroke::new(1.0_f32, Color32::from_black_alpha(70)));
            if resp.on_hover_text(*hex).clicked() {
                *color = c;
                state.editing = false;
                changed = true;
            }
        }
    });

    changed
}

/// State the colour picker keeps between frames.
#[derive(Debug, Default, Clone)]
pub struct ColorPickerState {
    pub hue: f32,
    pub sat: f32,
    pub light: f32,
    /// True while a drag is in progress, so the hue is not recomputed from a
    /// greyscale colour and lost.
    pub editing: bool,
    pub hex: String,
    pub hex_focused: bool,
}

/// A small, deliberately plain palette: greys, the primaries, and a few
/// muted tones that come up in photographic work.
pub const SWATCHES: &[&str] = &[
    "#000000", "#404040", "#808080", "#c0c0c0", "#ffffff", "#ff3b30", "#ff9500", "#ffcc00",
    "#34c759", "#00c7be", "#007aff", "#5856d6", "#af52de", "#ff2d55", "#8e5a3c", "#f2e8d5",
];

/// Draws a colour chip that reads as a button.
pub fn color_chip(ui: &mut egui::Ui, color: Rgba, size: f32, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, Color32::from_rgb(color.r, color.g, color.b));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(
            if response.hovered() { 2.0_f32 } else { 1.0_f32 },
            Color32::from_black_alpha(140),
        ),
    );
    response.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_swatch_parses() {
        for hex in SWATCHES {
            assert!(Rgba::from_hex(hex).is_some(), "{hex} is not a valid colour");
        }
        assert!(SWATCHES.len() >= 8);
    }

    #[test]
    fn the_curve_editor_state_starts_idle() {
        let s = CurveEditState::default();
        assert!(s.dragging.is_none());
    }

    #[test]
    fn the_picker_state_starts_empty() {
        let s = ColorPickerState::default();
        assert!(!s.editing);
        assert!(s.hex.is_empty());
    }
}
