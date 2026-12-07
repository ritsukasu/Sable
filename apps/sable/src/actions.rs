//! Actions and batch processing.
//!
//! An action is a recorded list of commands. It is stored as a plain JSON
//! array of `Command`s, which is also what `sable-cli run --script` and
//! `sable-cli batch --script` read, so an action recorded here can run
//! headless on a server.

use crate::app::App;
use eframe::egui::{self, RichText};
use sable_core::color::Rgba;
use sable_core::command::Command;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub commands: Vec<Command>,
}

/// How far a running batch has got.
#[derive(Debug, Default, Clone)]
pub struct BatchProgress {
    pub total: usize,
    pub done: usize,
    pub failed: Vec<String>,
    pub running: bool,
}

pub struct BatchSettings {
    pub inputs: Vec<PathBuf>,
    pub out_dir: Option<PathBuf>,
    /// File extension to convert to; `None` keeps each file's own format.
    pub format: Option<&'static str>,
    pub progress: Arc<Mutex<BatchProgress>>,
}

impl Default for BatchSettings {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            out_dir: None,
            format: Some("png"),
            progress: Arc::new(Mutex::new(BatchProgress::default())),
        }
    }
}

#[derive(Default)]
pub struct Actions {
    pub list: Vec<Action>,
    pub selected: usize,
    /// Commands captured so far while recording.
    pub recording: Option<Vec<Command>>,
    pub show: bool,
    pub show_batch: bool,
    pub batch: BatchSettings,
    pub rename: String,
}

/// Parses an action file: a JSON array of commands.
pub fn parse_commands(text: &str) -> Result<Vec<Command>, String> {
    serde_json::from_str(text).map_err(|e| format!("not an action file: {e}"))
}

pub fn to_json(commands: &[Command]) -> String {
    serde_json::to_string_pretty(commands).unwrap_or_else(|_| "[]".into())
}

/// Runs `commands` over each input and writes the results into `out_dir`.
///
/// Every file is opened fresh, so one bad file cannot spoil the next. Returns
/// how many files were written and one message per file that failed.
/// The values an action can use as `{file}`, `{width}` and `{height}`.
pub fn file_variables(
    doc: &sable_core::document::Document,
    path: Option<&Path>,
) -> Vec<(String, String)> {
    let file = path
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".into());
    vec![
        ("file".into(), file),
        ("width".into(), doc.width.to_string()),
        ("height".into(), doc.height.to_string()),
    ]
}

fn vars_ref(v: &[(String, String)]) -> Vec<(&str, String)> {
    v.iter().map(|(k, x)| (k.as_str(), x.clone())).collect()
}

pub fn run_batch(
    commands: &[Command],
    inputs: &[PathBuf],
    out_dir: &Path,
    format: Option<&str>,
    matte: Rgba,
    progress: &Mutex<BatchProgress>,
) -> (usize, Vec<String>) {
    if let Ok(mut p) = progress.lock() {
        *p = BatchProgress {
            total: inputs.len(),
            done: 0,
            failed: Vec::new(),
            running: true,
        };
    }
    let (mut ok, mut failed) = (0usize, Vec::new());
    for input in inputs {
        let name = input.file_name().map(PathBuf::from).unwrap_or_default();
        let mut out = out_dir.join(name);
        if let Some(ext) = format {
            out.set_extension(ext);
        }
        let result = (|| -> Result<(), String> {
            if let (Ok(a), Ok(b)) = (input.canonicalize(), out.canonicalize()) {
                if a == b {
                    return Err("would overwrite its own input".into());
                }
            }
            let mut doc = sable_io::open_any(input).map_err(|e| e.to_string())?;
            let vars = file_variables(&doc, Some(input));
            for c in commands {
                c.with_variables(&vars_ref(&vars))
                    .apply(&mut doc)
                    .map_err(|e| format!("{}: {e}", c.label()))?;
            }
            std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
            if sable_io::is_project_path(&out) {
                sable_io::save_project(&doc, &out).map_err(|e| e.to_string())
            } else {
                let fmt = sable_io::ExportFormat::from_path(&out)
                    .ok_or_else(|| "that file type cannot be written".to_string())?;
                sable_io::export_document(&doc, &out, fmt, matte).map_err(|e| e.to_string())
            }
        })();
        match result {
            Ok(()) => ok += 1,
            Err(e) => failed.push(format!("{}: {e}", input.display())),
        }
        if let Ok(mut p) = progress.lock() {
            p.done += 1;
            p.failed = failed.clone();
        }
    }
    if let Ok(mut p) = progress.lock() {
        p.running = false;
    }
    (ok, failed)
}

