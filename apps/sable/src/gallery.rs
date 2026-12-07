//! The Blur Gallery, the Filter Gallery and the gradient editor.
//!
//! These three share one idea: a small piece of state edited with live
//! controls, then turned into a single `Command` so it is one undo step.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use sable_core::blurgallery::BlurSpec;
use sable_core::color::Rgba;
use sable_core::filter::Filter;
use sable_core::paint::{color_at, GradientStop};

// ---------------------------------------------------------------- Blur Gallery

/// The five blurs, in menu order.
pub const BLUR_NAMES: [&str; 5] = ["Field", "Iris", "Tilt-Shift", "Spin", "Path"];

/// A sensible starting blur of the given kind for a `w` x `h` picture.
pub fn default_blur(kind: usize, w: u32, h: u32) -> BlurSpec {
    let (w, h) = (w as f32, h as f32);
    let c = (w / 2.0, h / 2.0);
    match kind {
        0 => BlurSpec::Field {
            pins: vec![(c.0, c.1, 0.0), (w * 0.12, h * 0.12, 30.0)],
            radius: 30.0,
        },
        1 => BlurSpec::Iris {
            center: c,
            rx: w * 0.25,
            ry: h * 0.25,
            angle: 0.0,
            feather: 0.5,
            radius: 20.0,
        },
        2 => BlurSpec::TiltShift {
            center: c,
            angle: 0.0,
            focus: h * 0.2,
            feather: h * 0.15,
            radius: 20.0,
        },
        3 => BlurSpec::Spin {
            center: c,
            angle: 20.0,
        },
        _ => BlurSpec::Path {
            points: vec![(w * 0.2, h * 0.5), (w * 0.8, h * 0.5)],
            speed: 25.0,
        },
    }
}

pub fn blur_kind(spec: &BlurSpec) -> usize {
    match spec {
        BlurSpec::Field { .. } => 0,
        BlurSpec::Iris { .. } => 1,
        BlurSpec::TiltShift { .. } => 2,
        BlurSpec::Spin { .. } => 3,
        BlurSpec::Path { .. } => 4,
    }
}

/// The points on the canvas that stand for a blur's settings, in image pixels.
/// Dragging handle `i` calls [`move_handle`] with the same `i`.
pub fn blur_handles(spec: &BlurSpec) -> Vec<(f32, f32)> {
    match spec {
        BlurSpec::Field { pins, .. } => pins.iter().map(|p| (p.0, p.1)).collect(),
        BlurSpec::Iris { center, rx, ry, .. } => vec![*center, (center.0 + rx, center.1 + ry)],
        BlurSpec::TiltShift { center, .. } | BlurSpec::Spin { center, .. } => vec![*center],
        BlurSpec::Path { points, .. } => points.clone(),
    }
}

/// Moves handle `i` to `to`, keeping it on the canvas. A point that is not
/// finite, or a handle that does not exist, changes nothing.
pub fn move_handle(spec: &mut BlurSpec, i: usize, to: (f32, f32), size: (u32, u32)) {
    if !(to.0.is_finite() && to.1.is_finite()) {
        return;
    }
    let to = (
        to.0.clamp(0.0, size.0 as f32),
        to.1.clamp(0.0, size.1 as f32),
    );
    match spec {
        BlurSpec::Field { pins, .. } => {
            if let Some(p) = pins.get_mut(i) {
                p.0 = to.0;
                p.1 = to.1;
            }
        }
        BlurSpec::Iris { center, rx, ry, .. } => match i {
            0 => *center = to,
            1 => {
                *rx = (to.0 - center.0).abs().max(1.0);
                *ry = (to.1 - center.1).abs().max(1.0);
            }
            _ => {}
        },
        BlurSpec::TiltShift { center, .. } | BlurSpec::Spin { center, .. } => {
            if i == 0 {
                *center = to;
            }
        }
        BlurSpec::Path { points, .. } => {
            if let Some(p) = points.get_mut(i) {
                *p = to;
            }
        }
    }
}

