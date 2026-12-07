//! Several documents open at once, as tabs.
//!
//! The document being edited always lives in the `App` fields everything else
//! already reads. The other tabs are parked in `App::tabs`; switching swaps
//! the two, so no tool, panel or command needed to learn about tabs.

use crate::app::App;
use crate::canvas::View;
use eframe::egui::{self, RichText};
use sable_core::color::Rgba;
use sable_core::document::Document;
use sable_core::history::History;
use std::path::PathBuf;

/// Everything that belongs to one open document.
pub struct Tab {
    pub doc: Document,
    pub history: History,
    pub path: Option<PathBuf>,
    pub modified: bool,
    pub view: View,
    pub history_source: usize,
    pub freeze_mask: Vec<u8>,
}

impl Tab {
    pub fn title(&self) -> String {
        title_of(&self.path)
    }
}

fn title_of(path: &Option<PathBuf>) -> String {
    path.as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string()
}

impl App {
    /// A document with nothing in it that a new one may replace.
    fn is_pristine(&self) -> bool {
        self.path.is_none() && !self.modified && self.history.len() <= 1 && self.tabs.len() == 1
    }

    /// Swaps the live document with `tab`.
    fn swap_with(&mut self, tab: &mut Tab) {
        std::mem::swap(&mut self.doc, &mut tab.doc);
        std::mem::swap(&mut self.history, &mut tab.history);
        std::mem::swap(&mut self.path, &mut tab.path);
        std::mem::swap(&mut self.modified, &mut tab.modified);
        std::mem::swap(&mut self.view, &mut tab.view);
        std::mem::swap(&mut self.history_source, &mut tab.history_source);
        std::mem::swap(&mut self.freeze_mask, &mut tab.freeze_mask);
    }

    /// A stand-in with nothing in it, used to take the live document out.
    fn blank_tab() -> Tab {
        let doc = Document::new(1, 1, None).expect("1x1 is always valid");
        Tab {
            history: History::new(&doc),
            doc,
            path: None,
            modified: false,
            view: View::default(),
            history_source: 0,
            freeze_mask: Vec::new(),
        }
    }

    /// Gets a tab ready for a document that is about to be loaded: the current
    /// one is parked and a new one becomes live. A pristine "Untitled" is
    /// reused instead, so the first File > Open does not leave an empty tab.
    pub fn begin_tab(&mut self) {
        if self.is_pristine() {
            return;
        }
        let mut parked = Self::blank_tab();
        self.swap_with(&mut parked);
        self.tabs[self.current_tab] = Some(parked);
        self.tabs.push(None);
        self.current_tab = self.tabs.len() - 1;
        self.confirm_close_tab = None;
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// The title of tab `i`, live or parked.
    pub fn tab_title(&self, i: usize) -> String {
        match self.tabs.get(i) {
            Some(None) => title_of(&self.path),
            Some(Some(t)) => t.title(),
            None => String::new(),
        }
    }

    pub fn tab_modified(&self, i: usize) -> bool {
        match self.tabs.get(i) {
            Some(None) => self.modified,
            Some(Some(t)) => t.modified,
            None => false,
        }
    }

    pub fn any_modified(&self) -> bool {
        (0..self.tabs.len()).any(|i| self.tab_modified(i))
    }

    pub fn switch_tab(&mut self, i: usize) {
        if i == self.current_tab || i >= self.tabs.len() {
            return;
        }
        let Some(mut next) = self.tabs[i].take() else {
            return;
        };
        self.swap_with(&mut next);
        self.tabs[self.current_tab] = Some(next);
        self.current_tab = i;
        self.confirm_close_tab = None;
        self.clear_freeze();
        self.heal_source = None;
        self.after_document_replaced();
        // The viewport belongs to the tab, so it must not be re-fitted.
        self.first_frame = false;
    }

    pub fn next_tab(&mut self, step: isize) {
        let n = self.tabs.len() as isize;
        let i = (self.current_tab as isize + step).rem_euclid(n) as usize;
        self.switch_tab(i);
    }

    /// Closes tab `i`, discarding its changes. Closing the last one leaves a
    /// fresh blank document, as closing the last window would in Photoshop.
    pub fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.confirm_close_tab = None;
        if self.tabs.len() == 1 {
            // Make the document look untouched so the new one takes its place.
            self.modified = false;
            self.path = None;
            self.history.reset(&self.doc);
            self.new_document(1024, 768, Some(Rgba::WHITE));
            return;
        }
        if i == self.current_tab {
            let neighbour = if i + 1 < self.tabs.len() {
                i + 1
            } else {
                i - 1
            };
            self.switch_tab(neighbour);
        }
        self.tabs.remove(i);
        if i < self.current_tab {
            self.current_tab -= 1;
        }
    }

    /// Asks before closing a tab that has unsaved changes.
    pub fn request_close_tab(&mut self, i: usize) {
        if self.tab_modified(i) {
            self.confirm_close_tab = Some(i);
        } else {
            self.close_tab(i);
        }
    }

