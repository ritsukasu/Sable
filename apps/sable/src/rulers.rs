//! Drawing and handling the rulers and guides on the canvas.

use crate::app::App;
use crate::guides::{self, GuideDrag, GRAB_RADIUS, RULER_SIZE};
use crate::tools::Tool;
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// Guide colour: cyan, as Photoshop draws guides, readable on both light and
/// dark pictures because it is rarely a photograph's own colour.
const GUIDE: Color32 = Color32::from_rgb(0, 190, 235);

impl App {
    /// The canvas area left once the ruler strips take their share.
    pub fn viewport_for(&self, full: Rect) -> Rect {
        if self.show_rulers {
            Rect::from_min_max(full.min + Vec2::splat(RULER_SIZE), full.max)
        } else {
            full
        }
    }

    /// Draws both ruler strips and lets the user drag a guide out of either.
    pub fn rulers_ui(&mut self, ui: &mut egui::Ui, full: Rect, viewport: Rect) {
        if !self.show_rulers {
            return;
        }
        let top = Rect::from_min_max(
            Pos2::new(viewport.left(), full.top()),
            Pos2::new(viewport.right(), viewport.top()),
        );
        let left = Rect::from_min_max(
            Pos2::new(full.left(), viewport.top()),
            Pos2::new(viewport.left(), viewport.bottom()),
        );
        let corner = Rect::from_min_max(full.min, viewport.min);

        let painter = ui.painter_at(full);
        let bg = self.theme.chrome();
        let ink = self.theme.dim_text();
        painter.rect_filled(top, 0.0, bg);
        painter.rect_filled(left, 0.0, bg);
        painter.rect_filled(corner, 0.0, bg);
        let edge = Stroke::new(1.0_f32, Color32::from_black_alpha(90));
        painter.line_segment([top.left_bottom(), top.right_bottom()], edge);
        painter.line_segment([left.right_top(), left.right_bottom()], edge);

        let zoom = self.view.zoom;
        let step = guides::tick_step(zoom, 60.0);
        let minor = if step >= 5.0 { step / 5.0 } else { 0.0 };
        let font = FontId::proportional(9.0);

        for vertical in [true, false] {
            let strip = if vertical { top } else { left };
            let (lo, hi) = {
                let a = self.view.screen_to_doc(viewport, strip.min);
                let b = self.view.screen_to_doc(viewport, strip.max);
                if vertical {
                    (a.x, b.x)
                } else {
                    (a.y, b.y)
                }
            };
            let to_screen = |v: f32| {
                if vertical {
                    self.view.doc_to_screen(viewport, Vec2::new(v, 0.0)).x
                } else {
                    self.view.doc_to_screen(viewport, Vec2::new(0.0, v)).y
                }
            };
            let tick = |at: f32, len: f32| {
                if vertical {
                    [
                        Pos2::new(at, strip.bottom() - len),
                        Pos2::new(at, strip.bottom()),
                    ]
                } else {
                    [
                        Pos2::new(strip.right() - len, at),
                        Pos2::new(strip.right(), at),
                    ]
                }
            };
            let grid = if minor > 0.0 { minor } else { step };
            let mut v = (lo / grid).floor() * grid;
            let mut guard = 0;
            while v <= hi && guard < 4000 {
                guard += 1;
                let at = to_screen(v);
                let is_major =
                    (v / step).fract().abs() < 1e-3 || ((v / step).fract() - 1.0).abs() < 1e-3;
                if is_major {
                    painter.line_segment(tick(at, RULER_SIZE - 2.0), Stroke::new(1.0_f32, ink));
                    let label = format!("{}", v.round() as i64);
                    let galley = painter.layout_no_wrap(label, font.clone(), ink);
                    if vertical {
                        painter.galley(Pos2::new(at + 2.0, strip.top() + 1.0), galley, ink);
                    } else {
                        // Rotated a quarter turn, the text runs upward from
                        // its origin, so start below the tick by its length.
                        let pos = Pos2::new(strip.left() + 1.0, at + 2.0 + galley.size().x);
                        painter.add(
                            egui::epaint::TextShape::new(pos, galley, ink)
                                .with_angle(-std::f32::consts::FRAC_PI_2),
                        );
                    }
                } else {
                    painter
                        .line_segment(tick(at, 4.0), Stroke::new(1.0_f32, ink.gamma_multiply(0.6)));
                }
                v += grid;
            }
        }

        // Where the pointer is, as a line across each ruler.
        if let Some((x, y)) = self.hover_doc {
            let accent = self.theme.accent();
            let sx = self.view.doc_to_screen(viewport, Vec2::new(x, y));
            if sx.x >= viewport.left() && sx.x <= viewport.right() {
                painter.line_segment(
                    [Pos2::new(sx.x, top.top()), Pos2::new(sx.x, top.bottom())],
                    Stroke::new(1.0_f32, accent),
                );
            }
            if sx.y >= viewport.top() && sx.y <= viewport.bottom() {
                painter.line_segment(
                    [Pos2::new(left.left(), sx.y), Pos2::new(left.right(), sx.y)],
                    Stroke::new(1.0_f32, accent),
                );
            }
        }

        // Dragging out of a ruler makes a guide: the top strip makes a
        // horizontal one, the left strip a vertical one.
        for (vertical, rect, name) in [(false, top, "ruler_top"), (true, left, "ruler_left")] {
            let r = ui.interact(rect, egui::Id::new(name), Sense::drag());
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(if vertical {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            }
            if r.drag_started() {
                self.guide_drag = Some(GuideDrag {
                    vertical,
                    index: None,
                    position: 0.0,
                });
                // Guides drawn from a hidden state would be invisible.
                self.show_guides = true;
            }
            if r.dragged() {
                if let (Some(d), Some(p)) = (&mut self.guide_drag, r.interact_pointer_pos()) {
                    let doc = self.view.screen_to_doc(viewport, p);
                    d.position = if d.vertical { doc.x } else { doc.y };
                }
            }
            if r.drag_stopped() {
                if let (Some(d), Some(p)) = (self.guide_drag.take(), r.interact_pointer_pos()) {
                    if let Some(cmd) = d.release(viewport.contains(p)) {
                        self.run(cmd);
                    }
                }
                self.guide_drag = None;
            }
        }
    }

    /// Draws every guide, and the one being dragged.
    pub fn draw_guides(&self, painter: &egui::Painter, viewport: Rect) {
        if !self.show_guides {
            return;
        }
        let line = |vertical: bool, position: f32, alpha: f32| {
            let s = Stroke::new(1.0_f32, GUIDE.gamma_multiply(alpha));
            if vertical {
                let x = self
                    .view
                    .doc_to_screen(viewport, Vec2::new(position, 0.0))
                    .x;
                painter.line_segment(
                    [
                        Pos2::new(x, viewport.top()),
                        Pos2::new(x, viewport.bottom()),
                    ],
                    s,
                );
            } else {
                let y = self
                    .view
                    .doc_to_screen(viewport, Vec2::new(0.0, position))
                    .y;
                painter.line_segment(
                    [
                        Pos2::new(viewport.left(), y),
                        Pos2::new(viewport.right(), y),
                    ],
                    s,
                );
            }
        };
        let moving = self.guide_drag.and_then(|d| d.index);
        for (i, g) in self.doc.guides.iter().enumerate() {
            if Some(i) != moving {
                line(g.vertical, g.position, 1.0);
            }
        }
        if let Some(d) = self.guide_drag {
            line(d.vertical, d.position.round(), 0.8);
        }
    }

    /// With the Move tool, grabbing a guide moves it; dropping it on a ruler
    /// deletes it. Returns true when the pointer's work was a guide's.
    pub fn move_guide_input(
        &mut self,
        response: &egui::Response,
        viewport: Rect,
        ctx: &egui::Context,
        effective: Tool,
    ) -> bool {
        if effective != Tool::Move || !self.show_guides || self.doc.guides.is_empty() {
            if self.guide_drag.is_some_and(|d| d.index.is_some()) && !response.dragged() {
                self.guide_drag = None;
            }
            return false;
        }
        let zoom = self.view.zoom;
        let hover = response
            .hover_pos()
            .map(|p| self.view.screen_to_doc(viewport, p))
            .and_then(|d| guides::guide_at(&self.doc.guides, (d.x, d.y), zoom, GRAB_RADIUS));
        if let (Some(i), None) = (hover, self.guide_drag) {
            ctx.set_cursor_icon(if self.doc.guides[i].vertical {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::ResizeVertical
            });
        }
        if response.drag_started() && self.guide_drag.is_none() {
            let press = ctx
                .input(|i| i.pointer.press_origin())
                .map(|o| self.view.screen_to_doc(viewport, o));
            if let Some(d) = press {
                if let Some(i) = guides::guide_at(&self.doc.guides, (d.x, d.y), zoom, GRAB_RADIUS) {
                    let g = self.doc.guides[i];
                    self.guide_drag = Some(GuideDrag {
                        vertical: g.vertical,
                        index: Some(i),
                        position: g.position,
                    });
                }
            }
        }
        let Some(d) = self.guide_drag.filter(|d| d.index.is_some()) else {
            return false;
        };
        if let Some(p) = response.interact_pointer_pos() {
            let doc = self.view.screen_to_doc(viewport, p);
            if let Some(cur) = &mut self.guide_drag {
                cur.position = if d.vertical { doc.x } else { doc.y };
            }
        }
        if response.drag_stopped() {
            let over = response
                .interact_pointer_pos()
                .is_some_and(|p| viewport.contains(p));
            if let Some(cur) = self.guide_drag.take() {
                if let Some(cmd) = cur.release(over) {
                    self.run(cmd);
                }
            }
        }
        true
    }
}

impl App {
    /// The toast: a pill that rises from the bottom of the canvas, holds,
    /// and fades. Errors are tinted so they read as such without a dialog.
    pub fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let age = t.since.elapsed().as_secs_f32();
        if age >= crate::motion::TOAST_LIFE {
            self.toast = None;
            return;
        }
        let (alpha, rise) = crate::motion::toast_phase(age);
        let screen = ctx.screen_rect();
        let y = screen.bottom() - 56.0 + (1.0 - rise) * 14.0;
        let fill = if t.error {
            Color32::from_rgb(120, 40, 40)
        } else {
            self.theme.chrome()
        };
        let text_col = Color32::from_rgb(240, 240, 242);
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(screen.center().x, y))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                egui::Frame::none()
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(40)))
                    .rounding(6.0)
                    .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 4.0),
                        blur: 14.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(90),
                    })
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(&t.text).color(text_col));
                    });
            });
        ctx.request_repaint();
    }
}
