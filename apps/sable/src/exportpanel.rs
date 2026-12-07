//! The Comps and Export panels, and the outlines of artboards and slices.

use crate::app::{App, RenameTarget};
use crate::canvas::View;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use sable_core::command::Command;
use sable_core::regions::{Region, RegionHandle, RegionKind};

const ARTBOARD: Color32 = Color32::from_rgb(0x5c, 0xc8, 0xff);
const SLICE: Color32 = Color32::from_rgb(0xff, 0xb4, 0x4a);

/// The region a new artboard or slice should cover: the selection's box, or
/// the whole canvas when nothing is selected.
pub fn region_for(app: &App, name: &str) -> Region {
    let r = app
        .doc
        .selection
        .as_ref()
        .and_then(|m| m.bounds())
        .unwrap_or_else(|| app.doc.bounds());
    Region {
        name: name.to_string(),
        x: r.x as i32,
        y: r.y as i32,
        width: r.w,
        height: r.h,
        background: None,
    }
}

/// A name that turns into a text box on double-click. Returns the new name
/// when the person confirms one with Enter or by clicking away.
fn name_cell(
    ui: &mut egui::Ui,
    renaming: &mut Option<(RenameTarget, String)>,
    target: RenameTarget,
    shown: &str,
) -> Option<String> {
    if let Some((t, text)) = renaming {
        if *t == target {
            let resp = ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
            resp.request_focus();
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if esc {
                *renaming = None;
            } else if enter || resp.lost_focus() {
                let done = text.clone();
                *renaming = None;
                return Some(done);
            }
            return None;
        }
    }
    let resp = ui
        .add(egui::Label::new(shown).sense(egui::Sense::click()))
        .on_hover_text("Double-click to rename");
    if resp.double_clicked() {
        *renaming = Some((target, shown.to_string()));
    }
    None
}

fn swatch(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 2.0, color);
}

