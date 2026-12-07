//! The canvas viewport: zoom, pan, drawing and tool interaction.

use crate::app::{App, Drag, Grab};
use crate::tools::Tool;
use egui::{Color32, Pos2, Rect, Sense, Stroke, TextureOptions, Vec2};
use sable_core::prelude::*;

/// Zoom limits. Below 1% a large image is unreadable; above 3200% one document
/// pixel fills a third of the screen, which is as far as pixel editing is
/// useful.
pub const MIN_ZOOM: f32 = 0.01;
pub const MAX_ZOOM: f32 = 32.0;

/// Where the document sits in the viewport.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub zoom: f32,
    /// The document-space point shown at the centre of the viewport.
    pub center: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            center: Vec2::ZERO,
        }
    }
}

impl View {
    pub fn doc_to_screen(&self, viewport: Rect, p: Vec2) -> Pos2 {
        viewport.center() + (p - self.center) * self.zoom
    }

    pub fn screen_to_doc(&self, viewport: Rect, p: Pos2) -> Vec2 {
        (p - viewport.center()) / self.zoom + self.center
    }

    /// The rectangle the document occupies on screen.
    pub fn image_rect(&self, viewport: Rect, w: u32, h: u32) -> Rect {
        Rect::from_min_max(
            self.doc_to_screen(viewport, Vec2::ZERO),
            self.doc_to_screen(viewport, Vec2::new(w as f32, h as f32)),
        )
    }

    /// Scales to fit, leaving a small margin, and centres.
    pub fn fit(&mut self, viewport: Rect, w: u32, h: u32) {
        let margin = 48.0;
        let sx = (viewport.width() - margin).max(1.0) / w as f32;
        let sy = (viewport.height() - margin).max(1.0) / h as f32;
        self.zoom = sx.min(sy).clamp(MIN_ZOOM, 1.0);
        self.center = Vec2::new(w as f32 / 2.0, h as f32 / 2.0);
    }

    pub fn center_on_document(&mut self, w: u32, h: u32) {
        self.center = Vec2::new(w as f32 / 2.0, h as f32 / 2.0);
    }

    /// Zooms while keeping `anchor` (a screen point) over the same pixel.
    pub fn zoom_to(&mut self, viewport: Rect, zoom: f32, anchor: Pos2) {
        let before = self.screen_to_doc(viewport, anchor);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let after = self.screen_to_doc(viewport, anchor);
        self.center += before - after;
    }
}