    /// The flattened picture of each *other* open document, for Match Color.
    pub fn other_documents(&self) -> Vec<(String, Document)> {
        self.tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                Some(t) if i != self.current_tab => Some((t.title(), t.doc.clone())),
                _ => None,
            })
            .collect()
    }

    pub fn tab_bar(&mut self, ctx: &egui::Context) {
        if self.tab_count() < 2 {
            return;
        }
        let mut switch = None;
        let mut close = None;
        let accent = self.theme.accent_bright();
        egui::TopBottomPanel::top("tabs")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(self.theme.chrome())
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("tab-scroll")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for i in 0..self.tabs.len() {
                                let active = i == self.current_tab;
                                let mut name = self.tab_title(i);
                                if self.tab_modified(i) {
                                    name.push_str(" •");
                                }
                                let text = if active {
                                    RichText::new(name).strong()
                                } else {
                                    RichText::new(name)
                                };
                                let resp = ui.selectable_label(active, text);
                                if active {
                                    let r = resp.rect;
                                    ui.painter().line_segment(
                                        [r.left_bottom(), r.right_bottom()],
                                        egui::Stroke::new(2.0_f32, accent),
                                    );
                                }
                                if resp.clicked() {
                                    switch = Some(i);
                                }
                                if resp.middle_clicked() {
                                    close = Some(i);
                                }
                                if ui
                                    .small_button("×")
                                    .on_hover_text("Close this document")
                                    .clicked()
                                {
                                    close = Some(i);
                                }
                                ui.add_space(6.0);
                            }
                        });
                    });
            });
        if let Some(i) = switch {
            self.switch_tab(i);
        }
        if let Some(i) = close {
            self.request_close_tab(i);
        }
    }

    /// The "close without saving?" prompt.
    pub fn close_tab_prompt(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_close_tab else {
            return;
        };
        let name = self.tab_title(i);
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!("{name} has changes that have not been saved."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        self.switch_tab(i);
                        self.save();
                        if !self.modified {
                            let at = self.current_tab;
                            self.close_tab(at);
                        }
                        self.confirm_close_tab = None;
                    }
                    if ui.button("Don't save").clicked() {
                        self.close_tab(i);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_close_tab = None;
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::command::Command;

    fn app() -> App {
        App::bare(
            Document::new(8, 8, Some(Rgba::WHITE)).unwrap(),
            crate::theme::Theme::ProMedium,
        )
    }

    #[test]
    fn a_new_document_in_a_pristine_app_replaces_it_instead_of_adding_a_tab() {
        let mut a = app();
        a.new_document(5, 5, None);
        assert_eq!(a.tab_count(), 1);
    }

    #[test]
    fn a_new_document_in_a_used_app_opens_beside_the_old_one() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(9, 9, 9),
        });
        a.new_document(5, 6, None);
        assert_eq!(a.tab_count(), 2);
        assert_eq!((a.doc.width, a.doc.height), (5, 6));
        a.switch_tab(0);
        assert_eq!((a.doc.width, a.doc.height), (8, 8));
        assert_eq!(a.doc.layers[0].pixels.get(0, 0), Rgba::rgb(9, 9, 9));
    }

    #[test]
    fn each_tab_keeps_its_own_undo_history() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(1, 1, 1),
        });
        a.new_document(4, 4, Some(Rgba::WHITE));
        a.run(Command::Fill {
            color: Rgba::rgb(2, 2, 2),
        });
        a.run(Command::Fill {
            color: Rgba::rgb(3, 3, 3),
        });
        assert_eq!(a.history.len(), 3);
        a.switch_tab(0);
        assert_eq!(a.history.len(), 2, "the first tab only had one edit");
        a.undo();
        assert_eq!(a.doc.layers[0].pixels.get(0, 0), Rgba::WHITE);
        a.switch_tab(1);
        assert_eq!(a.doc.layers[0].pixels.get(0, 0), Rgba::rgb(3, 3, 3));
    }

    #[test]
    fn modified_flags_follow_their_documents() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.new_document(4, 4, None);
        assert!(a.tab_modified(0) && !a.tab_modified(1));
        assert!(a.any_modified());
    }

    #[test]
    fn closing_tabs_keeps_the_right_document_open() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(7, 7, 7),
        });
        a.new_document(4, 4, None);
        a.run(Command::Fill {
            color: Rgba::rgb(8, 8, 8),
        });
        a.new_document(3, 3, None);
        assert_eq!(a.tab_count(), 3);
        a.close_tab(1);
        assert_eq!(a.tab_count(), 2);
        assert_eq!(a.current_tab, 1);
        assert_eq!((a.doc.width, a.doc.height), (3, 3));
        a.close_tab(1);
        assert_eq!(a.current_tab, 0);
        assert_eq!(a.doc.layers[0].pixels.get(0, 0), Rgba::rgb(7, 7, 7));
    }

    #[test]
    fn closing_the_last_tab_leaves_a_blank_document() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.close_tab(0);
        assert_eq!(a.tab_count(), 1);
        assert!(!a.modified);
    }

    #[test]
    fn closing_a_modified_tab_asks_first() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.request_close_tab(0);
        assert_eq!(a.confirm_close_tab, Some(0));
        assert!(a.modified, "nothing was discarded yet");
    }

    #[test]
    fn match_color_can_borrow_from_another_open_document() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(200, 50, 50),
        });
        a.new_document(4, 4, Some(Rgba::WHITE));
        let others = a.other_documents();
        assert_eq!(others.len(), 1);
        assert_eq!(
            others[0].1.layers[0].pixels.get(0, 0),
            Rgba::rgb(200, 50, 50)
        );
    }

    #[test]
    fn next_tab_wraps_around() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.new_document(4, 4, None);
        a.next_tab(1);
        assert_eq!(a.current_tab, 0);
        a.next_tab(-1);
        assert_eq!(a.current_tab, 1);
    }

    #[test]
    fn opening_a_sample_adds_a_tab_with_no_file_and_an_unmodified_document() {
        let mut a = app();
        a.doc.add_empty_layer("x").unwrap();
        a.modified = true;
        a.open_sample("Still Life");
        assert_eq!(a.tabs.len(), 2);
        assert!(a.path.is_none());
        assert!(!a.modified);
        assert_eq!(a.doc.layer_count(), 5);
        a.open_sample("nope");
        assert_eq!(a.tabs.len(), 2, "an unknown sample opens nothing");
    }
}