impl App {
    pub fn comps_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.comp_name)
                    .hint_text("Comp name")
                    .desired_width(120.0),
            );
            if ui
                .button("New comp")
                .on_hover_text("Save which layers are visible, their opacity, blend and effects")
                .clicked()
            {
                let name = if self.comp_name.trim().is_empty() {
                    format!("Comp {}", self.doc.comps.len() + 1)
                } else {
                    std::mem::take(&mut self.comp_name)
                };
                self.run(Command::AddComp { name });
            }
        });
        ui.add_space(4.0);
        if self.doc.comps.is_empty() {
            ui.label(
                RichText::new("Arrange your layers, then save the arrangement as a comp.")
                    .weak()
                    .small(),
            );
        }
        let mut rename: Option<Command> = None;
        let mut apply = None;
        let mut update = None;
        let mut delete = None;
        egui::ScrollArea::vertical()
            .id_salt("comps")
            .show(ui, |ui| {
                for (i, c) in self.doc.comps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("Apply")
                            .on_hover_text("Apply this comp")
                            .clicked()
                        {
                            apply = Some(i);
                        }
                        if let Some(name) =
                            name_cell(ui, &mut self.renaming, RenameTarget::Comp(i), &c.name)
                        {
                            rename = Some(Command::RenameComp { index: i, name });
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text("Delete").clicked() {
                                delete = Some(i);
                            }
                            if ui
                                .small_button("Update")
                                .on_hover_text("Update with the current layers")
                                .clicked()
                            {
                                update = Some(i);
                            }
                        });
                    });
                }
            });
        if let Some(cmd) = rename {
            self.run(cmd);
        }
        if let Some(index) = apply {
            self.run(Command::ApplyComp { index });
        }
        if let Some(index) = update {
            self.run(Command::UpdateComp { index });
        }
        if let Some(index) = delete {
            self.run(Command::DeleteComp { index });
        }
    }

    pub fn export_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.region_name)
                    .hint_text("Name")
                    .desired_width(110.0),
            );
            let what = if self.doc.selection.is_some() {
                "selection"
            } else {
                "canvas"
            };
            if ui
                .button("+ Artboard")
                .on_hover_text(format!("Add an artboard around the {what}"))
                .clicked()
            {
                let name = self.next_region_name("Artboard");
                self.run(Command::AddArtboard {
                    region: region_for(self, &name),
                });
            }
            if ui
                .button("+ Slice")
                .on_hover_text(format!("Add a slice around the {what}"))
                .clicked()
            {
                let name = self.next_region_name("Slice");
                self.run(Command::AddSlice {
                    region: region_for(self, &name),
                });
            }
        });
        ui.checkbox(&mut self.show_regions, "Show outlines on the canvas");
        ui.add_space(4.0);
        let mut rename_region: Option<Command> = None;
        let mut toggle: Option<(RegionKind, usize)> = None;
        let mut remove_art = None;
        let mut remove_slice = None;
        egui::ScrollArea::vertical()
            .id_salt("regions")
            .max_height(150.0)
            .show(ui, |ui| {
                for (i, r) in self.doc.artboards.iter().enumerate() {
                    ui.horizontal(|ui| {
                        swatch(ui, ARTBOARD);
                        if let Some(name) = name_cell(
                            ui,
                            &mut self.renaming,
                            RenameTarget::Region(RegionKind::Artboard, i),
                            &r.name,
                        ) {
                            rename_region = Some(Command::RenameRegion {
                                kind: RegionKind::Artboard,
                                index: i,
                                name,
                            });
                        }
                        ui.label(format!("{}×{}", r.width, r.height));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                remove_art = Some(i);
                            }
                            let on = self.edit_region == Some((RegionKind::Artboard, i));
                            if ui
                                .selectable_label(on, "Edit")
                                .on_hover_text(
                                    "Drag the handles on the canvas to move or resize it",
                                )
                                .clicked()
                            {
                                toggle = Some((RegionKind::Artboard, i));
                            }
                        });
                    });
                }
                for (i, r) in self.doc.slices.iter().enumerate() {
                    ui.horizontal(|ui| {
                        swatch(ui, SLICE);
                        if let Some(name) = name_cell(
                            ui,
                            &mut self.renaming,
                            RenameTarget::Region(RegionKind::Slice, i),
                            &r.name,
                        ) {
                            rename_region = Some(Command::RenameRegion {
                                kind: RegionKind::Slice,
                                index: i,
                                name,
                            });
                        }
                        ui.label(format!("{}×{}", r.width, r.height));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                remove_slice = Some(i);
                            }
                            let on = self.edit_region == Some((RegionKind::Slice, i));
                            if ui
                                .selectable_label(on, "Edit")
                                .on_hover_text(
                                    "Drag the handles on the canvas to move or resize it",
                                )
                                .clicked()
                            {
                                toggle = Some((RegionKind::Slice, i));
                            }
                        });
                    });
                }
                if self.doc.artboards.is_empty() && self.doc.slices.is_empty() {
                    ui.label(
                        RichText::new(
                            "Select an area and add it as an artboard or slice. \
                             Each exports as its own image.",
                        )
                        .weak()
                        .small(),
                    );
                }
            });
        if let Some(t) = toggle {
            self.edit_region = if self.edit_region == Some(t) {
                None
            } else {
                Some(t)
            };
        }
        if let Some(cmd) = rename_region {
            self.run(cmd);
        }
        if let Some(index) = remove_art {
            self.run(Command::RemoveArtboard { index });
        }
        if let Some(index) = remove_slice {
            self.run(Command::RemoveSlice { index });
        }
        ui.add_space(4.0);
        let any = !self.doc.artboards.is_empty() || !self.doc.slices.is_empty();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("region-format")
                .selected_text(self.region_format)
                .show_ui(ui, |ui| {
                    for f in ["png", "jpg", "webp", "tif", "bmp"] {
                        ui.selectable_value(&mut self.region_format, f, f);
                    }
                });
            if ui
                .add_enabled(any, egui::Button::new("Export all…"))
                .on_hover_text("Write every artboard and slice into a folder")
                .clicked()
            {
                self.export_regions_dialog();
            }
        });
    }

    fn next_region_name(&mut self, kind: &str) -> String {
        if self.region_name.trim().is_empty() {
            let n = if kind == "Slice" {
                self.doc.slices.len()
            } else {
                self.doc.artboards.len()
            };
            format!("{kind} {}", n + 1)
        } else {
            std::mem::take(&mut self.region_name)
        }
    }

    pub fn export_regions_dialog(&mut self) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Export artboards and slices to")
            .pick_folder()
        else {
            return;
        };
        let regions: Vec<Region> = self
            .doc
            .artboards
            .iter()
            .chain(&self.doc.slices)
            .cloned()
            .collect();
        let format = sable_io::ExportFormat::from_path(std::path::Path::new(&format!(
            "x.{}",
            self.region_format
        )))
        .unwrap_or(sable_io::ExportFormat::Png);
        match sable_io::export_regions(&self.doc, &regions, &dir, format, self.opts.matte) {
            Ok(files) => self.status(format!(
                "Exported {} image{} to {}",
                files.len(),
                if files.len() == 1 { "" } else { "s" },
                dir.display()
            )),
            Err(e) => self.fail(format!("Export failed: {e}")),
        }
    }

    /// Handles on the artboard or slice being edited. Dragging shows the
    /// change live and commits it as one undo step when let go.
    pub fn region_handles_ui(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        viewport: Rect,
    ) {
        let Some((kind, index)) = self.edit_region else {
            return;
        };
        let list = match kind {
            RegionKind::Artboard => &self.doc.artboards,
            RegionKind::Slice => &self.doc.slices,
        };
        let Some(current) = list.get(index).cloned() else {
            self.edit_region = None;
            self.region_drag = None;
            return;
        };
        let accent = self.theme.accent_bright();
        let bounds = (self.doc.width, self.doc.height);
        let mut began: Option<(RegionHandle, Vec2)> = None;
        let mut live: Option<Region> = None;
        let mut finished = false;
        for (handle, at_doc) in handle_points(&current) {
            let at = self.view.doc_to_screen(viewport, at_doc);
            let hit = Rect::from_center_size(at, Vec2::splat(16.0));
            let resp = ui
                .interact(
                    hit,
                    egui::Id::new(("region-handle", handle as u8)),
                    egui::Sense::drag(),
                )
                .on_hover_cursor(if handle == RegionHandle::Move {
                    egui::CursorIcon::Move
                } else {
                    egui::CursorIcon::Grab
                });
            let size = if resp.dragged() || resp.hovered() {
                6.5
            } else {
                5.5
            };
            let square = Rect::from_center_size(at, Vec2::splat(size * 2.0));
            painter.rect_filled(square, 1.0, Color32::WHITE);
            painter.rect_stroke(square, 1.0, Stroke::new(2.0_f32, accent));
            if resp.drag_started() {
                if let Some(p) = resp.interact_pointer_pos() {
                    began = Some((handle, self.view.screen_to_doc(viewport, p)));
                }
            }
            if resp.dragged() {
                if let (Some((h, original, start)), Some(p)) =
                    (self.region_drag.clone(), resp.interact_pointer_pos())
                {
                    if h == handle {
                        let d = self.view.screen_to_doc(viewport, p) - start;
                        live = Some(original.dragged(
                            h,
                            d.x.round() as i32,
                            d.y.round() as i32,
                            bounds,
                        ));
                    }
                }
            }
            if resp.drag_stopped() {
                finished = true;
            }
        }
        if let Some((handle, start)) = began {
            self.region_drag = Some((handle, current, start));
        }
        let slot = match kind {
            RegionKind::Artboard => &mut self.doc.artboards,
            RegionKind::Slice => &mut self.doc.slices,
        };
        if let Some(region) = live {
            slot[index] = region;
        }
        if finished {
            if let Some((_, original, _)) = self.region_drag.take() {
                let region = slot[index].clone();
                // Put the original back so the history entry records the
                // change as one undoable step.
                slot[index] = original.clone();
                if region != original {
                    self.run(Command::SetRegion {
                        kind,
                        index,
                        region,
                    });
                }
            }
        }
    }

    /// Outlines and names of artboards and slices.
    pub fn draw_regions(&self, painter: &egui::Painter, viewport: Rect) {
        if !self.show_regions {
            return;
        }
        let draw = |r: &Region, color: Color32, view: &View| {
            let a = view.doc_to_screen(viewport, Vec2::new(r.x as f32, r.y as f32));
            let b = view.doc_to_screen(
                viewport,
                Vec2::new(r.x as f32 + r.width as f32, r.y as f32 + r.height as f32),
            );
            let rect = Rect::from_min_max(a, b);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.5_f32, color));
            let label = painter.layout_no_wrap(
                r.name.clone(),
                egui::FontId::proportional(11.0),
                Color32::BLACK,
            );
            let tag = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() - label.size().y - 4.0),
                label.size() + Vec2::new(8.0, 3.0),
            );
            painter.rect_filled(tag, 2.0, color);
            painter.galley(tag.min + Vec2::new(4.0, 1.0), label, Color32::BLACK);
        };
        for r in &self.doc.artboards {
            draw(r, ARTBOARD, &self.view);
        }
        for r in &self.doc.slices {
            draw(r, SLICE, &self.view);
        }
    }
}