/// Builds the outline of a selection as document-space segments, for the
/// marching-ants overlay.
///
/// Walks the mask once and emits an edge wherever coverage crosses the halfway
/// mark. Very complex selections can produce a great many segments, so the
/// result is capped and the caller falls back to the bounding box.
pub fn selection_outline(mask: &Mask, cap: usize) -> Option<Vec<[Pos2; 2]>> {
    let mut segs = Vec::new();
    let inside = |x: i64, y: i64| mask.get(x, y) >= 128;
    for y in 0..mask.height() as i64 {
        for x in 0..mask.width() as i64 {
            if !inside(x, y) {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            if !inside(x - 1, y) {
                segs.push([Pos2::new(fx, fy), Pos2::new(fx, fy + 1.0)]);
            }
            if !inside(x + 1, y) {
                segs.push([Pos2::new(fx + 1.0, fy), Pos2::new(fx + 1.0, fy + 1.0)]);
            }
            if !inside(x, y - 1) {
                segs.push([Pos2::new(fx, fy), Pos2::new(fx + 1.0, fy)]);
            }
            if !inside(x, y + 1) {
                segs.push([Pos2::new(fx, fy + 1.0), Pos2::new(fx + 1.0, fy + 1.0)]);
            }
            if segs.len() > cap {
                return None;
            }
        }
    }
    Some(segs)
}

impl App {
    /// Draws the viewport and handles every pointer interaction in it.
    pub fn canvas_ui(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        let viewport = self.viewport_for(full);
        let response = ui.allocate_rect(viewport, Sense::click_and_drag());
        let painter = ui.painter_at(viewport);
        painter.rect_filled(viewport, 0.0, self.theme.canvas_backdrop());

        if self.first_frame {
            self.view.fit(viewport, self.doc.width, self.doc.height);
            self.first_frame = false;
        }

        self.sync_texture(ui.ctx());
        let img_rect = self
            .view
            .image_rect(viewport, self.doc.width, self.doc.height);

        // Transparency checkerboard, tiled by repeating a 2x2 texture rather
        // than emitting one rectangle per square.
        if let Some(checker) = &self.checker {
            let cell = 8.0;
            let uv = Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(
                    img_rect.width() / (cell * 2.0),
                    img_rect.height() / (cell * 2.0),
                ),
            );
            painter.image(checker.id(), img_rect, uv, Color32::WHITE);
        }
        if let Some(tex) = &self.texture {
            painter.image(
                tex.id(),
                img_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        painter.rect_stroke(
            img_rect,
            0.0,
            Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
        );

        self.draw_overlays(&painter, viewport, img_rect);
        self.draw_regions(&painter, viewport);
        self.blur_handles_ui(ui, &painter, viewport);
        self.region_handles_ui(ui, &painter, viewport);
        self.draw_guides(&painter, viewport);
        self.handle_canvas_input(ui, &response, viewport);
        self.rulers_ui(ui, full, viewport);
    }

    fn draw_overlays(&mut self, painter: &egui::Painter, viewport: Rect, img_rect: Rect) {
        let to_screen = |p: Pos2| self.view.doc_to_screen(viewport, Vec2::new(p.x, p.y));

        self.draw_paths(painter, viewport);

        // Marching ants. The dash phase advances with time, which is the cue
        // that tells a selection apart from a drawn rectangle.
        let phase = self.ants_phase;
        if let Some(mask) = &self.doc.selection {
            match &self.selection_outline {
                Some(segs) => {
                    for s in segs {
                        let a = to_screen(s[0]);
                        let b = to_screen(s[1]);
                        painter.line_segment([a, b], Stroke::new(1.0_f32, Color32::BLACK));
                        // A white dash on top, offset by the phase, gives the
                        // classic two-tone ant without per-segment dashing.
                        let t = ((a.x + a.y) * 0.25 + phase) % 8.0;
                        if t < 4.0 {
                            painter.line_segment([a, b], Stroke::new(1.0_f32, Color32::WHITE));
                        }
                    }
                }
                None => {
                    // Too complex to outline: show the bounding box instead.
                    if let Some(b) = mask.bounds() {
                        let r = Rect::from_min_max(
                            to_screen(Pos2::new(b.x as f32, b.y as f32)),
                            to_screen(Pos2::new(b.right() as f32, b.bottom() as f32)),
                        );
                        painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::WHITE));
                    }
                }
            }
        }

        // The crop box dims everything outside it.
        if let Some(c) = self.crop {
            let r = Rect::from_min_max(
                to_screen(Pos2::new(c.x as f32, c.y as f32)),
                to_screen(Pos2::new(c.right() as f32, c.bottom() as f32)),
            );
            let dim = Color32::from_black_alpha(130);
            painter.rect_filled(
                Rect::from_min_max(img_rect.min, Pos2::new(img_rect.max.x, r.min.y)),
                0.0,
                dim,
            );
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(img_rect.min.x, r.max.y), img_rect.max),
                0.0,
                dim,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(img_rect.min.x, r.min.y),
                    Pos2::new(r.min.x, r.max.y),
                ),
                0.0,
                dim,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(r.max.x, r.min.y),
                    Pos2::new(img_rect.max.x, r.max.y),
                ),
                0.0,
                dim,
            );
            painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::WHITE));
            // Rule-of-thirds guides, as every crop tool draws.
            for i in 1..3 {
                let f = i as f32 / 3.0;
                let x = r.min.x + r.width() * f;
                let y = r.min.y + r.height() * f;
                let g = Stroke::new(1.0_f32, Color32::from_white_alpha(70));
                painter.line_segment([Pos2::new(x, r.min.y), Pos2::new(x, r.max.y)], g);
                painter.line_segment([Pos2::new(r.min.x, y), Pos2::new(r.max.x, y)], g);
            }
        }

        // The shape, gradient or marquee being dragged right now.
        if let Some(drag) = &self.drag {
            let a = to_screen(Pos2::new(drag.start.0, drag.start.1));
            let b = to_screen(Pos2::new(drag.current.0, drag.current.1));
            let s = Stroke::new(1.0_f32, Color32::from_white_alpha(200));
            match self.tool {
                Tool::RectSelect | Tool::Shape | Tool::Crop => {
                    painter.rect_stroke(Rect::from_two_pos(a, b), 0.0, s);
                }
                Tool::EllipseSelect => {
                    let r = Rect::from_two_pos(a, b);
                    painter.circle_stroke(r.center(), r.width().min(r.height()) / 2.0, s);
                }
                Tool::Gradient => {
                    painter.line_segment([a, b], s);
                }

                Tool::Lasso => {
                    let pts: Vec<Pos2> = drag
                        .points
                        .iter()
                        .map(|&(x, y)| to_screen(Pos2::new(x, y)))
                        .collect();
                    if pts.len() > 1 {
                        painter.add(egui::Shape::line(pts, s));
                    }
                }
                _ => {}
            }
        }

        self.draw_point_overlays(painter, viewport);

        // The Free Transform box: outline, handles and a pivot mark.
        if let Some(session) = &self.transform {
            let handles = transform_handles(session);
            let scr: Vec<Pos2> = handles
                .iter()
                .map(|&(x, y)| self.view.doc_to_screen(viewport, Vec2::new(x, y)))
                .collect();
            let outline = [scr[0], scr[2], scr[4], scr[6], scr[0]];
            painter.add(egui::Shape::line(
                outline.to_vec(),
                Stroke::new(1.5_f32, Color32::from_rgb(255, 255, 255)),
            ));
            painter.add(egui::Shape::line(
                outline.to_vec(),
                Stroke::new(0.5_f32, Color32::from_black_alpha(160)),
            ));
            for (i, p) in scr.iter().enumerate() {
                // Corners are square, edge midpoints smaller, as is
                // conventional, so the two kinds are told apart at a glance.
                let half = if i % 2 == 0 { 4.5 } else { 3.5 };
                let r = Rect::from_center_size(*p, Vec2::splat(half * 2.0));
                painter.rect_filled(r, 1.0, Color32::WHITE);
                painter.rect_stroke(r, 1.0, Stroke::new(1.0_f32, Color32::from_black_alpha(190)));
            }
            let pivot = self.view.doc_to_screen(
                viewport,
                Vec2::new(session.transform.pivot.0, session.transform.pivot.1),
            );
            painter.circle_stroke(pivot, 5.0, Stroke::new(1.5_f32, Color32::WHITE));
            painter.line_segment(
                [
                    Pos2::new(pivot.x - 7.0, pivot.y),
                    Pos2::new(pivot.x + 7.0, pivot.y),
                ],
                Stroke::new(1.0_f32, Color32::from_black_alpha(190)),
            );
            painter.line_segment(
                [
                    Pos2::new(pivot.x, pivot.y - 7.0),
                    Pos2::new(pivot.x, pivot.y + 7.0),
                ],
                Stroke::new(1.0_f32, Color32::from_black_alpha(190)),
            );
        }

        // Where the clone stamp is copying from.
        if self.tool == Tool::CloneStamp {
            if let Some(src) = self.opts.clone_source {
                let c = self.view.doc_to_screen(viewport, Vec2::new(src.0, src.1));
                let s = Stroke::new(1.5_f32, Color32::from_rgb(120, 220, 255));
                painter.circle_stroke(c, 7.0, s);
                painter.line_segment([Pos2::new(c.x - 10.0, c.y), Pos2::new(c.x + 10.0, c.y)], s);
                painter.line_segment([Pos2::new(c.x, c.y - 10.0), Pos2::new(c.x, c.y + 10.0)], s);
            }
        }

        // The Freeze Mask, tinted red like Photoshop's, while Liquify is active.
        if self.tool == Tool::Liquify
            && self.freeze_mask.len() == (self.doc.width * self.doc.height) as usize
            && self.freeze_mask.iter().any(|v| *v > 0)
        {
            if self.freeze_dirty || self.freeze_tex.is_none() {
                let pixels = self
                    .freeze_mask
                    .iter()
                    .map(|v| Color32::from_rgba_unmultiplied(255, 40, 60, (*v as f32 * 0.5) as u8))
                    .collect();
                let image = egui::ColorImage {
                    size: [self.doc.width as usize, self.doc.height as usize],
                    pixels,
                };
                self.freeze_tex = Some(painter.ctx().load_texture(
                    "freeze-mask",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
                self.freeze_dirty = false;
            }
            if let Some(tex) = &self.freeze_tex {
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }

        // Where the healing brush is sampling from.
        if self.tool == Tool::HealBrush {
            if let Some(src) = self.heal_source {
                let c = self.view.doc_to_screen(viewport, Vec2::new(src.0, src.1));
                let s = Stroke::new(1.5_f32, Color32::from_rgb(120, 255, 170));
                painter.circle_stroke(c, 7.0, s);
                painter.line_segment([Pos2::new(c.x - 10.0, c.y), Pos2::new(c.x + 10.0, c.y)], s);
                painter.line_segment([Pos2::new(c.x, c.y - 10.0), Pos2::new(c.x, c.y + 10.0)], s);
            }
        }

        // The selection as it will land while it is being dragged.
        if let Some(d) = &self.drag {
            if matches!(d.tool, Tool::Patch | Tool::ContentMove) {
                if let Some(b) = self.doc.selection.as_ref().and_then(|m| m.bounds()) {
                    let (dx, dy) = (d.current.0 - d.start.0, d.current.1 - d.start.1);
                    let r = Rect::from_min_max(
                        to_screen(Pos2::new(b.x as f32 + dx, b.y as f32 + dy)),
                        to_screen(Pos2::new(b.right() as f32 + dx, b.bottom() as f32 + dy)),
                    );
                    let tint = if d.tool == Tool::Patch {
                        Color32::from_rgb(120, 255, 170)
                    } else {
                        Color32::from_rgb(255, 200, 90)
                    };
                    painter.rect_filled(r, 0.0, tint.gamma_multiply(0.18));
                    painter.rect_stroke(r, 0.0, Stroke::new(1.5_f32, tint));
                }
            }
        }

        // The path of a stroke whose result only appears on release.
        if let Some(d) = &self.drag {
            if matches!(
                d.tool,
                Tool::SpotHeal
                    | Tool::HistoryBrush
                    | Tool::ArtHistoryBrush
                    | Tool::BackgroundEraser
                    | Tool::PatternStamp
                    | Tool::MixerBrush
            ) && d.points.len() > 1
            {
                let tint = if d.tool == Tool::SpotHeal {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                } else {
                    Color32::from_rgba_unmultiplied(120, 200, 255, 110)
                };
                let pts: Vec<Pos2> = d
                    .points
                    .iter()
                    .map(|&(x, y)| self.view.doc_to_screen(viewport, Vec2::new(x, y)))
                    .collect();
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new((self.opts.brush.size * self.view.zoom).max(2.0), tint),
                ));
            }
        }

        // Brush outline, so the size is visible before painting.
        if self.tool.has_brush_cursor() {
            if let Some(p) = self.hover_doc {
                let c = self.view.doc_to_screen(viewport, Vec2::new(p.0, p.1));
                let r = (self.opts.size_for(self.tool) / 2.0 * self.view.zoom).max(2.0);
                painter.circle_stroke(c, r, Stroke::new(1.0_f32, Color32::from_black_alpha(160)));
                painter.circle_stroke(
                    c,
                    r + 1.0,
                    Stroke::new(1.0_f32, Color32::from_white_alpha(160)),
                );
            }
        }
    }

    fn handle_canvas_input(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        viewport: Rect,
    ) {
        let ctx = ui.ctx();
        let (modifiers, scroll, space) = ctx.input(|i| {
            (
                i.modifiers,
                i.smooth_scroll_delta,
                i.key_down(egui::Key::Space),
            )
        });

        // Ctrl/Cmd + wheel zooms; a plain wheel scrolls, as it does elsewhere.
        if response.hovered() && scroll != Vec2::ZERO {
            if modifiers.command {
                if let Some(p) = response.hover_pos() {
                    let factor = (scroll.y * 0.004).exp();
                    let z = self.view.zoom * factor;
                    self.view.zoom_to(viewport, z, p);
                }
            } else {
                self.view.center -= scroll / self.view.zoom;
            }
        }

        self.hover_doc = response.hover_pos().map(|p| {
            let d = self.view.screen_to_doc(viewport, p);
            (d.x, d.y)
        });

        // Space temporarily turns any tool into the hand.
        let effective = if space { Tool::Hand } else { self.tool };

        if self.move_guide_input(response, viewport, ctx, effective) {
            return;
        }

        if effective == Tool::Hand {
            if response.dragged() {
                self.view.center -= response.drag_delta() / self.view.zoom;
            }
            ctx.set_cursor_icon(if response.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
            return;
        }

        if effective == Tool::Zoom {
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let f = if modifiers.alt { 1.0 / 1.6 } else { 1.6 };
                    self.view.zoom_to(viewport, self.view.zoom * f, p);
                }
            }
            ctx.set_cursor_icon(egui::CursorIcon::ZoomIn);
            return;
        }

        let Some(pointer) = response.interact_pointer_pos() else {
            if response.drag_stopped() {
                self.finish_drag(modifiers);
            }
            return;
        };
        let doc = self.view.screen_to_doc(viewport, pointer);
        let p = (doc.x, doc.y);

        // The pen needs the pointer even when no button is down, for the
        // rubber band from the last anchor and the close-path highlight.
        if effective == Tool::Pen && !response.dragged() {
            self.pen.motion(p, false);
        }
        if effective == Tool::MagneticLasso && response.hovered() {
            self.magnetic_move(p);
        }
        // A double-click closes the lasso; the click it also reports must not
        // start a new one.
        let closed_now = effective == Tool::MagneticLasso && response.double_clicked();
        if closed_now {
            self.magnetic_finish(true);
        }

        if response.drag_started() {
            // egui reports the start once the pointer has travelled a few
            // pixels, so `p` is already past where the button went down. A tool
            // that picks something under the press (an anchor, a transform
            // handle) or lays a point there must use the press position.
            let press = ctx
                .input(|i| i.pointer.press_origin())
                .map(|o| self.view.screen_to_doc(viewport, o))
                .map_or(p, |d| (d.x, d.y));
            let start = match effective {
                Tool::Pen | Tool::PathSelect | Tool::Transform => press,
                t if t.uses_points() => press,
                _ => p,
            };
            self.begin_drag(effective, start);
            if matches!(effective, Tool::Pen | Tool::PathSelect | Tool::Transform)
                || effective.uses_points()
            {
                // Catch up to where the pointer is now, so the first frame of
                // the drag already shows the motion that triggered it.
                self.continue_drag(p, modifiers);
            }
        } else if response.dragged() {
            self.continue_drag(p, modifiers);
        } else if response.drag_stopped() {
            self.continue_drag(p, modifiers);
            self.finish_drag(modifiers);
        } else if response.clicked() && !closed_now {
            self.canvas_click(effective, p, modifiers);
        }
    }

    /// The handles of Perspective Crop, Warp, Puppet Warp and Perspective
    /// Warp, and the line the Magnetic Lasso is laying.
    fn draw_point_overlays(&self, painter: &egui::Painter, viewport: Rect) {
        let to_screen = |p: (f32, f32)| self.view.doc_to_screen(viewport, Vec2::new(p.0, p.1));
        let white = Stroke::new(1.5_f32, Color32::WHITE);
        let shadow = Stroke::new(3.0_f32, Color32::from_black_alpha(110));
        let line = |pts: Vec<Pos2>| {
            painter.add(egui::Shape::line(pts.clone(), shadow));
            painter.add(egui::Shape::line(pts, white));
        };
        let handle = |p: Pos2, round: bool, active: bool| {
            let fill = if active {
                self.theme.accent()
            } else {
                Color32::WHITE
            };
            if round {
                painter.circle_filled(p, 5.0, fill);
                painter.circle_stroke(p, 5.0, Stroke::new(1.0_f32, Color32::from_black_alpha(200)));
            } else {
                let r = Rect::from_center_size(p, Vec2::splat(9.0));
                painter.rect_filled(r, 1.0, fill);
                painter.rect_stroke(r, 1.0, Stroke::new(1.0_f32, Color32::from_black_alpha(200)));
            }
        };
        if let Some(s) = &self.point_session {
            let pts: Vec<Pos2> = s.points.iter().map(|&p| to_screen(p)).collect();
            match s.tool {
                Tool::PerspectiveCrop | Tool::PerspectiveWarp if pts.len() == 4 => {
                    line(vec![pts[0], pts[1], pts[2], pts[3], pts[0]]);
                }
                Tool::Warp => {
                    let n = crate::warpsession::WARP_CELLS as usize + 1;
                    for j in 0..n {
                        line((0..n).map(|i| pts[j * n + i]).collect());
                    }
                    for i in 0..n {
                        line((0..n).map(|j| pts[j * n + i]).collect());
                    }
                }
                _ => {}
            }
            for (i, p) in pts.iter().enumerate() {
                handle(*p, s.tool == Tool::PuppetWarp, s.grab == Some(i));
            }
        }
        if let Some(m) = &self.magnetic {
            let committed: Vec<Pos2> = m.anchors.iter().map(|&p| to_screen(p)).collect();
            for leg in &m.legs {
                if leg.len() > 1 {
                    line(leg.iter().map(|&p| to_screen(p)).collect());
                }
            }
            if m.preview.len() > 1 {
                line(m.preview.iter().map(|&p| to_screen(p)).collect());
            }
            for (i, p) in committed.iter().enumerate() {
                handle(*p, false, i == 0);
            }
        }
    }

    pub(crate) fn begin_drag(&mut self, tool: Tool, p: (f32, f32)) {
        let p = if tool.snaps_to_guides() {
            self.snapped(p)
        } else {
            p
        };
        // The pen is not a drag in the usual sense: a press lays an anchor,
        // and dragging from it shapes that anchor's handles.
        if tool == Tool::Pen {
            let event = self.pen.press(p, self.view.zoom);
            self.handle_pen_event(event);
            return;
        }
        if tool == Tool::PathSelect {
            self.begin_path_drag(p);
            return;
        }
        if tool == Tool::Transform {
            self.begin_transform_drag(p);
            return;
        }
        if tool.uses_points() {
            self.point_press(p);
            return;
        }
        if tool == Tool::MagneticLasso {
            return; // anchors are laid by clicks, not drags
        }
        if tool.paints() && !self.check_layer_editable() {
            return;
        }
        // The clone stamp needs somewhere to copy from before it can paint.
        if tool == Tool::CloneStamp && self.opts.clone_source.is_none() {
            self.fail("Alt-click to set the clone source first".into());
            return;
        }
        if tool == Tool::PatternStamp && self.pattern.is_none() {
            self.fail("Define a pattern first: select an area, then Edit > Define Pattern".into());
            return;
        }
        if tool == Tool::HealBrush && self.heal_source.is_none() {
            self.fail("Alt-click to set the healing source first".into());
            return;
        }
        if matches!(tool, Tool::Patch | Tool::ContentMove) && self.doc.selection.is_none() {
            self.fail("Make a selection first, then drag it".into());
            return;
        }
        self.drag = Some(Drag {
            tool,
            start: p,
            current: p,
            points: vec![p],
        });
        if tool == Tool::Liquify {
            if self.opts.liquify_freeze == crate::tools::FreezeBrush::Off {
                self.begin_liquify();
            } else {
                self.paint_freeze(p, p);
            }
        }
        if let Some(mode) = tool.stroke_mode() {
            let mut stroke = sable_core::paint::Stroke::with_mode(
                self.doc.width,
                self.doc.height,
                self.opts.brush,
                self.opts.foreground,
                mode,
            );
            stroke.set_seed(self.next_stroke_seed());
            stroke.tone_range = self.opts.tone_range;
            if let Some(src) = self.opts.clone_source {
                stroke.set_clone_source(src, p);
            }
            stroke.add_point(p.0, p.1, 1.0);
            self.stroke = Some(stroke);
            self.preview_stroke();
        }
    }

    /// The offset the clone stamp copies from for a stroke starting at `p`,
    /// matching how the live stroke was built.
    fn clone_offset_for(&self, p: (f32, f32)) -> (i64, i64) {
        match self.opts.clone_source {
            Some(src) => ((src.0 - p.0).round() as i64, (src.1 - p.1).round() as i64),
            None => (0, 0),
        }
    }

    /// Picks up a Free Transform handle, starting a session if none is open.
    fn begin_transform_drag(&mut self, p: (f32, f32)) {
        if self.transform.is_none() {
            self.begin_transform();
        }
        let Some(session) = &mut self.transform else {
            return;
        };
        let grab = transform_grab(session, p, self.view.zoom);
        session.grab = Some(grab);
        session.grab_start = p;
        session.grab_transform = session.transform;
    }

    /// Turns a finished pen gesture into a saved path or a shape layer.
    pub(crate) fn handle_pen_event(&mut self, event: crate::pen::PenEvent) {
        use crate::pen::{PenEvent, PenOutput};
        let PenEvent::Completed(mut path) = event else {
            return;
        };
        match self.opts.pen_output {
            PenOutput::Path => {
                path.name = format!("Path {}", self.doc.paths.len() + 1);
                self.run(Command::AddPath { path });
                self.layer_tab = crate::dock::LayerTab::Paths;
            }
            PenOutput::ShapeLayer => {
                let name = format!("Shape {}", self.doc.layer_count());
                path.name = name.clone();
                self.run(Command::AddShapeLayer {
                    name,
                    path,
                    fill: Some(self.opts.foreground),
                    stroke: None,
                });
                self.layer_tab = crate::dock::LayerTab::Layers;
            }
        }
    }

    pub(crate) fn continue_drag(&mut self, p: (f32, f32), _modifiers: egui::Modifiers) {
        let p = match &self.drag {
            Some(d) if d.tool.snaps_to_guides() => self.snapped(p),
            _ => p,
        };
        if self.tool == Tool::Pen {
            let event = self.pen.motion(p, true);
            self.handle_pen_event(event);
            return;
        }
        if self.tool == Tool::PathSelect {
            if let Some(edit) = &mut self.path_edit {
                crate::pathedit::drag(edit, p, _modifiers.alt);
            }
            return;
        }
        if self.tool.uses_points() {
            self.point_drag(p);
            return;
        }
        if self.tool == Tool::Transform {
            if let Some(session) = &mut self.transform {
                apply_transform_drag(session, p, _modifiers.shift);
                self.preview_transform();
            }
            return;
        }
        let Some(drag) = &mut self.drag else { return };
        let previous = drag.current;
        let is_liquify = drag.tool == Tool::Liquify;
        drag.current = p;
        if is_liquify {
            self.liquify_segment(previous, p);
        }
        let Some(drag) = &mut self.drag else { return };
        // Keep the lasso path from growing without bound on a slow drag.
        if drag
            .points
            .last()
            .is_none_or(|&l| (l.0 - p.0).abs() + (l.1 - p.1).abs() > 0.75)
        {
            drag.points.push(p);
        }
        if self.stroke.is_some() {
            if let Some(s) = &mut self.stroke {
                s.add_point(p.0, p.1, 1.0);
            }
            self.preview_stroke();
        }
        // Read the tool from the drag, not from `self`: a tool switched with
        // the pointer down must not change what the drag is doing.
        if let Some(d) = &self.drag {
            if d.tool == Tool::Crop {
                self.crop = Some(rect_from(d.start, d.current));
            }
        }
    }

    pub(crate) fn canvas_click(&mut self, tool: Tool, p: (f32, f32), modifiers: egui::Modifiers) {
        let (x, y) = (p.0.floor() as i64, p.1.floor() as i64);
        match tool {
            Tool::MagneticLasso => self.magnetic_click(p),
            t if t.uses_points() => self.point_click(p),
            // A click that never became a drag still lays an anchor: egui
            // reports it here rather than through begin_drag, so the pen has
            // to be handled in both places.
            Tool::Pen => {
                let event = self.pen.press(p, self.view.zoom);
                self.handle_pen_event(event);
                self.pen.release();
            }
            Tool::PathSelect => {
                // A click on an anchor selects it (showing its handles); a
                // click on nothing clears the selection.
                self.path_sel = self.path_hit(p).map(|h| h.target);
            }
            Tool::Eyedropper => self.pick_color(x, y, modifiers.alt),
            Tool::PaintBucket => {
                if self.check_layer_editable() {
                    self.run(Command::BucketFill {
                        x,
                        y,
                        color: self.opts.foreground,
                        tolerance: self.opts.tolerance,
                        contiguous: self.opts.contiguous,
                    });
                }
            }
            Tool::MagicWand => self.run(Command::SelectByColor {
                x,
                y,
                tolerance: self.opts.tolerance,
                contiguous: self.opts.contiguous,
                mode: self.selection_op(modifiers),
            }),
            Tool::CloneStamp if modifiers.alt => {
                self.opts.clone_source = Some(p);
                self.status(format!("Clone source set at {}, {}", x, y));
            }
            Tool::RedEye => {
                self.run(Command::RedEye {
                    x: p.0,
                    y: p.1,
                    radius: self.opts.brush.size / 2.0,
                    darken: self.opts.red_eye_darken,
                });
            }
            Tool::MagicEraser => {
                self.run(Command::MagicEraser {
                    x,
                    y,
                    tolerance: self.opts.tolerance,
                    contiguous: self.opts.contiguous,
                });
            }
            Tool::HealBrush if modifiers.alt => {
                self.heal_source = Some(p);
                self.status(format!("Healing source set at {}, {}", x, y));
            }
            Tool::Liquify => {
                if self.opts.liquify_freeze != crate::tools::FreezeBrush::Off {
                    self.paint_freeze(p, p);
                } else if self.check_layer_editable() {
                    let mut stroke = self.liquify_stroke(&[p]);
                    stroke.steps = 6;
                    let frozen = self.frozen_for_command();
                    self.run(Command::Liquify {
                        strokes: vec![stroke],
                        frozen,
                    });
                }
            }
            Tool::SpotHeal => {
                if self.check_layer_editable() {
                    let seed = self.next_stroke_seed();
                    self.run(Command::SpotHeal {
                        points: vec![p],
                        size: self.opts.brush.size,
                        seed,
                    });
                }
            }
            Tool::Type => {
                self.dialog = Some(match self.text_layer_at(p) {
                    Some(id) => {
                        let at = self.load_text_settings(id).unwrap_or(p);
                        self.run(Command::SelectLayer { layer: id });
                        crate::dialogs::Dialog::edit_text(at, id)
                    }
                    None => crate::dialogs::Dialog::text_at(p),
                });
            }
            t if t.stroke_mode().is_some() => {
                // A click with no drag is still a dab.
                if t == Tool::CloneStamp && self.opts.clone_source.is_none() {
                    self.fail("Alt-click to set the clone source first".into());
                    return;
                }
                if self.check_layer_editable() {
                    let seed = self.next_stroke_seed();
                    self.run(Command::Paint {
                        points: vec![(p.0, p.1, 1.0)],
                        brush: self.opts.brush,
                        color: self.opts.foreground,
                        mode: t.stroke_mode().expect("checked by the guard"),
                        clone_offset: self.clone_offset_for(p),
                        tone_range: self.opts.tone_range,
                        seed,
                    });
                }
            }
            // A click with a selection tool clears the selection, which is
            // what every editor does and what users reach for.
            Tool::RectSelect | Tool::EllipseSelect | Tool::Lasso
                if self.doc.selection.is_some() =>
            {
                self.run(Command::Deselect);
            }
            _ => {}
        }
    }

    pub(crate) fn finish_drag(&mut self, modifiers: egui::Modifiers) {
        if self.tool == Tool::Pen {
            let event = self.pen.release();
            self.handle_pen_event(event);
            return;
        }
        if self.tool == Tool::PathSelect {
            if let Some(edit) = self.path_edit.take() {
                if edit.working != edit.original {
                    self.run(Command::SetPath {
                        index: edit.index,
                        path: edit.working,
                    });
                }
            }
            return;
        }
        if self.tool == Tool::Transform {
            if let Some(session) = &mut self.transform {
                session.grab = None;
            }
            self.drag = None;
            return;
        }
        if self.tool.uses_points() {
            self.point_release();
            self.drag = None;
            return;
        }
        let Some(drag) = self.drag.take() else { return };
        let mode = self.selection_op(modifiers);
        let moved = (drag.start.0 - drag.current.0).abs() + (drag.start.1 - drag.current.1).abs();

        match drag.tool {
            t if t.stroke_mode().is_some() => {
                let points: Vec<(f32, f32, f32)> =
                    drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                // Roll the layer back to before the live preview, so the
                // command below paints the stroke exactly once.
                self.discard_stroke_preview();
                if !points.is_empty() {
                    self.run(Command::Paint {
                        points,
                        brush: self.opts.brush,
                        color: self.opts.foreground,
                        mode: t.stroke_mode().expect("checked by the guard"),
                        clone_offset: self.clone_offset_for(drag.start),
                        tone_range: self.opts.tone_range,
                        // The same seed the live preview used, so committing
                        // reproduces the dabs that were already on screen.
                        seed: self.stroke_seed,
                    });
                }
                // An aligned clone keeps its offset, so the next stroke
                // continues the same copy rather than restarting it.
                if t == Tool::CloneStamp && !self.opts.clone_aligned {
                    // Non-aligned: every stroke starts from the same source.
                } else if t == Tool::CloneStamp {
                    if let Some(src) = self.opts.clone_source {
                        let d = (drag.current.0 - drag.start.0, drag.current.1 - drag.start.1);
                        self.opts.clone_source = Some((src.0 + d.0, src.1 + d.1));
                    }
                }
            }
            Tool::BackgroundEraser => {
                let points = drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                self.run(Command::BackgroundErase {
                    points,
                    brush: self.opts.brush,
                    tolerance: self.opts.tolerance,
                });
            }
            Tool::PatternStamp => {
                if let Some(pattern) = self.pattern.clone() {
                    let points = drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                    let seed = self.next_stroke_seed();
                    self.run(Command::PatternStamp {
                        points,
                        brush: self.opts.brush,
                        pattern,
                        seed,
                    });
                }
            }
            Tool::MixerBrush => {
                let points = drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                self.run(Command::MixerBrush {
                    points,
                    brush: self.opts.brush,
                    color: self.opts.foreground,
                    wetness: self.opts.mixer_wetness,
                    load: self.opts.mixer_load,
                    mix: self.opts.mixer_mix,
                });
            }
            Tool::ArtHistoryBrush => match self.history_brush_source() {
                Ok(source) => {
                    let points = drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                    let seed = self.next_stroke_seed();
                    self.run(Command::ArtHistoryBrush {
                        points,
                        brush: self.opts.brush,
                        source,
                        seed,
                    });
                }
                Err(e) => self.fail(e),
            },
            Tool::HistoryBrush => match self.history_brush_source() {
                Ok(source) => {
                    let points = drag.points.iter().map(|&(x, y)| (x, y, 1.0)).collect();
                    let seed = self.next_stroke_seed();
                    self.run(Command::HistoryBrush {
                        points,
                        brush: self.opts.brush,
                        source,
                        seed,
                    });
                }
                Err(e) => self.fail(e),
            },
            Tool::HealBrush => {
                let Some(src) = self.heal_source else { return };
                let seed = self.next_stroke_seed();
                // Source minus where the stroke began: the same copy distance
                // for every dab, however the stroke wanders.
                let offset = (src.0 - drag.start.0, src.1 - drag.start.1);
                self.run(Command::HealFrom {
                    points: drag.points,
                    size: self.opts.brush.size,
                    offset,
                    seed,
                });
                // Aligned, like the clone stamp: the next stroke carries on
                // from where this one left the source.
                self.heal_source = Some((
                    src.0 + drag.current.0 - drag.start.0,
                    src.1 + drag.current.1 - drag.start.1,
                ));
            }
            Tool::Patch | Tool::ContentMove => {
                let dx = (drag.current.0 - drag.start.0).round() as i64;
                let dy = (drag.current.1 - drag.start.1).round() as i64;
                if dx == 0 && dy == 0 {
                    return;
                }
                self.run(if drag.tool == Tool::Patch {
                    Command::Patch { dx, dy }
                } else {
                    Command::ContentAwareMove { dx, dy }
                });
            }
            Tool::SpotHeal => {
                let seed = self.next_stroke_seed();
                self.run(Command::SpotHeal {
                    points: drag.points,
                    size: self.opts.brush.size,
                    seed,
                });
            }
            Tool::Liquify => {
                if self.opts.liquify_freeze != crate::tools::FreezeBrush::Off {
                    return; // the mask was painted live
                }
                self.discard_liquify();
                if drag.points.len() > 1 {
                    let stroke = self.liquify_stroke(&drag.points);
                    let frozen = self.frozen_for_command();
                    self.run(Command::Liquify {
                        strokes: vec![stroke],
                        frozen,
                    });
                }
            }
            Tool::RectSelect | Tool::EllipseSelect => {
                if moved < 1.0 {
                    return; // a click, handled as a deselect elsewhere
                }
                let rect = rect_from(
                    drag.start,
                    constrain(drag.start, drag.current, modifiers.shift),
                );
                let cmd = if drag.tool == Tool::RectSelect {
                    Command::SelectRect { rect, mode }
                } else {
                    Command::SelectEllipse { rect, mode }
                };
                self.run(cmd);
                self.apply_pending_feather();
            }
            Tool::Lasso => {
                if drag.points.len() >= 3 {
                    self.run(Command::SelectPolygon {
                        points: drag.points,
                        mode,
                    });
                    self.apply_pending_feather();
                }
            }
            Tool::Crop => {
                // The box stays up until confirmed, so it can be adjusted.
                if moved < 2.0 {
                    self.crop = None;
                } else {
                    self.status("Press Enter to crop, or Esc to cancel".into());
                }
            }
            Tool::Gradient => {
                if moved >= 1.0 {
                    let cmd = match &self.opts.gradient_stops {
                        Some(stops) => Command::GradientStops {
                            kind: self.opts.gradient,
                            from: drag.start,
                            to: drag.current,
                            stops: stops.clone(),
                            opacity: self.opts.opacity,
                            reverse: self.opts.gradient_reverse,
                        },
                        None => Command::Gradient {
                            kind: self.opts.gradient,
                            from: drag.start,
                            to: drag.current,
                            start: self.opts.foreground,
                            end: self.opts.background,
                            opacity: self.opts.opacity,
                        },
                    };
                    self.run(cmd);
                }
            }
            Tool::Shape => {
                if moved >= 1.0 {
                    let end = constrain(drag.start, drag.current, modifiers.shift);
                    self.run(Command::Shape {
                        kind: self.opts.shape,
                        from: drag.start,
                        to: end,
                        fill: self.opts.shape_fill.then_some(self.opts.foreground),
                        stroke: self
                            .opts
                            .shape_stroke
                            .then_some((self.opts.background, self.opts.stroke_width)),
                        opacity: self.opts.opacity,
                    });
                }
            }
            Tool::Move => {
                let dx = (drag.current.0 - drag.start.0).round() as i64;
                let dy = (drag.current.1 - drag.start.1).round() as i64;
                if dx != 0 || dy != 0 {
                    self.move_active_layer(dx, dy);
                }
            }
            _ => {}
        }
    }
}