/// Makes a recorded step independent of the recording document's layer ids.
/// A step aimed at the active layer follows whichever layer is active when
/// it plays. A step aimed at one other layer finds that layer again by its
/// name, then puts the selection back, so the action runs on any document
/// that has a layer with that name.
pub fn generalize(cmd: &Command, doc: &sable_core::document::Document) -> Command {
    fn collect(v: &serde_json::Value, out: &mut Vec<u64>) {
        match v {
            serde_json::Value::Object(map) => {
                for (k, val) in map {
                    match (k.as_str(), val.as_u64()) {
                        ("layer", Some(id)) => out.push(id),
                        _ => collect(val, out),
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|i| collect(i, out)),
            _ => {}
        }
    }
    fn blank(v: &mut serde_json::Value, ids: &[u64]) {
        match v {
            serde_json::Value::Object(map) => {
                for (k, val) in map.iter_mut() {
                    if k == "layer" && val.as_u64().is_some_and(|n| ids.contains(&n)) {
                        *val = serde_json::Value::Null;
                    } else {
                        blank(val, ids);
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(|i| blank(i, ids)),
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::to_value(cmd) else {
        return cmd.clone();
    };
    let mut ids = Vec::new();
    collect(&value, &mut ids);
    ids.sort_unstable();
    ids.dedup();
    let others: Vec<u64> = ids.iter().copied().filter(|n| *n != doc.active.0).collect();
    // Steps that name two or more other layers (a merge, say) keep their ids.
    if others.len() > 1 {
        blank(&mut value, &[doc.active.0]);
        return serde_json::from_value(value).unwrap_or_else(|_| cmd.clone());
    }
    blank(&mut value, &ids);
    let Ok(plain) = serde_json::from_value::<Command>(value) else {
        return cmd.clone();
    };
    let named = others
        .first()
        .and_then(|n| doc.layers.iter().find(|l| l.id.0 == *n))
        .map(|l| l.name.clone());
    match (named, doc.active_layer().ok().map(|l| l.name.clone())) {
        (Some(target), Some(back)) => Command::Sequence {
            label: cmd.label(),
            commands: vec![
                Command::SelectLayerNamed { name: target },
                plain,
                Command::SelectLayerNamed { name: back },
            ],
        },
        _ => plain,
    }
}

impl App {
    pub fn start_recording(&mut self) {
        self.actions.recording = Some(Vec::new());
        self.status("Recording an action".into());
    }

    /// Stops recording and keeps what was captured under `name`.
    pub fn stop_recording(&mut self, name: &str) {
        let Some(commands) = self.actions.recording.take() else {
            return;
        };
        if commands.is_empty() {
            self.status("Nothing was recorded".into());
            return;
        }
        let name = if name.trim().is_empty() {
            format!("Action {}", self.actions.list.len() + 1)
        } else {
            name.trim().to_string()
        };
        self.actions.list.push(Action { name, commands });
        self.actions.selected = self.actions.list.len() - 1;
        self.status("Action saved".into());
    }

    /// Plays an action on the open document as one undo step.
    pub fn play_action(&mut self, index: usize) {
        if self.actions.recording.is_some() {
            self.fail("Stop recording before playing an action".into());
            return;
        }
        let Some(action) = self.actions.list.get(index).cloned() else {
            return;
        };
        let vars = file_variables(&self.doc, self.path.as_deref());
        let commands = action
            .commands
            .iter()
            .map(|c| c.with_variables(&vars_ref(&vars)))
            .collect();
        self.run(Command::Sequence {
            label: action.name,
            commands,
        });
    }

    pub fn save_action_dialog(&mut self, index: usize) {
        let Some(action) = self.actions.list.get(index) else {
            return;
        };
        let name = format!("{}.json", action.name.replace(['/', '\\', ':'], "_"));
        let text = to_json(&action.commands);
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save action")
            .add_filter("Sable action", &["json"])
            .set_file_name(name)
            .save_file()
        {
            match std::fs::write(&path, text) {
                Ok(()) => self.status(format!("Saved {}", path.display())),
                Err(e) => self.fail(format!("Could not save the action: {e}")),
            }
        }
    }

    pub fn load_action_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Load action")
            .add_filter("Sable action", &["json"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_commands(&t))
        {
            Ok(commands) => {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Action")
                    .to_string();
                self.actions.list.push(Action { name, commands });
                self.actions.selected = self.actions.list.len() - 1;
                self.status("Action loaded".into());
            }
            Err(e) => self.fail(e),
        }
    }

    pub fn actions_window(&mut self, ctx: &egui::Context) {
        if !self.actions.show {
            return;
        }
        let mut open = true;
        egui::Window::new("Actions")
            .open(&mut open)
            .default_width(280.0)
            .show(ctx, |ui| {
                let recording = self.actions.recording.is_some();
                ui.horizontal(|ui| {
                    if recording {
                        let n = self.actions.recording.as_ref().map_or(0, Vec::len);
                        ui.label(
                            RichText::new(format!("Recording ({n} step{})", plural(n)))
                                .color(egui::Color32::from_rgb(230, 80, 70)),
                        );
                    } else if ui
                        .button("Record")
                        .on_hover_text("Everything you do from now on is captured")
                        .clicked()
                    {
                        self.start_recording();
                    }
                });
                if recording {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut self.actions.rename);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Stop and save").clicked() {
                            let name = std::mem::take(&mut self.actions.rename);
                            self.stop_recording(&name);
                        }
                        if ui.button("Discard").clicked() {
                            self.actions.recording = None;
                            self.status("Recording discarded".into());
                        }
                    });
                }
                ui.separator();
                let mut play = None;
                let mut delete = None;
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .id_salt("actions-list")
                    .show(ui, |ui| {
                        for (i, a) in self.actions.list.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(self.actions.selected == i, &a.name)
                                    .clicked()
                                {
                                    self.actions.selected = i;
                                }
                                ui.label(
                                    RichText::new(format!("{} steps", a.commands.len()))
                                        .weak()
                                        .small(),
                                );
                            });
                        }
                        if self.actions.list.is_empty() {
                            ui.label(
                                RichText::new("Record one, or load an action file.")
                                    .weak()
                                    .small(),
                            );
                        }
                    });
                let has = self.actions.selected < self.actions.list.len();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(has && !recording, egui::Button::new("Play"))
                        .clicked()
                    {
                        play = Some(self.actions.selected);
                    }
                    if ui.add_enabled(has, egui::Button::new("Save…")).clicked() {
                        self.save_action_dialog(self.actions.selected);
                    }
                    if ui.button("Load…").clicked() {
                        self.load_action_dialog();
                    }
                    if ui.add_enabled(has, egui::Button::new("Delete")).clicked() {
                        delete = Some(self.actions.selected);
                    }
                });
                if ui
                    .add_enabled(has, egui::Button::new("Batch…"))
                    .on_hover_text("Run this action on many files")
                    .clicked()
                {
                    self.actions.show_batch = true;
                }
                if let Some(i) = play {
                    self.play_action(i);
                }
                if let Some(i) = delete {
                    self.actions.list.remove(i);
                    self.actions.selected = self.actions.selected.saturating_sub(1);
                }
            });
        self.actions.show = open;
    }

    pub fn batch_window(&mut self, ctx: &egui::Context) {
        if !self.actions.show_batch {
            return;
        }
        let mut open = true;
        let matte = self.opts.matte;
        egui::Window::new("Batch")
            .open(&mut open)
            .collapsible(false)
            .default_width(340.0)
            .show(ctx, |ui| {
                let Some(action) = self.actions.list.get(self.actions.selected).cloned() else {
                    ui.label("Choose an action first.");
                    return;
                };
                ui.label(format!("Action: {}", action.name));
                ui.horizontal(|ui| {
                    if ui.button("Choose files…").clicked() {
                        if let Some(files) = rfd::FileDialog::new()
                            .add_filter("Images", sable_io::OPENABLE_EXTENSIONS)
                            .pick_files()
                        {
                            self.actions.batch.inputs = files;
                        }
                    }
                    ui.label(format!("{} selected", self.actions.batch.inputs.len()));
                });
                ui.horizontal(|ui| {
                    if ui.button("Output folder…").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.actions.batch.out_dir = Some(dir);
                        }
                    }
                    ui.label(
                        self.actions
                            .batch
                            .out_dir
                            .as_ref()
                            .map_or("not chosen".to_string(), |d| d.display().to_string()),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Save as");
                    let current = self.actions.batch.format.unwrap_or("same format");
                    egui::ComboBox::from_id_salt("batch-format")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.actions.batch.format,
                                None,
                                "same format",
                            );
                            for f in ["png", "jpg", "webp", "tif", "bmp"] {
                                ui.selectable_value(&mut self.actions.batch.format, Some(f), f);
                            }
                        });
                });
                let progress = self
                    .actions
                    .batch
                    .progress
                    .lock()
                    .map(|p| p.clone())
                    .unwrap_or_default();
                let ready = !self.actions.batch.inputs.is_empty()
                    && self.actions.batch.out_dir.is_some()
                    && !progress.running;
                if ui
                    .add_enabled(ready, egui::Button::new("Run batch"))
                    .clicked()
                {
                    if let Some(out_dir) = self.actions.batch.out_dir.clone() {
                        let inputs = self.actions.batch.inputs.clone();
                        let format = self.actions.batch.format;
                        let shared = self.actions.batch.progress.clone();
                        std::thread::spawn(move || {
                            run_batch(&action.commands, &inputs, &out_dir, format, matte, &shared);
                        });
                    }
                }
                if progress.total > 0 {
                    ui.add(
                        egui::ProgressBar::new(progress.done as f32 / progress.total as f32)
                            .text(format!("{} of {}", progress.done, progress.total)),
                    );
                    if progress.running {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    } else if progress.failed.is_empty() {
                        ui.label("Done. Every file was written.");
                    } else {
                        ui.colored_label(
                            egui::Color32::from_rgb(230, 90, 80),
                            format!("{} file(s) failed:", progress.failed.len()),
                        );
                        for f in progress.failed.iter().take(6) {
                            ui.label(RichText::new(f).small());
                        }
                    }
                }
            });
        self.actions.show_batch = open;
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::document::Document;
    use sable_core::filter::Filter;

    fn app() -> App {
        App::bare(
            Document::new(8, 8, Some(Rgba::rgb(100, 100, 100))).unwrap(),
            crate::theme::Theme::ProMedium,
        )
    }

    #[test]
    fn recording_keeps_successful_edits_only() {
        let mut a = app();
        a.start_recording();
        a.run(Command::Fill {
            color: Rgba::rgb(1, 2, 3),
        });
        a.run(Command::DeleteLayer {
            layer: Some(sable_core::layer::LayerId(999)),
        });
        a.run(Command::SelectLayer {
            layer: a.doc.layers[0].id,
        });
        let got = a.actions.recording.clone().unwrap();
        assert_eq!(
            got.len(),
            1,
            "a failed command and a mere selection are not steps"
        );
    }

    #[test]
    fn a_recorded_step_aimed_at_the_active_layer_follows_whichever_layer_is_active() {
        let mut a = app();
        let active = a.doc.active;
        a.start_recording();
        a.run(Command::Fill {
            color: Rgba::rgb(1, 2, 3),
        });
        a.run(Command::AddLayerMask {
            layer: Some(active),
        });
        let rec = a.actions.recording.clone().unwrap();
        assert!(
            matches!(rec[1], Command::AddLayerMask { layer: None }),
            "the active layer's id must not be baked in: {:?}",
            rec[1]
        );
        // The same action now works on a document whose layer ids differ.
        let mut other = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        Command::AddLayer { name: None }.apply(&mut other).unwrap();
        for c in &rec {
            c.apply(&mut other).unwrap();
        }
        assert!(other.layers.last().unwrap().mask.is_some());
    }

    #[test]
    fn a_step_naming_some_other_layer_finds_it_again_by_name() {
        let mut a = app();
        a.run(Command::AddLayer {
            name: Some("Logo".into()),
        });
        a.run(Command::AddLayer {
            name: Some("Top".into()),
        });
        let logo = a.doc.layers.iter().find(|l| l.name == "Logo").unwrap().id;
        a.start_recording();
        a.run(Command::AddLayerMask { layer: Some(logo) });
        let rec = a.actions.recording.clone().unwrap();
        // A different document, whose Logo layer has another id and position.
        let mut other = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        for n in ["Aaa", "Bbb", "Logo", "Top"] {
            Command::AddLayer {
                name: Some(n.into()),
            }
            .apply(&mut other)
            .unwrap();
        }
        let top = other.active;
        for c in &rec {
            c.apply(&mut other).unwrap();
        }
        let masked: Vec<&str> = other
            .layers
            .iter()
            .filter(|l| l.mask.is_some())
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(masked, ["Logo"]);
        assert_eq!(other.active, top, "the selection is put back");
    }

    #[test]
    fn a_missing_named_layer_fails_the_step_with_a_clear_message() {
        let mut a = app();
        a.run(Command::AddLayer {
            name: Some("Logo".into()),
        });
        a.run(Command::AddLayer { name: None });
        let logo = a.doc.layers.iter().find(|l| l.name == "Logo").unwrap().id;
        a.start_recording();
        a.run(Command::AddLayerMask { layer: Some(logo) });
        let rec = a.actions.recording.clone().unwrap();
        let mut plain = Document::new(4, 4, Some(Rgba::WHITE)).unwrap();
        let err = rec[0].apply(&mut plain).unwrap_err().to_string();
        assert!(err.contains("Logo"), "{err}");
    }

    #[test]
    fn playing_an_action_fills_in_the_file_variables() {
        let mut a = app();
        a.path = Some(std::path::PathBuf::from("/x/holiday.png"));
        a.actions.list.push(Action {
            name: "Tag".into(),
            commands: vec![Command::RenameLayer {
                layer: None,
                name: "{file}".into(),
            }],
        });
        a.play_action(0);
        assert_eq!(a.doc.active_layer().unwrap().name, "holiday");
    }

    #[test]
    fn nothing_is_recorded_unless_recording() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        assert!(a.actions.recording.is_none());
        a.stop_recording("x");
        assert!(a.actions.list.is_empty());
    }

    #[test]
    fn a_saved_action_plays_as_one_undo_step() {
        let mut a = app();
        a.start_recording();
        a.run(Command::Fill {
            color: Rgba::rgb(10, 20, 30),
        });
        a.run(Command::ApplyFilter {
            filter: Filter::Emboss,
        });
        a.stop_recording("Look");
        assert_eq!(a.actions.list[0].name, "Look");
        assert_eq!(a.actions.list[0].commands.len(), 2);
        a.undo();
        a.undo();
        let at = a.history.cursor();
        a.play_action(0);
        assert_eq!(a.history.cursor(), at + 1);
        assert_eq!(a.history.undo_label(), Some("Look"));
    }

    #[test]
    fn playing_while_recording_is_refused() {
        let mut a = app();
        a.actions.list.push(Action {
            name: "A".into(),
            commands: vec![Command::Fill { color: Rgba::BLACK }],
        });
        a.start_recording();
        a.play_action(0);
        assert!(a.error_text.is_some());
        assert_eq!(a.actions.recording.as_ref().unwrap().len(), 0);
    }

    #[test]
    fn an_action_file_is_the_array_the_cli_reads() {
        let cmds = vec![
            Command::Fill {
                color: Rgba::rgb(1, 2, 3),
            },
            Command::ApplyFilter {
                filter: Filter::Emboss,
            },
        ];
        let text = to_json(&cmds);
        assert!(text.trim_start().starts_with('['));
        assert_eq!(parse_commands(&text).unwrap(), cmds);
        assert!(parse_commands("{\"not\": \"an array\"}").is_err());
        assert!(parse_commands("[{\"op\": \"no-such-op\"}]").is_err());
    }

    #[test]
    fn a_batch_processes_each_file_and_reports_the_bad_one() {
        let dir = tempfile::tempdir().unwrap();
        let mk = |n: &str| {
            let p = dir.path().join(n);
            let px = sable_core::pixmap::Pixmap::filled(6, 6, Rgba::rgb(10, 10, 10)).unwrap();
            sable_io::save_pixmap(&px, &p, sable_io::ExportFormat::Png).unwrap();
            p
        };
        let good = mk("a.png");
        let bad = dir.path().join("broken.png");
        std::fs::write(&bad, b"not an image").unwrap();
        let out = dir.path().join("out");
        let progress = Mutex::new(BatchProgress::default());
        let (ok, failed) = run_batch(
            &[Command::ApplyFilter {
                filter: Filter::Emboss,
            }],
            &[good, bad],
            &out,
            Some("jpg"),
            Rgba::WHITE,
            &progress,
        );
        assert_eq!(ok, 1);
        assert_eq!(failed.len(), 1);
        assert!(failed[0].contains("broken.png"));
        assert!(out.join("a.jpg").exists());
        let p = progress.lock().unwrap();
        assert_eq!((p.total, p.done, p.running), (2, 2, false));
    }

    #[test]
    fn a_batch_will_not_overwrite_its_own_input() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.png");
        let px = sable_core::pixmap::Pixmap::filled(4, 4, Rgba::WHITE).unwrap();
        sable_io::save_pixmap(&px, &p, sable_io::ExportFormat::Png).unwrap();
        let progress = Mutex::new(BatchProgress::default());
        let (ok, failed) = run_batch(&[], &[p], dir.path(), Some("png"), Rgba::WHITE, &progress);
        assert_eq!(ok, 0);
        assert!(failed[0].contains("overwrite"));
    }
}