/// Where each handle of `r` sits, in image pixels.
pub fn handle_points(r: &Region) -> [(RegionHandle, Vec2); 9] {
    use RegionHandle::*;
    let (l, t) = (r.x as f32, r.y as f32);
    let (rt, b) = (l + r.width as f32, t + r.height as f32);
    let (cx, cy) = ((l + rt) / 2.0, (t + b) / 2.0);
    [
        (NorthWest, Vec2::new(l, t)),
        (North, Vec2::new(cx, t)),
        (NorthEast, Vec2::new(rt, t)),
        (West, Vec2::new(l, cy)),
        (Move, Vec2::new(cx, cy)),
        (East, Vec2::new(rt, cy)),
        (SouthWest, Vec2::new(l, b)),
        (South, Vec2::new(cx, b)),
        (SouthEast, Vec2::new(rt, b)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::color::Rgba;
    use sable_core::document::Document;

    fn app() -> App {
        App::bare(
            Document::new(40, 30, Some(Rgba::WHITE)).unwrap(),
            crate::theme::Theme::ProMedium,
        )
    }

    #[test]
    fn a_new_region_covers_the_canvas_when_nothing_is_selected() {
        let a = app();
        let r = region_for(&a, "Hero");
        assert_eq!((r.x, r.y, r.width, r.height), (0, 0, 40, 30));
        assert_eq!(r.name, "Hero");
    }

    #[test]
    fn a_new_region_follows_the_selection() {
        let mut a = app();
        a.run(Command::SelectRect {
            rect: sable_core::selection::Rect::new(5, 6, 10, 8),
            mode: sable_core::selection::SelectionOp::Replace,
        });
        let r = region_for(&a, "Part");
        assert_eq!((r.x, r.y, r.width, r.height), (5, 6, 10, 8));
    }

    #[test]
    fn names_count_up_unless_the_person_typed_one() {
        let mut a = app();
        assert_eq!(a.next_region_name("Slice"), "Slice 1");
        a.region_name = "Banner".into();
        assert_eq!(a.next_region_name("Slice"), "Banner");
        assert!(a.region_name.is_empty(), "the typed name is used once");
    }

    #[test]
    fn a_region_has_eight_resize_handles_and_a_move_handle_at_its_centre() {
        let r = Region {
            name: "a".into(),
            x: 10,
            y: 20,
            width: 40,
            height: 20,
            background: None,
        };
        let pts = handle_points(&r);
        assert_eq!(pts.len(), 9);
        let at = |h: RegionHandle| pts.iter().find(|(x, _)| *x == h).unwrap().1;
        assert_eq!(at(RegionHandle::NorthWest), Vec2::new(10.0, 20.0));
        assert_eq!(at(RegionHandle::SouthEast), Vec2::new(50.0, 40.0));
        assert_eq!(at(RegionHandle::Move), Vec2::new(30.0, 30.0));
    }
}