/// Builds a document-space rectangle from two drag corners.
pub fn rect_from(a: (f32, f32), b: (f32, f32)) -> sable_core::selection::Rect {
    sable_core::selection::Rect::from_corners(a.0, a.1, b.0, b.1)
}

/// With Shift held, squares off a drag, keeping the direction the user is
/// actually dragging in.
pub fn constrain(start: (f32, f32), end: (f32, f32), shift: bool) -> (f32, f32) {
    if !shift {
        return end;
    }
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let m = dx.abs().max(dy.abs());
    (start.0 + m * dx.signum(), start.1 + m * dy.signum())
}

/// The eight handle positions of a transform box, clockwise from top-left.
///
/// Index 0,2,4,6 are the corners and 1,3,5,7 the edge midpoints, which is the
/// order the scale maths below relies on.
impl crate::app::App {
    /// What Direct Selection would grab at `p`: anchors and handles within a
    /// few screen pixels, however far the view is zoomed.
    fn path_hit(&self, p: (f32, f32)) -> Option<crate::pathedit::Hit> {
        let path = self.doc.active_path.and_then(|i| self.doc.paths.get(i))?;
        let radius = 7.0 / self.view.zoom.max(0.01);
        crate::pathedit::hit(path, p, radius, self.path_sel)
    }