fn xy(ui: &mut egui::Ui, label: &str, p: &mut (f32, f32), max: (f32, f32)) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed |= ui
            .add(
                egui::DragValue::new(&mut p.0)
                    .range(0.0..=max.0)
                    .prefix("x "),
            )
            .changed();
        changed |= ui
            .add(
                egui::DragValue::new(&mut p.1)
                    .range(0.0..=max.1)
                    .prefix("y "),
            )
            .changed();
    });
    changed
}

/// The controls for one blur. `size` is the picture's size, to bound points.
pub fn blur_controls(ui: &mut egui::Ui, spec: &mut BlurSpec, size: (u32, u32)) -> bool {
    let max = (size.0 as f32, size.1 as f32);
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let current = blur_kind(spec);
        for (i, name) in BLUR_NAMES.iter().enumerate() {
            if ui.selectable_label(current == i, *name).clicked() && current != i {
                *spec = default_blur(i, size.0, size.1);
                changed = true;
            }
        }
    });
    ui.separator();
    match spec {
        BlurSpec::Field { pins, radius } => {
            changed |= ui
                .add(egui::Slider::new(radius, 1.0..=100.0).text("Strongest blur (px)"))
                .changed();
            let mut remove = None;
            for (i, pin) in pins.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("Pin {}", i + 1));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut pin.0)
                                .range(0.0..=max.0)
                                .prefix("x "),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut pin.1)
                                .range(0.0..=max.1)
                                .prefix("y "),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut pin.2)
                                .range(0.0..=100.0)
                                .prefix("blur "),
                        )
                        .changed();
                    if ui
                        .small_button("×")
                        .on_hover_text("Remove this pin")
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                if pins.len() > 1 {
                    pins.remove(i);
                    changed = true;
                }
            }
            if pins.len() < 64 && ui.button("Add pin").clicked() {
                pins.push((max.0 / 2.0, max.1 / 2.0, *radius / 2.0));
                changed = true;
            }
        }
        BlurSpec::Iris {
            center,
            rx,
            ry,
            angle,
            feather,
            radius,
        } => {
            changed |= xy(ui, "Centre", center, max);
            changed |= ui
                .add(egui::Slider::new(rx, 1.0..=max.0).text("Width"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(ry, 1.0..=max.1).text("Height"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(angle, -180.0..=180.0).text("Rotation (°)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(feather, 0.0..=2.0).text("Transition"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(radius, 0.0..=100.0).text("Blur (px)"))
                .changed();
        }
        BlurSpec::TiltShift {
            center,
            angle,
            focus,
            feather,
            radius,
        } => {
            changed |= xy(ui, "Centre", center, max);
            changed |= ui
                .add(egui::Slider::new(angle, -180.0..=180.0).text("Angle (°)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(focus, 0.0..=max.1).text("Sharp band (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(feather, 0.0..=max.1).text("Transition (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(radius, 0.0..=100.0).text("Blur (px)"))
                .changed();
        }
        BlurSpec::Spin { center, angle } => {
            changed |= xy(ui, "Centre", center, max);
            changed |= ui
                .add(egui::Slider::new(angle, 0.0..=180.0).text("Angle (°)"))
                .changed();
        }
        BlurSpec::Path { points, speed } => {
            changed |= ui
                .add(egui::Slider::new(speed, 1.0..=200.0).text("Speed (px)"))
                .changed();
            for (i, p) in points.iter_mut().enumerate() {
                changed |= xy(ui, &format!("Point {}", i + 1), p, max);
            }
            ui.horizontal(|ui| {
                if points.len() < 32 && ui.button("Add point").clicked() {
                    let last = points.last().copied().unwrap_or((0.0, 0.0));
                    points.push(((last.0 + 40.0).min(max.0), last.1));
                    changed = true;
                }
                if points.len() > 2 && ui.button("Remove last").clicked() {
                    points.pop();
                    changed = true;
                }
            });
        }
    }
    changed
}

// -------------------------------------------------------------- Filter Gallery

/// The controls for the Filter Gallery: a stack of filters, bottom first.
/// `pick` draws the settings of the selected filter.
pub fn gallery_controls(
    ui: &mut egui::Ui,
    stack: &mut Vec<Filter>,
    selected: &mut usize,
    pick: &mut dyn FnMut(&mut egui::Ui, &mut Filter) -> bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.menu_button("Add filter", |ui| {
            for (name, make) in crate::dialogs::FILTERS {
                if ui.button(name.trim_end_matches('…')).clicked() {
                    if let crate::dialogs::FilterEntry::Dialog(d) = make() {
                        if let Some(f) = d.filter_value() {
                            if stack.len() < 12 {
                                stack.push(f);
                                *selected = stack.len() - 1;
                                changed = true;
                            }
                        }
                    }
                    ui.close_menu();
                }
            }
        });
        ui.label(format!("{} in the stack", stack.len()));
    });
    ui.add_space(4.0);
    let mut remove = None;
    let mut swap = None;
    egui::ScrollArea::vertical()
        .max_height(130.0)
        .id_salt("gallery-stack")
        .show(ui, |ui| {
            for (i, f) in stack.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(*selected == i, format!("{}. {}", i + 1, f.label()))
                        .clicked()
                    {
                        *selected = i;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Remove").clicked() {
                            remove = Some(i);
                        }
                        if i + 1 < stack.len()
                            && ui.small_button("↓").on_hover_text("Move down").clicked()
                        {
                            swap = Some((i, i + 1));
                        }
                        if i > 0 && ui.small_button("↑").on_hover_text("Move up").clicked() {
                            swap = Some((i - 1, i));
                        }
                    });
                });
            }
            if stack.is_empty() {
                ui.label(
                    egui::RichText::new("Add a filter to start the stack.")
                        .weak()
                        .small(),
                );
            }
        });
    if let Some((a, b)) = swap {
        stack.swap(a, b);
        *selected = b;
        changed = true;
    }
    if let Some(i) = remove {
        stack.remove(i);
        *selected = (*selected).min(stack.len().saturating_sub(1));
        changed = true;
    }
    if let Some(f) = stack.get_mut(*selected) {
        ui.separator();
        changed |= pick(ui, f);
    }
    changed
}