    /// Starts dragging the anchor or handle under the pointer, if any.
    fn begin_path_drag(&mut self, p: (f32, f32)) {
        let Some(index) = self.doc.active_path else {
            return;
        };
        let Some(hit) = self.path_hit(p) else {
            self.path_sel = None;
            return;
        };
        let Some(original) = self.doc.paths.get(index).cloned() else {
            return;
        };
        self.path_sel = Some(hit.target);
        self.path_edit = Some(crate::pathedit::Edit {
            index,
            hit,
            start: p,
            working: original.clone(),
            original,
        });
    }

    /// Draws the selected saved path, and the pen gesture in progress.
    ///
    /// A path paints nothing into the document, so without an outline on the
    /// canvas there is no way to see what you have drawn.
    fn draw_paths(&self, painter: &egui::Painter, viewport: Rect) {
        let to_screen = |p: (f32, f32)| self.view.doc_to_screen(viewport, Vec2::new(p.0, p.1));
        let accent = self.theme.accent_bright();

        // The saved path that is selected, so the Paths panel and the canvas
        // agree about which one you are working on.
        if self.tool == Tool::Pen || self.tool == Tool::PathSelect {
            // While an anchor is being dragged, show the dragged copy.
            let shown = match &self.path_edit {
                Some(e) => Some(&e.working),
                None => self.doc.active_path.and_then(|i| self.doc.paths.get(i)),
            };
            if let Some(path) = shown {
                for poly in path.flatten(sable_core::path::FLATTEN_TOLERANCE) {
                    for pair in poly.windows(2) {
                        painter.line_segment(
                            [to_screen(pair[0]), to_screen(pair[1])],
                            Stroke::new(1.0_f32, accent),
                        );
                    }
                }
                let editing = self.tool == Tool::PathSelect;
                for (si, sub) in path.subpaths.iter().enumerate() {
                    for (ai, a) in sub.anchors.iter().enumerate() {
                        let picked = editing
                            && self.path_sel
                                == Some(crate::pathedit::Target { sub: si, index: ai });
                        if picked && !a.is_corner() {
                            let p = to_screen(a.point);
                            for h in [a.in_handle, a.out_handle] {
                                let hp = to_screen(h);
                                painter.line_segment(
                                    [p, hp],
                                    Stroke::new(1.0_f32, accent.gamma_multiply(0.7)),
                                );
                                painter.circle_filled(hp, 3.0, accent);
                            }
                        }
                        anchor_dot(painter, to_screen(a.point), accent, picked);
                    }
                }
            }
        }

        if !self.pen.is_active() {
            return;
        }

        let anchors = self.pen.anchors();

        // The committed part of the gesture.
        if anchors.len() >= 2 {
            let sub = sable_core::path::SubPath::new(anchors.to_vec(), false);
            let poly = sub.flatten(sable_core::path::FLATTEN_TOLERANCE);
            for pair in poly.windows(2) {
                painter.line_segment(
                    [to_screen(pair[0]), to_screen(pair[1])],
                    Stroke::new(1.5_f32, accent),
                );
            }
        }

        // A rubber band from the last anchor to the pointer, so the next
        // segment is visible before it is committed.
        if let (Some(last), Some(hover)) = (anchors.last(), self.pen.hover()) {
            if !self.pen.is_dragging() {
                let band = Stroke::new(1.0_f32, accent.gamma_multiply(0.55));
                painter.line_segment([to_screen(last.point), to_screen(hover)], band);
            }
        }

        // Handles for the anchor being dragged, drawn as Photoshop does: a
        // thin line from the point to each control, with a small dot on it.
        for a in anchors {
            let p = to_screen(a.point);
            if !a.is_corner() {
                for h in [a.in_handle, a.out_handle] {
                    let hp = to_screen(h);
                    painter.line_segment([p, hp], Stroke::new(1.0_f32, accent.gamma_multiply(0.7)));
                    painter.circle_filled(hp, 2.5, accent);
                }
            }
            anchor_dot(painter, p, accent, true);
        }

        // The point that would close the path, highlighted when the pointer
        // is near enough that clicking would close it.
        if let Some(hover) = self.pen.hover() {
            if self.pen.would_close(hover, self.view.zoom) {
                let first = to_screen(anchors[0].point);
                painter.circle_stroke(first, 6.0, Stroke::new(2.0_f32, accent));
            }
        }
    }
}

/// A path anchor: a small square, filled when it is live.
fn anchor_dot(painter: &egui::Painter, p: Pos2, accent: Color32, live: bool) {
    let r = 3.0;
    let rect = Rect::from_center_size(p, Vec2::splat(r * 2.0));
    if live {
        painter.rect_filled(rect, 0.0, accent);
    } else {
        painter.rect_filled(rect, 0.0, Color32::WHITE);
    }
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, Color32::BLACK));
}

pub fn transform_handles(session: &crate::app::TransformSession) -> [(f32, f32); 8] {
    let b = session.bounds;
    let (x0, y0) = (b.x as f32, b.y as f32);
    let (x1, y1) = (b.right() as f32, b.bottom() as f32);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let m = session.transform.matrix();
    let pts = [
        (x0, y0),
        (mx, y0),
        (x1, y0),
        (x1, my),
        (x1, y1),
        (mx, y1),
        (x0, y1),
        (x0, my),
    ];
    let mut out = [(0.0, 0.0); 8];
    for (i, p) in pts.iter().enumerate() {
        out[i] = m.apply(p.0, p.1);
    }
    out
}

/// Decides what a press at `p` has hold of.
///
/// `zoom` matters because the hit radius is in screen pixels: a handle must
/// stay grabbable when the document is zoomed out.
pub fn transform_grab(session: &crate::app::TransformSession, p: (f32, f32), zoom: f32) -> Grab {
    let handles = transform_handles(session);
    // The radius is 10 screen pixels, converted to document units so a handle
    // stays grabbable when zoomed out. It is then capped at a quarter of the
    // smaller side: on a small box, generous handles would otherwise cover the
    // middle and leave no way to drag the box itself.
    let smaller = (session.bounds.w.min(session.bounds.h) as f32).max(1.0);
    let hit = (10.0 / zoom.max(0.05)).max(3.0).min(smaller / 4.0);
    // Nearest handle wins. Taking the first match would pick a neighbour when
    // two handles are close together on a small box.
    let nearest = handles
        .iter()
        .enumerate()
        .map(|(i, h)| (i, ((h.0 - p.0).powi(2) + (h.1 - p.1).powi(2)).sqrt()))
        .filter(|(_, d)| *d <= hit)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    if let Some((i, _)) = nearest {
        return Grab::Handle(i);
    }
    // Inside the transformed box moves it; outside rotates.
    if point_in_quad(p, [handles[0], handles[2], handles[4], handles[6]]) {
        Grab::Body
    } else {
        Grab::Rotate
    }
}

/// Even-odd test against a convex quad.
fn point_in_quad(p: (f32, f32), q: [(f32, f32); 4]) -> bool {
    let mut inside = false;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let t = (p.1 - a.1) / (b.1 - a.1);
            if p.0 < a.0 + t * (b.0 - a.0) {
                inside = !inside;
            }
        }
    }
    inside
}

/// Updates a transform session for a drag to `p`.
pub fn apply_transform_drag(
    session: &mut crate::app::TransformSession,
    p: (f32, f32),
    shift: bool,
) {
    let Some(grab) = session.grab else { return };
    let start = session.grab_start;
    let base = session.grab_transform;
    let pivot = base.pivot;

    match grab {
        Grab::Body => {
            session.transform = sable_core::transform::Transform {
                translate: (
                    base.translate.0 + (p.0 - start.0),
                    base.translate.1 + (p.1 - start.1),
                ),
                ..base
            };
        }
        Grab::Rotate => {
            let a0 = (start.1 - pivot.1).atan2(start.0 - pivot.0);
            let a1 = (p.1 - pivot.1).atan2(p.0 - pivot.0);
            let mut deg = base.rotation + (a1 - a0).to_degrees();
            if shift {
                // Snap to 15 degrees, as every transform tool does.
                deg = (deg / 15.0).round() * 15.0;
            }
            session.transform = sable_core::transform::Transform {
                rotation: deg,
                ..base
            };
        }
        Grab::Handle(i) => {
            // Scale by how much further the pointer is from the pivot than
            // where the drag began, measured along each axis.
            let dx0 = start.0 - pivot.0;
            let dy0 = start.1 - pivot.1;
            let dx1 = p.0 - pivot.0;
            let dy1 = p.1 - pivot.1;
            let ratio = |a: f32, b: f32| {
                if a.abs() < 0.5 {
                    1.0
                } else {
                    (b / a).clamp(-8.0, 8.0)
                }
            };
            // Edge handles scale one axis only.
            let horizontal = matches!(i, 0 | 2 | 3 | 4 | 6 | 7);
            let vertical = matches!(i, 0 | 1 | 2 | 4 | 5 | 6);
            let mut sx = if horizontal {
                base.scale.0 * ratio(dx0, dx1)
            } else {
                base.scale.0
            };
            let mut sy = if vertical {
                base.scale.1 * ratio(dy0, dy1)
            } else {
                base.scale.1
            };
            if shift {
                // Keep the proportions: the larger change drives both axes.
                let f = if (sx / base.scale.0 - 1.0).abs() > (sy / base.scale.1 - 1.0).abs() {
                    sx / base.scale.0
                } else {
                    sy / base.scale.1
                };
                sx = base.scale.0 * f;
                sy = base.scale.1 * f;
            }
            // A zero scale cannot be undone, so hold it just off zero.
            let floor = 0.02;
            session.transform = sable_core::transform::Transform {
                scale: (
                    if sx.abs() < floor {
                        floor * sx.signum().max(0.0).max(1.0)
                    } else {
                        sx
                    },
                    if sy.abs() < floor {
                        floor * sy.signum().max(0.0).max(1.0)
                    } else {
                        sy
                    },
                ),
                ..base
            };
        }
    }
}