// ------------------------------------------------------------ Gradient editor

/// Gradients to start from, as `(name, stops)`.
pub fn presets(fg: Rgba, bg: Rgba) -> Vec<(&'static str, Vec<GradientStop>)> {
    let s = |pos: f32, c: Rgba| GradientStop { pos, color: c };
    vec![
        ("Foreground to Background", vec![s(0.0, fg), s(1.0, bg)]),
        (
            "Foreground to Transparent",
            vec![s(0.0, fg), s(1.0, Rgba::new(fg.r, fg.g, fg.b, 0))],
        ),
        (
            "Black, White",
            vec![s(0.0, Rgba::BLACK), s(1.0, Rgba::WHITE)],
        ),
        (
            "Spectrum",
            vec![
                s(0.0, Rgba::rgb(255, 0, 0)),
                s(0.17, Rgba::rgb(255, 255, 0)),
                s(0.34, Rgba::rgb(0, 255, 0)),
                s(0.5, Rgba::rgb(0, 255, 255)),
                s(0.67, Rgba::rgb(0, 0, 255)),
                s(0.84, Rgba::rgb(255, 0, 255)),
                s(1.0, Rgba::rgb(255, 0, 0)),
            ],
        ),
        (
            "Sunset",
            vec![
                s(0.0, Rgba::rgb(38, 14, 77)),
                s(0.45, Rgba::rgb(190, 52, 85)),
                s(0.75, Rgba::rgb(250, 140, 50)),
                s(1.0, Rgba::rgb(255, 224, 140)),
            ],
        ),
        (
            "Copper",
            vec![
                s(0.0, Rgba::rgb(46, 20, 10)),
                s(0.35, Rgba::rgb(176, 96, 52)),
                s(0.6, Rgba::rgb(240, 190, 140)),
                s(0.8, Rgba::rgb(160, 90, 50)),
                s(1.0, Rgba::rgb(60, 28, 14)),
            ],
        ),
        (
            "Chrome",
            vec![
                s(0.0, Rgba::rgb(20, 24, 32)),
                s(0.45, Rgba::rgb(210, 220, 235)),
                s(0.5, Rgba::rgb(60, 70, 90)),
                s(1.0, Rgba::rgb(235, 240, 250)),
            ],
        ),
    ]
}

fn to32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn sorted(stops: &[GradientStop]) -> Vec<GradientStop> {
    let mut v = stops.to_vec();
    v.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    v
}

/// Draws the bar and handles dragging, adding and picking stops.
fn bar(ui: &mut egui::Ui, stops: &mut Vec<GradientStop>, selected: &mut usize) -> bool {
    let width = ui.available_width().max(200.0);
    let (resp, painter) = ui.allocate_painter(Vec2::new(width, 52.0), Sense::click_and_drag());
    let strip = Rect::from_min_size(resp.rect.min, Vec2::new(width, 28.0));
    // A checkerboard shows through transparent stops.
    let cell: f32 = 7.0;
    let mut y = 0.0;
    let mut row = 0;
    while y < strip.height() {
        let mut x = 0.0;
        let mut col = row;
        while x < strip.width() {
            let r = Rect::from_min_size(
                strip.min + Vec2::new(x, y),
                Vec2::new(cell.min(strip.width() - x), cell.min(strip.height() - y)),
            );
            painter.rect_filled(
                r,
                0.0,
                if col % 2 == 0 {
                    Color32::from_gray(200)
                } else {
                    Color32::from_gray(150)
                },
            );
            x += cell;
            col += 1;
        }
        y += cell;
        row += 1;
    }
    let order = sorted(stops);
    if !order.is_empty() {
        let n = 96;
        let mut mesh = egui::Mesh::default();
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let c = to32(color_at(&order, t));
            let x = strip.min.x + t * strip.width();
            mesh.colored_vertex(Pos2::new(x, strip.min.y), c);
            mesh.colored_vertex(Pos2::new(x, strip.max.y), c);
            if i > 0 {
                let b = (i * 2) as u32;
                mesh.add_triangle(b - 2, b - 1, b);
                mesh.add_triangle(b - 1, b + 1, b);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    painter.rect_stroke(strip, 2.0, Stroke::new(1.0_f32, Color32::from_gray(90)));

    let mut changed = false;
    let x_of = |pos: f32| strip.min.x + pos.clamp(0.0, 1.0) * strip.width();
    // Stop markers sit under the strip.
    for (i, s) in stops.iter().enumerate() {
        let x = x_of(s.pos);
        let top = strip.max.y + 2.0;
        let tri = vec![
            Pos2::new(x, top),
            Pos2::new(x - 6.0, top + 9.0),
            Pos2::new(x + 6.0, top + 9.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            tri,
            Color32::from_gray(60),
            Stroke::new(
                if i == *selected { 2.0_f32 } else { 1.0_f32 },
                if i == *selected {
                    Color32::WHITE
                } else {
                    Color32::from_gray(150)
                },
            ),
        ));
        let sw = Rect::from_min_size(Pos2::new(x - 6.0, top + 9.0), Vec2::new(12.0, 11.0));
        painter.rect_filled(sw, 1.0, to32(Rgba::rgb(s.color.r, s.color.g, s.color.b)));
        painter.rect_stroke(
            sw,
            1.0,
            Stroke::new(
                if i == *selected { 2.0_f32 } else { 1.0_f32 },
                if i == *selected {
                    Color32::WHITE
                } else {
                    Color32::from_gray(150)
                },
            ),
        );
    }

    if let Some(p) = resp.interact_pointer_pos() {
        let pos = ((p.x - strip.min.x) / strip.width()).clamp(0.0, 1.0);
        if resp.drag_started() || resp.clicked() {
            // Nearest existing marker wins; otherwise a click adds a stop.
            let near = stops
                .iter()
                .enumerate()
                .map(|(i, s)| (i, (x_of(s.pos) - p.x).abs()))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match near {
                Some((i, d)) if d <= 9.0 => *selected = i,
                _ if stops.len() < 32 => {
                    let color = color_at(&order, pos);
                    stops.push(GradientStop { pos, color });
                    *selected = stops.len() - 1;
                    changed = true;
                }
                _ => {}
            }
        } else if resp.dragged() {
            if let Some(s) = stops.get_mut(*selected) {
                s.pos = pos;
                changed = true;
            }
        }
    }
    changed
}

/// The gradient editor body. Returns true when the stops changed.
pub fn gradient_controls(
    ui: &mut egui::Ui,
    stops: &mut Vec<GradientStop>,
    selected: &mut usize,
    fg: Rgba,
    bg: Rgba,
) -> bool {
    let mut changed = false;
    *selected = (*selected).min(stops.len().saturating_sub(1));
    ui.horizontal(|ui| {
        ui.label("Preset");
        egui::ComboBox::from_id_salt("grad-presets")
            .selected_text("Choose…")
            .show_ui(ui, |ui| {
                for (name, preset) in presets(fg, bg) {
                    if ui.selectable_label(false, name).clicked() {
                        *stops = preset;
                        *selected = 0;
                        changed = true;
                    }
                }
            });
    });
    changed |= bar(ui, stops, selected);
    ui.label(
        egui::RichText::new("Click the bar to add a stop. Drag a marker to move it.")
            .weak()
            .small(),
    );
    ui.separator();
    if let Some(s) = stops.get_mut(*selected) {
        ui.horizontal(|ui| {
            ui.label("Colour");
            let mut c = [s.color.r, s.color.g, s.color.b, s.color.a];
            if ui
                .color_edit_button_srgba_unmultiplied(&mut c)
                .on_hover_text("Alpha sets how transparent this stop is")
                .changed()
            {
                s.color = Rgba::new(c[0], c[1], c[2], c[3]);
                changed = true;
            }
            ui.label("Location");
            let mut pct = s.pos * 100.0;
            if ui
                .add(
                    egui::DragValue::new(&mut pct)
                        .range(0.0..=100.0)
                        .suffix(" %"),
                )
                .changed()
            {
                s.pos = pct / 100.0;
                changed = true;
            }
        });
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(stops.len() > 1, egui::Button::new("Delete stop"))
            .clicked()
        {
            stops.remove(*selected);
            *selected = (*selected).min(stops.len() - 1);
            changed = true;
        }
        if ui.button("Reverse").clicked() {
            for s in stops.iter_mut() {
                s.pos = 1.0 - s.pos;
            }
            changed = true;
        }
    });
    changed
}

/// A small preview strip of the stops, for the options bar.
pub fn gradient_swatch(ui: &mut egui::Ui, stops: &[GradientStop], size: Vec2) -> egui::Response {
    let (resp, painter) = ui.allocate_painter(size, Sense::click());
    let order = sorted(stops);
    painter.rect_filled(resp.rect, 2.0, Color32::from_gray(170));
    if !order.is_empty() {
        let n = 48;
        let mut mesh = egui::Mesh::default();
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let c = to32(color_at(&order, t));
            let x = resp.rect.min.x + t * resp.rect.width();
            mesh.colored_vertex(Pos2::new(x, resp.rect.min.y), c);
            mesh.colored_vertex(Pos2::new(x, resp.rect.max.y), c);
            if i > 0 {
                let b = (i * 2) as u32;
                mesh.add_triangle(b - 2, b - 1, b);
                mesh.add_triangle(b - 1, b + 1, b);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    painter.rect_stroke(
        resp.rect,
        2.0,
        Stroke::new(1.0_f32, Color32::from_gray(100)),
    );
    resp.on_hover_text("Edit the gradient")
}

impl crate::app::App {
    /// While the Blur Gallery is open, draws a handle for each pin or centre
    /// on the picture and lets it be dragged, with the preview following.
    pub fn blur_handles_ui(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, viewport: Rect) {
        let Some(crate::dialogs::Dialog::BlurGallery { spec, .. }) = &self.dialog else {
            return;
        };
        let handles = blur_handles(spec);
        let size = (self.doc.width, self.doc.height);
        let accent = self.theme.accent_bright();
        let mut moved: Option<(usize, (f32, f32))> = None;
        for (i, (x, y)) in handles.iter().enumerate() {
            let at = self.view.doc_to_screen(viewport, Vec2::new(*x, *y));
            let hit = Rect::from_center_size(at, Vec2::splat(18.0));
            let resp = ui
                .interact(hit, egui::Id::new(("blur-handle", i)), Sense::drag())
                .on_hover_cursor(egui::CursorIcon::Grab);
            let active = resp.dragged() || resp.hovered();
            painter.circle_filled(at, if active { 7.0 } else { 6.0 }, Color32::WHITE);
            painter.circle_stroke(at, 6.0, Stroke::new(2.0_f32, accent));
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let d = self.view.screen_to_doc(viewport, p);
                    moved = Some((i, (d.x, d.y)));
                }
            }
        }
        if let Some((i, to)) = moved {
            if let Some(mut dialog) = self.dialog.take() {
                if let crate::dialogs::Dialog::BlurGallery { spec, .. } = &mut dialog {
                    move_handle(spec, i, to, size);
                }
                crate::dialogs::update_preview(self, &mut dialog);
                self.dialog = Some(dialog);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_blur_exposes_handles_at_its_points() {
        let field = default_blur(0, 100, 80);
        assert_eq!(blur_handles(&field).len(), 2, "one per pin");
        let iris = default_blur(1, 100, 80);
        assert_eq!(blur_handles(&iris).len(), 2, "centre and size");
        assert_eq!(blur_handles(&default_blur(2, 100, 80)).len(), 1);
        assert_eq!(blur_handles(&default_blur(3, 100, 80)).len(), 1);
        assert_eq!(
            blur_handles(&default_blur(4, 100, 80)).len(),
            2,
            "path ends"
        );
    }

    #[test]
    fn dragging_a_handle_moves_the_point_it_stands_for() {
        let mut spec = default_blur(0, 100, 80);
        move_handle(&mut spec, 1, (30.0, 20.0), (100, 80));
        if let BlurSpec::Field { pins, .. } = &spec {
            assert_eq!((pins[1].0, pins[1].1), (30.0, 20.0));
            assert_eq!(pins[1].2, 30.0, "its blur strength is untouched");
        } else {
            panic!("still a field blur");
        }
        let mut path = default_blur(4, 100, 80);
        move_handle(&mut path, 0, (5.0, 6.0), (100, 80));
        if let BlurSpec::Path { points, .. } = &path {
            assert_eq!(points[0], (5.0, 6.0));
        }
    }

    #[test]
    fn the_iris_size_handle_resizes_it_and_the_centre_handle_moves_it() {
        let mut spec = default_blur(1, 200, 100);
        let (cx, cy) = match &spec {
            BlurSpec::Iris { center, .. } => *center,
            _ => unreachable!(),
        };
        move_handle(&mut spec, 1, (cx + 40.0, cy + 10.0), (200, 100));
        match &spec {
            BlurSpec::Iris { rx, ry, center, .. } => {
                assert!((rx - 40.0).abs() < 0.01 && (ry - 10.0).abs() < 0.01);
                assert_eq!(*center, (cx, cy));
            }
            _ => unreachable!(),
        }
        move_handle(&mut spec, 0, (50.0, 40.0), (200, 100));
        match &spec {
            BlurSpec::Iris { center, .. } => assert_eq!(*center, (50.0, 40.0)),
            _ => unreachable!(),
        }
    }

    #[test]
    fn handles_cannot_be_dragged_off_the_canvas_or_given_nonsense() {
        let mut spec = default_blur(3, 100, 80);
        move_handle(&mut spec, 0, (-50.0, 900.0), (100, 80));
        match &spec {
            BlurSpec::Spin { center, .. } => assert_eq!(*center, (0.0, 80.0)),
            _ => unreachable!(),
        }
        move_handle(&mut spec, 0, (f32::NAN, 5.0), (100, 80));
        match &spec {
            BlurSpec::Spin { center, .. } => assert_eq!(*center, (0.0, 80.0), "NaN is ignored"),
            _ => unreachable!(),
        }
        move_handle(&mut spec, 9, (1.0, 1.0), (100, 80));
    }
}