/// Texture options: nearest sampling once a pixel is big enough to see, so
/// zoomed-in editing shows real pixels rather than a blur.
pub fn texture_options(zoom: f32) -> TextureOptions {
    if zoom >= 2.0 {
        TextureOptions::NEAREST
    } else {
        TextureOptions::LINEAR
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_pen_click_lays_an_anchor() {
        // The regression this guards: the pen was handled only in
        // begin_drag, which egui calls for a drag. A plain click arrives
        // through canvas_click, so clicking laid no anchors at all.
        let mut a = app(Tool::Pen);
        a.canvas_click(Tool::Pen, (10.0, 10.0), egui::Modifiers::default());
        assert_eq!(a.pen.anchors().len(), 1);
        a.canvas_click(Tool::Pen, (30.0, 10.0), egui::Modifiers::default());
        assert_eq!(a.pen.anchors().len(), 2);
    }

    #[test]
    fn clicking_the_first_anchor_saves_the_path() {
        let mut a = app(Tool::Pen);
        a.opts.pen_output = crate::pen::PenOutput::Path;
        for p in [(4.0, 4.0), (20.0, 4.0), (20.0, 20.0)] {
            a.canvas_click(Tool::Pen, p, egui::Modifiers::default());
        }
        assert!(a.doc.paths.is_empty(), "nothing saved while still drawing");

        a.canvas_click(Tool::Pen, (4.2, 4.1), egui::Modifiers::default());
        assert_eq!(a.doc.paths.len(), 1, "closing the path saves it");
        assert!(a.doc.paths[0].subpaths[0].closed);
        assert_eq!(a.layer_tab, crate::dock::LayerTab::Paths);
    }

    #[test]
    fn the_pen_can_make_a_shape_layer_instead() {
        let mut a = app(Tool::Pen);
        a.opts.pen_output = crate::pen::PenOutput::ShapeLayer;
        let before = a.doc.layer_count();
        for p in [(4.0, 4.0), (20.0, 4.0), (20.0, 20.0), (4.1, 4.1)] {
            a.canvas_click(Tool::Pen, p, egui::Modifiers::default());
        }
        assert_eq!(a.doc.layer_count(), before + 1);
        assert!(a.doc.active_layer().unwrap().is_shape());
        assert!(a.doc.paths.is_empty(), "a shape layer is not a saved path");
    }

    #[test]
    fn a_pen_drag_curves_the_anchor() {
        let mut a = app(Tool::Pen);
        a.begin_drag(Tool::Pen, (10.0, 10.0));
        a.continue_drag((26.0, 10.0), egui::Modifiers::default());
        a.finish_drag(egui::Modifiers::default());
        assert!(!a.pen.anchors()[0].is_corner(), "dragging should curve it");
    }
    use super::*;
    use crate::app::App;
    use crate::theme::Theme;

    fn app(tool: Tool) -> App {
        let mut a = App::bare(
            sable_core::document::Document::new(64, 48, Some(Rgba::WHITE)).unwrap(),
            Theme::ProMedium,
        );
        a.tool = tool;
        a
    }

    /// Replays what the pointer handler does for a press-move-release.
    fn do_drag(a: &mut App, tool: Tool, path: &[(f32, f32)]) {
        let m = egui::Modifiers::default();
        a.begin_drag(tool, path[0]);
        for &p in &path[1..] {
            a.continue_drag(p, m);
        }
        a.finish_drag(m);
    }

    #[test]
    fn dragging_the_rectangular_marquee_makes_a_selection() {
        let mut a = app(Tool::RectSelect);
        do_drag(
            &mut a,
            Tool::RectSelect,
            &[(8.0, 6.0), (30.0, 20.0), (40.0, 30.0)],
        );
        let sel = a
            .doc
            .selection
            .as_ref()
            .expect("the drag should have selected something");
        let b = sel.bounds().expect("non-empty");
        assert_eq!((b.x, b.y, b.w, b.h), (8, 6, 32, 24));
    }

    #[test]
    fn dragging_the_elliptical_marquee_makes_a_round_selection() {
        let mut a = app(Tool::EllipseSelect);
        do_drag(&mut a, Tool::EllipseSelect, &[(10.0, 10.0), (40.0, 40.0)]);
        let sel = a.doc.selection.as_ref().expect("selection");
        assert_eq!(sel.get(25, 25), 255, "the centre is inside");
        assert_eq!(sel.get(11, 11), 0, "the corner is outside");
    }

    #[test]
    fn a_lasso_drag_closes_its_path() {
        let mut a = app(Tool::Lasso);
        do_drag(
            &mut a,
            Tool::Lasso,
            &[(10.0, 10.0), (40.0, 12.0), (38.0, 36.0), (12.0, 34.0)],
        );
        let sel = a.doc.selection.as_ref().expect("selection");
        assert_eq!(sel.get(25, 22), 255, "inside the loop");
        assert_eq!(sel.get(2, 2), 0, "outside the loop");
    }

    #[test]
    fn a_marquee_drag_that_barely_moves_is_treated_as_a_click() {
        let mut a = app(Tool::RectSelect);
        do_drag(&mut a, Tool::RectSelect, &[(10.0, 10.0), (10.2, 10.1)]);
        assert!(
            a.doc.selection.is_none(),
            "a stray click must not select a sliver"
        );
    }

    #[test]
    fn a_brush_drag_paints_and_records_one_history_step() {
        let mut a = app(Tool::Brush);
        a.opts.foreground = Rgba::BLACK;
        let steps = a.history.len();
        do_drag(
            &mut a,
            Tool::Brush,
            &[(10.0, 24.0), (30.0, 24.0), (50.0, 24.0)],
        );
        assert_eq!(
            a.history.len(),
            steps + 1,
            "a stroke is exactly one undo step"
        );
        assert!(
            a.doc.composite().unwrap().get(30, 24).r < 60,
            "paint landed"
        );
    }

    #[test]
    fn the_history_brush_paints_back_the_marked_state() {
        let mut a = app(Tool::HistoryBrush);
        a.run(Command::Fill {
            color: Rgba::rgb(10, 20, 200),
        });
        assert_eq!(a.doc.composite().unwrap().get(30, 24).b, 200);
        a.history_source = 0;
        let steps = a.history.len();
        do_drag(
            &mut a,
            Tool::HistoryBrush,
            &[(10.0, 24.0), (30.0, 24.0), (50.0, 24.0)],
        );
        assert_eq!(a.history.len(), steps + 1, "one undo step per stroke");
        let flat = a.doc.composite().unwrap();
        assert_eq!(flat.get(30, 24), Rgba::WHITE, "painted back to the start");
        assert_eq!(flat.get(30, 2).b, 200, "away from the stroke is untouched");
    }

    #[test]
    fn the_history_brush_refuses_a_state_without_that_layer() {
        let mut a = app(Tool::HistoryBrush);
        a.run(Command::AddLayer { name: None });
        a.history_source = 0; // before the layer existed
        let steps = a.history.len();
        do_drag(&mut a, Tool::HistoryBrush, &[(10.0, 24.0), (30.0, 24.0)]);
        assert_eq!(a.history.len(), steps, "nothing to paint back from");
        assert!(a.error_text.is_some(), "and the user is told why");
    }

    #[test]
    fn the_spot_healing_brush_fills_a_blemish_from_around_it() {
        let mut a = app(Tool::SpotHeal);
        for y in 22..27 {
            for x in 28..33 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        a.opts.brush.size = 14.0;
        let steps = a.history.len();
        do_drag(&mut a, Tool::SpotHeal, &[(29.0, 24.0), (31.0, 24.0)]);
        assert_eq!(a.history.len(), steps + 1);
        let healed = a.doc.composite().unwrap().get(30, 24);
        assert!(healed.r > 200, "the spot should be gone, got {healed:?}");
    }

    #[test]
    fn the_healing_brush_needs_a_source_then_paints_from_it() {
        let mut a = app(Tool::HealBrush);
        for y in 22..27 {
            for x in 28..33 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        a.opts.brush.size = 14.0;
        let steps = a.history.len();
        do_drag(&mut a, Tool::HealBrush, &[(29.0, 24.0), (31.0, 24.0)]);
        assert_eq!(a.history.len(), steps, "no source set yet");
        assert!(a.error_text.is_some(), "and the user is told why");

        let alt = egui::Modifiers {
            alt: true,
            ..Default::default()
        };
        a.canvas_click(Tool::HealBrush, (8.0, 8.0), alt);
        assert_eq!(a.heal_source, Some((8.0, 8.0)));
        do_drag(&mut a, Tool::HealBrush, &[(29.0, 24.0), (31.0, 24.0)]);
        assert_eq!(a.history.len(), steps + 1);
        let healed = a.doc.composite().unwrap().get(30, 24);
        assert!(healed.r > 200, "the spot should be gone, got {healed:?}");
    }

    #[test]
    fn the_patch_tool_fills_the_selection_from_where_it_is_dragged() {
        let mut a = app(Tool::Patch);
        for y in 20..28 {
            for x in 28..36 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        a.run(Command::SelectRect {
            rect: rect_from((26.0, 18.0), (38.0, 30.0)),
            mode: sable_core::selection::SelectionOp::Replace,
        });
        let steps = a.history.len();
        do_drag(&mut a, Tool::Patch, &[(32.0, 24.0), (14.0, 12.0)]);
        assert_eq!(a.history.len(), steps + 1, "one undo step");
        let healed = a.doc.composite().unwrap().get(31, 23);
        assert!(
            healed.r > 200,
            "the blemish should be patched, got {healed:?}"
        );
    }

    #[test]
    fn the_patch_tool_does_nothing_without_a_selection() {
        let mut a = app(Tool::Patch);
        let steps = a.history.len();
        do_drag(&mut a, Tool::Patch, &[(32.0, 24.0), (14.0, 12.0)]);
        assert_eq!(a.history.len(), steps);
        assert!(a.error_text.is_some());
    }

    #[test]
    fn content_aware_move_carries_the_selection_and_fills_behind_it() {
        let mut a = app(Tool::ContentMove);
        for y in 20..28 {
            for x in 10..18 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        a.run(Command::SelectRect {
            rect: rect_from((10.0, 20.0), (18.0, 28.0)),
            mode: sable_core::selection::SelectionOp::Replace,
        });
        let steps = a.history.len();
        do_drag(&mut a, Tool::ContentMove, &[(14.0, 24.0), (44.0, 24.0)]);
        assert_eq!(a.history.len(), steps + 1);
        let c = a.doc.composite().unwrap();
        assert!(c.get(44, 24).r < 60, "the square arrives");
        assert!(c.get(14, 24).r > 200, "and its old place is filled in");
        let b = a.doc.selection.as_ref().unwrap().bounds().unwrap();
        assert_eq!(b.x, 40, "the selection travels with it");
    }

    #[test]
    fn the_freeze_brush_paints_a_mask_and_leaves_the_pixels_alone() {
        let mut a = app(Tool::Liquify);
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Freeze;
        a.opts.liquify_size = 12.0;
        let before = a.doc.layers[0].pixels.clone();
        let steps = a.history.len();
        do_drag(&mut a, Tool::Liquify, &[(20.0, 24.0), (30.0, 24.0)]);
        assert_eq!(a.history.len(), steps, "a mask is not an edit");
        assert_eq!(a.doc.layers[0].pixels, before);
        let w = a.doc.width as usize;
        assert!(a.freeze_mask[24 * w + 25] > 200, "the stroke is frozen");
        assert_eq!(a.freeze_mask[5 * w + 5], 0, "far away is not");
    }

    #[test]
    fn the_thaw_brush_lifts_the_mask_and_clear_removes_it() {
        let mut a = app(Tool::Liquify);
        a.opts.liquify_size = 12.0;
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Freeze;
        do_drag(&mut a, Tool::Liquify, &[(20.0, 24.0), (30.0, 24.0)]);
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Thaw;
        do_drag(&mut a, Tool::Liquify, &[(20.0, 24.0), (30.0, 24.0)]);
        let w = a.doc.width as usize;
        assert_eq!(a.freeze_mask[24 * w + 25], 0, "thawed");
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Freeze;
        do_drag(&mut a, Tool::Liquify, &[(20.0, 24.0), (30.0, 24.0)]);
        a.clear_freeze();
        assert!(a.freeze_mask.iter().all(|v| *v == 0));
    }

    #[test]
    fn frozen_pixels_stay_put_when_liquify_pushes_over_them() {
        let mut a = app(Tool::Liquify);
        for y in 0..48 {
            a.doc.layers[0].pixels.set(20, y, Rgba::BLACK);
        }
        a.opts.liquify_size = 24.0;
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Freeze;
        do_drag(&mut a, Tool::Liquify, &[(20.0, 4.0), (20.0, 44.0)]);
        a.opts.liquify_freeze = crate::tools::FreezeBrush::Off;
        do_drag(&mut a, Tool::Liquify, &[(10.0, 24.0), (30.0, 24.0)]);
        let c = a.doc.composite().unwrap();
        assert!(c.get(20, 24).r < 60, "the frozen line did not move");
    }

    fn paint_patch(a: &mut App, color: Rgba) {
        for y in 20..28 {
            for x in 28..36 {
                a.doc.layers[0].pixels.set(x, y, color);
            }
        }
    }

    #[test]
    fn the_red_eye_tool_darkens_a_red_pupil_in_one_undo_step() {
        let mut a = app(Tool::RedEye);
        a.doc.layers[0].pixels.set(32, 24, Rgba::rgb(230, 30, 30));
        a.opts.brush.size = 12.0;
        let steps = a.history.len();
        a.canvas_click(Tool::RedEye, (32.5, 24.5), egui::Modifiers::default());
        assert_eq!(a.history.len(), steps + 1);
        assert!(a.doc.composite().unwrap().get(32, 24).r < 150);
    }

    #[test]
    fn the_magic_eraser_clears_what_you_click() {
        let mut a = app(Tool::MagicEraser);
        paint_patch(&mut a, Rgba::BLACK);
        let steps = a.history.len();
        a.canvas_click(Tool::MagicEraser, (30.5, 22.5), egui::Modifiers::default());
        assert_eq!(a.history.len(), steps + 1);
        assert_eq!(a.doc.layers[0].pixels.get(30, 22).a, 0, "the black is gone");
        assert_eq!(
            a.doc.layers[0].pixels.get(2, 2).a,
            255,
            "the white is not the clicked colour"
        );
    }

    #[test]
    fn the_background_eraser_removes_the_colour_it_started_on() {
        let mut a = app(Tool::BackgroundEraser);
        paint_patch(&mut a, Rgba::BLACK);
        a.opts.brush.size = 10.0;
        let steps = a.history.len();
        do_drag(
            &mut a,
            Tool::BackgroundEraser,
            &[(30.0, 24.0), (34.0, 24.0)],
        );
        assert_eq!(a.history.len(), steps + 1);
        assert_eq!(a.doc.layers[0].pixels.get(32, 24).a, 0);
    }

    #[test]
    fn the_pattern_stamp_needs_a_pattern_and_then_paints_it() {
        let mut a = app(Tool::PatternStamp);
        a.opts.brush.size = 12.0;
        let steps = a.history.len();
        do_drag(&mut a, Tool::PatternStamp, &[(10.0, 10.0), (20.0, 10.0)]);
        assert_eq!(a.history.len(), steps, "no pattern yet");
        assert!(a.error_text.is_some());
        // Define one from a selection of the layer.
        paint_patch(&mut a, Rgba::rgb(200, 0, 0));
        assert!(a.define_pattern().is_err(), "needs a selection");
        a.run(Command::SelectRect {
            rect: rect_from((28.0, 20.0), (36.0, 28.0)),
            mode: sable_core::selection::SelectionOp::Replace,
        });
        a.define_pattern().unwrap();
        a.run(Command::Deselect);
        let steps = a.history.len();
        do_drag(&mut a, Tool::PatternStamp, &[(10.0, 10.0), (20.0, 10.0)]);
        assert_eq!(a.history.len(), steps + 1);
        assert_eq!(a.doc.composite().unwrap().get(15, 10), Rgba::rgb(200, 0, 0));
    }

    #[test]
    fn the_mixer_brush_is_one_undo_step() {
        let mut a = app(Tool::MixerBrush);
        a.opts.foreground = Rgba::rgb(0, 0, 200);
        a.opts.brush.size = 8.0;
        let steps = a.history.len();
        do_drag(&mut a, Tool::MixerBrush, &[(8.0, 10.0), (30.0, 10.0)]);
        assert_eq!(a.history.len(), steps + 1);
        assert!(
            a.doc.composite().unwrap().get(18, 10).b > a.doc.composite().unwrap().get(18, 10).r
        );
    }

    #[test]
    fn the_art_history_brush_repaints_from_the_marked_state() {
        let mut a = app(Tool::ArtHistoryBrush);
        a.opts.brush.size = 16.0;
        paint_patch(&mut a, Rgba::rgb(10, 10, 200));
        a.run(Command::Fill { color: Rgba::WHITE }); // wipe it: history state 0 has no patch, so mark the painted one
        let steps = a.history.len();
        a.history_source = 0;
        do_drag(&mut a, Tool::ArtHistoryBrush, &[(12.0, 12.0), (30.0, 12.0)]);
        assert_eq!(a.history.len(), steps + 1);
    }

    fn red_dot(a: &mut App, cx: i64, cy: i64) {
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                a.doc.layers[0].pixels.set(x, y, Rgba::rgb(255, 0, 0));
            }
        }
    }

    fn red_centre(a: &App) -> (f32, f32) {
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        let l = &a.doc.layers[0].pixels;
        for y in 0..a.doc.height as i64 {
            for x in 0..a.doc.width as i64 {
                let p = l.get(x, y);
                if p.a > 128 && p.r > 200 && p.g < 80 {
                    sx += x as f32;
                    sy += y as f32;
                    n += 1.0;
                }
            }
        }
        assert!(n > 0.0, "the red dot vanished");
        (sx / n, sy / n)
    }

    #[test]
    fn perspective_crop_starts_with_a_box_and_crops_to_the_dragged_corners() {
        let mut a = app(Tool::Move);
        a.select_tool(Tool::PerspectiveCrop);
        let s = a
            .point_session
            .as_ref()
            .expect("a session opens with the tool");
        assert_eq!(s.points.len(), 4);
        let steps = a.history.len();
        // Grab the top-left corner and pull it in.
        let tl = a.point_session.as_ref().unwrap().points[0];
        do_drag(
            &mut a,
            Tool::PerspectiveCrop,
            &[tl, (tl.0 + 6.0, tl.1 + 4.0)],
        );
        a.confirm_point_session();
        assert_eq!(a.history.len(), steps + 1, "one undo step");
        assert!(
            a.doc.width < 64 && a.doc.width > 20,
            "cropped: {}",
            a.doc.width
        );
        assert!(a.point_session.is_none());
    }

    #[test]
    fn the_warp_tool_drags_nodes_previews_and_cancels_cleanly() {
        let mut a = app(Tool::Move);
        red_dot(&mut a, 32, 24);
        a.select_tool(Tool::Warp);
        assert_eq!(a.point_session.as_ref().unwrap().points.len(), 16);
        // Pick the node nearest the dot and push it right.
        let nodes = a.point_session.as_ref().unwrap().points.clone();
        let near = nodes
            .iter()
            .copied()
            .min_by(|p, q| {
                let d = |n: &(f32, f32)| (n.0 - 32.0).hypot(n.1 - 24.0);
                d(p).total_cmp(&d(q))
            })
            .unwrap();
        let before = red_centre(&a);
        do_drag(&mut a, Tool::Warp, &[near, (near.0 + 8.0, near.1)]);
        assert!(
            red_centre(&a).0 > before.0 + 1.0,
            "the preview moved the picture"
        );
        a.cancel_point_session();
        assert_eq!(red_centre(&a), before, "cancel puts every pixel back");
        assert!(a.point_session.is_none());
    }

    #[test]
    fn confirming_a_warp_is_one_undo_step() {
        // The dot is part of the document the app opens with, so undo has a
        // state that includes it to return to.
        let mut d = sable_core::document::Document::new(64, 48, Some(Rgba::WHITE)).unwrap();
        for y in 23..=25 {
            for x in 31..=33 {
                d.layers[0].pixels.set(x, y, Rgba::rgb(255, 0, 0));
            }
        }
        let mut a = App::bare(d, Theme::ProMedium);
        a.select_tool(Tool::Warp);
        let nodes = a.point_session.as_ref().unwrap().points.clone();
        let n = nodes[5];
        do_drag(&mut a, Tool::Warp, &[n, (n.0 + 5.0, n.1 + 3.0)]);
        let steps = a.history.len();
        a.confirm_point_session();
        assert_eq!(a.history.len(), steps + 1);
        a.undo();
        assert_eq!(red_centre(&a), (32.0, 24.0));
    }

    #[test]
    fn puppet_warp_clicks_pin_and_drags_move_them() {
        let mut a = app(Tool::Move);
        red_dot(&mut a, 20, 24);
        a.select_tool(Tool::PuppetWarp);
        assert!(a.point_session.as_ref().unwrap().points.is_empty());
        a.canvas_click(Tool::PuppetWarp, (20.0, 24.0), egui::Modifiers::default());
        a.canvas_click(Tool::PuppetWarp, (58.0, 24.0), egui::Modifiers::default());
        assert_eq!(a.point_session.as_ref().unwrap().points.len(), 2);
        do_drag(&mut a, Tool::PuppetWarp, &[(20.0, 24.0), (30.0, 24.0)]);
        let c = red_centre(&a);
        assert!((c.0 - 30.0).abs() < 3.0, "the dot followed its pin: {c:?}");
        let steps = a.history.len();
        a.confirm_point_session();
        assert_eq!(a.history.len(), steps + 1);
    }

    #[test]
    fn puppet_warp_with_no_pins_says_so_and_changes_nothing() {
        let mut a = app(Tool::Move);
        a.select_tool(Tool::PuppetWarp);
        let steps = a.history.len();
        a.confirm_point_session();
        assert_eq!(a.history.len(), steps);
    }

    #[test]
    fn perspective_warp_pinches_the_picture_when_a_corner_moves() {
        let mut a = app(Tool::Move);
        a.select_tool(Tool::PerspectiveWarp);
        let tl = a.point_session.as_ref().unwrap().points[0];
        do_drag(&mut a, Tool::PerspectiveWarp, &[tl, (tl.0 + 20.0, tl.1)]);
        let steps = a.history.len();
        a.confirm_point_session();
        assert_eq!(a.history.len(), steps + 1);
        assert_eq!(
            a.doc.layers[0].pixels.get(2, 1).a,
            0,
            "the pinched corner is empty"
        );
    }

    #[test]
    fn leaving_a_warp_tool_cancels_what_it_had_in_progress() {
        let mut a = app(Tool::Move);
        red_dot(&mut a, 32, 24);
        a.select_tool(Tool::Warp);
        let n = a.point_session.as_ref().unwrap().points[5];
        do_drag(&mut a, Tool::Warp, &[n, (n.0 + 9.0, n.1)]);
        a.select_tool(Tool::Brush);
        assert!(a.point_session.is_none());
        assert_eq!(red_centre(&a), (32.0, 24.0));
    }

    #[test]
    fn the_magnetic_lasso_collects_anchors_and_closes_into_a_selection() {
        let mut a = app(Tool::Move);
        for y in 10..38 {
            for x in 16..48 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        a.select_tool(Tool::MagneticLasso);
        let m = egui::Modifiers::default();
        for p in [(16.5, 10.5), (47.5, 10.5), (47.5, 37.5), (16.5, 37.5)] {
            a.canvas_click(Tool::MagneticLasso, p, m);
        }
        assert_eq!(a.magnetic.as_ref().unwrap().anchors.len(), 4);
        let steps = a.history.len();
        a.magnetic_finish(true);
        assert!(a.magnetic.is_none());
        assert_eq!(a.history.len(), steps + 1);
        let sel = a.doc.selection.as_ref().expect("a selection");
        assert_eq!(sel.get(32, 24), 255);
        assert_eq!(sel.get(2, 2), 0);
    }

    #[test]
    fn a_magnetic_lasso_with_one_anchor_does_not_select() {
        let mut a = app(Tool::Move);
        a.select_tool(Tool::MagneticLasso);
        a.canvas_click(
            Tool::MagneticLasso,
            (10.0, 10.0),
            egui::Modifiers::default(),
        );
        a.magnetic_finish(true);
        assert!(a.doc.selection.is_none());
        assert!(a.magnetic.is_none());
    }

    #[test]
    fn a_liquify_drag_pushes_pixels_and_is_one_undo_step() {
        let mut a = app(Tool::Liquify);
        for y in 0..48 {
            a.doc.layers[0].pixels.set(20, y, Rgba::BLACK);
        }
        a.opts.liquify_size = 24.0;
        let before = a.doc.composite().unwrap();
        let steps = a.history.len();
        do_drag(
            &mut a,
            Tool::Liquify,
            &[(14.0, 24.0), (26.0, 24.0), (38.0, 24.0)],
        );
        assert_eq!(a.history.len(), steps + 1);
        let after = a.doc.composite().unwrap();
        assert_ne!(before.data(), after.data(), "the picture moved");
        assert_eq!(
            after.get(20, 24),
            Rgba::WHITE,
            "the line was dragged away from x=20"
        );
        assert!(
            (21..40).any(|x| after.get(x, 24).r < 200),
            "and it now sits further right"
        );
        assert_eq!(
            after.get(20, 2),
            Rgba::BLACK,
            "rows outside the brush stay put"
        );
    }

    #[test]
    fn a_liquify_click_with_bloat_swells_the_spot() {
        let mut a = app(Tool::Liquify);
        a.opts.liquify_mode = sable_core::liquify::Mode::Bloat;
        a.opts.liquify_size = 30.0;
        for y in 22..27 {
            for x in 30..35 {
                a.doc.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        let ink = |a: &App| {
            a.doc
                .composite()
                .unwrap()
                .data()
                .chunks_exact(4)
                .filter(|p| p[0] < 128)
                .count()
        };
        let before = ink(&a);
        a.canvas_click(Tool::Liquify, (32.0, 24.0), egui::Modifiers::default());
        assert!(ink(&a) > before, "bloat grows the dark patch");
        assert_eq!(a.history.undo_label(), Some("Liquify"));
    }

    #[test]
    fn a_marquee_edge_snaps_to_a_nearby_guide() {
        let mut a = app(Tool::RectSelect);
        a.run(Command::AddGuide {
            vertical: true,
            position: 20.0,
        });
        a.view.zoom = 1.0;
        do_drag(&mut a, Tool::RectSelect, &[(18.0, 5.0), (40.0, 30.0)]);
        let b = a.doc.selection.as_ref().unwrap().bounds().unwrap();
        assert_eq!(b.x, 20, "the left edge jumped onto the guide");
        assert_eq!(b.y, 5, "the other axis has no guide near it");
    }

    #[test]
    fn snapping_can_be_switched_off_and_follows_visibility() {
        for (snap, shown) in [(false, true), (true, false)] {
            let mut a = app(Tool::RectSelect);
            a.run(Command::AddGuide {
                vertical: true,
                position: 20.0,
            });
            a.view.zoom = 1.0;
            a.snap_to_guides = snap;
            a.show_guides = shown;
            do_drag(&mut a, Tool::RectSelect, &[(18.0, 5.0), (40.0, 30.0)]);
            let b = a.doc.selection.as_ref().unwrap().bounds().unwrap();
            assert_eq!(b.x, 18, "snap={snap} shown={shown} must not snap");
        }
    }

    #[test]
    fn snapping_reach_shrinks_as_you_zoom_in() {
        let mut a = app(Tool::RectSelect);
        a.run(Command::AddGuide {
            vertical: true,
            position: 20.0,
        });
        a.view.zoom = 16.0; // 6 screen px is well under one document pixel
        do_drag(&mut a, Tool::RectSelect, &[(18.0, 5.0), (40.0, 30.0)]);
        assert_eq!(
            a.doc.selection.as_ref().unwrap().bounds().unwrap().x,
            18,
            "two document pixels is far away when zoomed in"
        );
    }

    #[test]
    fn a_crop_drag_sets_the_box_without_cropping_yet() {
        let mut a = app(Tool::Crop);
        do_drag(&mut a, Tool::Crop, &[(8.0, 8.0), (40.0, 32.0)]);
        assert_eq!(a.crop, Some(sable_core::selection::Rect::new(8, 8, 32, 24)));
        assert_eq!(
            (a.doc.width, a.doc.height),
            (64, 48),
            "nothing is cropped until confirmed"
        );
        a.confirm_crop();
        assert_eq!((a.doc.width, a.doc.height), (32, 24));
    }

    #[test]
    fn a_shape_drag_draws_on_the_canvas() {
        let mut a = app(Tool::Shape);
        a.opts.foreground = Rgba::BLACK;
        do_drag(&mut a, Tool::Shape, &[(10.0, 10.0), (50.0, 38.0)]);
        assert_eq!(a.doc.composite().unwrap().get(30, 24), Rgba::BLACK);
        assert_eq!(a.doc.composite().unwrap().get(2, 2), Rgba::WHITE);
    }

    #[test]
    fn a_move_drag_shifts_the_layer() {
        let mut a = app(Tool::Move);
        a.doc.layers[0].pixels.set(4, 4, Rgba::BLACK);
        do_drag(&mut a, Tool::Move, &[(0.0, 0.0), (6.0, 3.0)]);
        assert_eq!(a.doc.composite().unwrap().get(10, 7), Rgba::BLACK);
    }

    #[test]
    fn switching_tools_mid_drag_does_not_change_what_the_drag_does() {
        // The drag remembers the tool it began with.
        let mut a = app(Tool::RectSelect);
        let m = egui::Modifiers::default();
        a.begin_drag(Tool::RectSelect, (8.0, 8.0));
        a.tool = Tool::Brush; // as a stray key press would
        a.continue_drag((40.0, 32.0), m);
        a.finish_drag(m);
        assert!(
            a.doc.selection.is_some(),
            "the drag should still have selected"
        );
        assert_eq!(
            a.doc.composite().unwrap().get(20, 20),
            Rgba::WHITE,
            "nothing was painted"
        );
    }

    fn viewport() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))
    }

    #[test]
    fn screen_and_document_coordinates_round_trip() {
        let v = View {
            zoom: 2.5,
            center: Vec2::new(120.0, 80.0),
        };
        let p = Pos2::new(333.0, 210.0);
        let back = v.doc_to_screen(viewport(), v.screen_to_doc(viewport(), p));
        assert!(
            (back.x - p.x).abs() < 0.01 && (back.y - p.y).abs() < 0.01,
            "got {back:?}"
        );
    }

    #[test]
    fn zooming_keeps_the_pixel_under_the_cursor() {
        let mut v = View {
            zoom: 1.0,
            center: Vec2::new(200.0, 150.0),
        };
        let anchor = Pos2::new(610.0, 120.0);
        let before = v.screen_to_doc(viewport(), anchor);
        v.zoom_to(viewport(), 4.0, anchor);
        let after = v.screen_to_doc(viewport(), anchor);
        assert!((before - after).length() < 0.01, "{before:?} vs {after:?}");
    }

    #[test]
    fn zoom_is_clamped_to_the_usable_range() {
        let mut v = View::default();
        v.zoom_to(viewport(), 9999.0, Pos2::ZERO);
        assert_eq!(v.zoom, MAX_ZOOM);
        v.zoom_to(viewport(), 0.0, Pos2::ZERO);
        assert_eq!(v.zoom, MIN_ZOOM);
    }

    #[test]
    fn fit_never_enlarges_past_one_to_one() {
        let mut v = View::default();
        v.fit(viewport(), 10, 10);
        assert_eq!(v.zoom, 1.0, "a tiny image should not be blown up by Fit");
        v.fit(viewport(), 8000, 6000);
        assert!(v.zoom < 0.2, "a huge image should be scaled down");
        assert_eq!(v.center, Vec2::new(4000.0, 3000.0));
    }

    #[test]
    fn image_rect_matches_the_zoom() {
        let v = View {
            zoom: 3.0,
            center: Vec2::new(50.0, 50.0),
        };
        let r = v.image_rect(viewport(), 100, 40);
        assert!((r.width() - 300.0).abs() < 0.01);
        assert!((r.height() - 120.0).abs() < 0.01);
    }

    #[test]
    fn shift_constrains_a_drag_to_a_square_in_the_drag_direction() {
        assert_eq!(constrain((10.0, 10.0), (40.0, 20.0), true), (40.0, 40.0));
        assert_eq!(constrain((10.0, 10.0), (-10.0, 5.0), true), (-10.0, -10.0));
        assert_eq!(constrain((10.0, 10.0), (40.0, 20.0), false), (40.0, 20.0));
    }

    #[test]
    fn rect_from_handles_any_drag_direction() {
        let a = rect_from((30.0, 40.0), (10.0, 10.0));
        assert_eq!((a.x, a.y, a.w, a.h), (10, 10, 20, 30));
    }

    #[test]
    fn selection_outline_traces_a_rectangle() {
        let m = Mask::rect(10, 10, sable_core::selection::Rect::new(2, 2, 4, 4)).unwrap();
        let segs = selection_outline(&m, 10_000).expect("simple shape fits under the cap");
        // A 4x4 square has a 16-segment perimeter.
        assert_eq!(segs.len(), 16);
    }

    #[test]
    fn selection_outline_gives_up_past_the_cap() {
        let mut m = Mask::new(64, 64, 0).unwrap();
        // A checkerboard: every pixel is its own island, the worst case.
        for y in 0..64i64 {
            for x in 0..64i64 {
                if (x + y) % 2 == 0 {
                    m.set(x, y, 255);
                }
            }
        }
        assert!(
            selection_outline(&m, 500).is_none(),
            "the cap must stop runaway outlines"
        );
    }

    fn session(t: sable_core::transform::Transform) -> crate::app::TransformSession {
        crate::app::TransformSession {
            transform: t,
            before: Pixmap::new(4, 4).unwrap(),
            bounds: sable_core::selection::Rect::new(10, 10, 20, 20),
            grab: None,
            grab_start: (0.0, 0.0),
            grab_transform: t,
        }
    }

    #[test]
    fn transform_handles_bracket_the_box() {
        let s = session(sable_core::transform::Transform::default());
        let h = transform_handles(&s);
        assert_eq!(h[0], (10.0, 10.0), "top-left corner");
        assert_eq!(h[4], (30.0, 30.0), "bottom-right corner");
        assert_eq!(h[1], (20.0, 10.0), "top edge midpoint");
        assert_eq!(h[7], (10.0, 20.0), "left edge midpoint");
    }

    #[test]
    fn a_press_on_a_handle_grabs_it() {
        let s = session(sable_core::transform::Transform::default());
        assert_eq!(transform_grab(&s, (10.0, 10.0), 1.0), Grab::Handle(0));
        assert_eq!(transform_grab(&s, (30.0, 30.0), 1.0), Grab::Handle(4));
    }

    #[test]
    fn a_press_inside_moves_and_outside_rotates() {
        let s = session(sable_core::transform::Transform::default());
        assert_eq!(transform_grab(&s, (20.0, 20.0), 1.0), Grab::Body);
        assert_eq!(transform_grab(&s, (200.0, 200.0), 1.0), Grab::Rotate);
    }

    #[test]
    fn handles_stay_grabbable_when_zoomed_out() {
        // A big box, so the hit radius is not capped by the box size.
        let mut s = session(sable_core::transform::Transform::default());
        s.bounds = sable_core::selection::Rect::new(0, 0, 400, 400);
        // At 10% zoom, 10 screen pixels is 100 document pixels of slack.
        assert_eq!(transform_grab(&s, (60.0, 60.0), 0.1), Grab::Handle(0));
        // At 1:1 the same point is well inside the box instead.
        assert_eq!(transform_grab(&s, (60.0, 60.0), 1.0), Grab::Body);
    }

    #[test]
    fn handles_never_swallow_the_middle_of_a_small_box() {
        // A 20px box at 10% zoom would give a 100px hit radius uncapped,
        // leaving nowhere to grab the box itself.
        let s = session(sable_core::transform::Transform::default());
        assert_eq!(transform_grab(&s, (20.0, 20.0), 0.1), Grab::Body);
    }

    #[test]
    fn the_nearest_handle_wins_when_two_are_close() {
        let s = session(sable_core::transform::Transform::default());
        // Just inside the bottom-right corner: handle 4, not its neighbours.
        assert_eq!(transform_grab(&s, (29.0, 29.0), 1.0), Grab::Handle(4));
        assert_eq!(transform_grab(&s, (20.5, 10.2), 1.0), Grab::Handle(1));
    }

    #[test]
    fn dragging_the_body_translates() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Body);
        s.grab_start = (20.0, 20.0);
        s.grab_transform = s.transform;
        apply_transform_drag(&mut s, (26.0, 23.0), false);
        assert_eq!(s.transform.translate, (6.0, 3.0));
        assert_eq!(s.transform.scale, (1.0, 1.0), "moving must not scale");
    }

    #[test]
    fn dragging_a_corner_scales_both_axes() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Handle(4));
        s.grab_start = (30.0, 30.0);
        s.grab_transform = s.transform;
        // Twice as far from the pivot in both directions.
        apply_transform_drag(&mut s, (40.0, 40.0), false);
        assert!(
            (s.transform.scale.0 - 2.0).abs() < 0.01,
            "got {:?}",
            s.transform.scale
        );
        assert!((s.transform.scale.1 - 2.0).abs() < 0.01);
    }

    #[test]
    fn dragging_an_edge_handle_scales_one_axis() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Handle(1)); // top edge midpoint
        s.grab_start = (20.0, 10.0);
        s.grab_transform = s.transform;
        apply_transform_drag(&mut s, (20.0, 0.0), false);
        assert!((s.transform.scale.1 - 2.0).abs() < 0.01, "y should scale");
        assert!((s.transform.scale.0 - 1.0).abs() < 0.01, "x should not");
    }

    #[test]
    fn shift_keeps_the_proportions_while_scaling() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Handle(4));
        s.grab_start = (30.0, 30.0);
        s.grab_transform = s.transform;
        apply_transform_drag(&mut s, (50.0, 32.0), true);
        assert!(
            (s.transform.scale.0 - s.transform.scale.1).abs() < 0.001,
            "got {:?}",
            s.transform.scale
        );
    }

    #[test]
    fn scaling_never_reaches_a_zero_that_cannot_be_undone() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Handle(4));
        s.grab_start = (30.0, 30.0);
        s.grab_transform = s.transform;
        apply_transform_drag(&mut s, (20.0, 20.0), false);
        assert!(
            s.transform.matrix().inverse().is_some(),
            "the transform must stay invertible"
        );
    }

    #[test]
    fn rotating_outside_the_box_turns_it_and_shift_snaps() {
        let mut s = session(sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        });
        s.grab = Some(Grab::Rotate);
        s.grab_start = (40.0, 20.0); // due east of the pivot
        s.grab_transform = s.transform;
        apply_transform_drag(&mut s, (20.0, 40.0), false); // due south
        assert!(
            (s.transform.rotation - 90.0).abs() < 0.01,
            "got {}",
            s.transform.rotation
        );

        s.grab_transform = sable_core::transform::Transform {
            pivot: (20.0, 20.0),
            ..Default::default()
        };
        apply_transform_drag(&mut s, (20.0, 39.0), true);
        assert_eq!(
            s.transform.rotation % 15.0,
            0.0,
            "shift should snap to 15 degrees"
        );
    }

    #[test]
    fn texture_sampling_switches_to_nearest_when_zoomed_in() {
        assert_eq!(texture_options(1.0), TextureOptions::LINEAR);
        assert_eq!(texture_options(4.0), TextureOptions::NEAREST);
    }
}
