//! Application state, menus and keyboard shortcuts.

use crate::canvas::{selection_outline, texture_options, View};
use crate::dialogs::Dialog;
use crate::fonts::FontLibrary;
use crate::theme::Theme;
use crate::tools::{Tool, ToolOptions};
use egui::Pos2;
use sable_core::prelude::*;
use sable_io as pio;
use std::path::PathBuf;

/// How many outline segments a selection may have before the overlay falls
/// back to a bounding box. Past this the ants cost more than they inform.
const OUTLINE_CAP: usize = 40_000;

/// A Free Transform in progress: the layer as it was, the transform so far,
/// and which handle the pointer has hold of.
#[derive(Debug, Clone)]
pub struct TransformSession {
    pub transform: sable_core::transform::Transform,
    /// The layer's pixels before the transform, so every preview re-applies
    /// from a clean base rather than compounding.
    pub before: Pixmap,
    /// The bounding box of what is being transformed, in document space.
    pub bounds: Rect,
    pub grab: Option<Grab>,
    /// The transform and pointer position when the current drag started.
    pub grab_start: (f32, f32),
    pub grab_transform: sable_core::transform::Transform,
}

/// What a Free Transform drag is manipulating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    /// Inside the box: move it.
    Body,
    /// One of the eight handles, indexed clockwise from the top-left.
    Handle(usize),
    /// Outside a corner: rotate.
    Rotate,
}

/// An in-progress pointer drag.
#[derive(Debug, Clone)]
/// A short message that rises over the canvas and fades.
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub since: std::time::Instant,
}

pub struct Drag {
    pub tool: Tool,
    pub start: (f32, f32),
    pub current: (f32, f32),
    pub points: Vec<(f32, f32)>,
}

/// What a double-clicked name in the Comps or Export panel refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameTarget {
    Comp(usize),
    Region(sable_core::regions::RegionKind, usize),
}

pub struct App {
    pub doc: Document,
    pub history: History,
    pub path: Option<PathBuf>,
    pub modified: bool,

    pub tool: Tool,
    pub opts: ToolOptions,
    pub theme: Theme,
    pub view: View,

    pub texture: Option<egui::TextureHandle>,
    pub checker: Option<egui::TextureHandle>,
    /// One small preview per layer, rebuilt when the document changes rather
    /// than every frame: an exact-average downsample reads the whole layer.
    pub thumbs: std::collections::HashMap<LayerId, egui::TextureHandle>,
    /// The document revision the thumbnails were built from.
    pub thumbs_rev: u64,
    /// Bumped on every change, so caches know when they are stale.
    pub doc_rev: u64,
    pub(crate) texture_dirty: bool,
    /// The channel filter the cached texture was built with.
    texture_channels: crate::dock::ChannelView,
    texture_nearest: bool,

    pub drag: Option<Drag>,
    pub stroke: Option<sable_core::paint::Stroke>,
    /// The active layer as it was before the current stroke, so the live
    /// preview can be replayed from a clean base.
    stroke_backup: Option<Pixmap>,
    /// The history step the History Brush paints back toward. 0 is the
    /// state the file was opened in.
    pub history_source: usize,
    /// Where the Healing Brush is sampling from. Set with Alt-click.
    pub heal_source: Option<(f32, f32)>,
    /// The tile the Pattern Stamp paints, set by Edit > Define Pattern.
    pub pattern: Option<Pixmap>,
    /// View > Rulers.
    pub show_rulers: bool,
    /// The latest message, shown briefly over the canvas.
    pub toast: Option<Toast>,
    /// View > Show > Guides.
    pub show_guides: bool,
    /// View > Snap To > Guides.
    pub snap_to_guides: bool,
    /// A guide being dragged out of a ruler or moved with the Move tool.
    pub guide_drag: Option<crate::guides::GuideDrag>,
    /// The live Liquify field while a drag is in progress.
    liquify_warp: Option<sable_core::liquify::Warp>,
    /// The Liquify Freeze Mask: document-sized, 255 = fully protected.
    /// Empty until something is frozen.
    pub freeze_mask: Vec<u8>,
    pub(crate) freeze_tex: Option<egui::TextureHandle>,
    pub(crate) freeze_dirty: bool,
    pub crop: Option<Rect>,
    /// Parked documents; the live one is `None` at `current_tab`.
    pub actions: crate::actions::Actions,
    /// The comp, artboard or slice being renamed in place, and its text.
    pub renaming: Option<(RenameTarget, String)>,
    pub comp_name: String,
    pub region_name: String,
    /// The artboard or slice whose resize handles are showing on the canvas.
    pub edit_region: Option<(sable_core::regions::RegionKind, usize)>,
    /// A region handle being dragged: which one, the region as it was when
    /// the drag began, and where the pointer was in the image.
    pub region_drag: Option<(
        sable_core::regions::RegionHandle,
        sable_core::regions::Region,
        egui::Vec2,
    )>,
    pub region_format: &'static str,
    /// View > Show > Artboards and slices.
    pub show_regions: bool,
    pub tabs: Vec<Option<crate::tabs::Tab>>,
    pub current_tab: usize,
    /// A tab waiting on "close without saving?".
    pub confirm_close_tab: Option<usize>,
    /// The Free Transform session, if one is open.
    pub transform: Option<TransformSession>,
    /// Perspective Crop, Warp, Puppet Warp or Perspective Warp in progress.
    pub point_session: Option<crate::warpsession::PointSession>,
    /// A Magnetic Lasso in progress.
    pub magnetic: Option<crate::warpsession::MagneticSession>,
    pub hover_doc: Option<(f32, f32)>,

    pub selection_outline: Option<Vec<[Pos2; 2]>>,
    pub ants_phase: f32,
    pub first_frame: bool,

    /// The system font list, read once at start-up.
    pub fonts: FontLibrary,
    /// The internal clipboard. Sable keeps its own rather than going
    /// through the system clipboard, which cannot carry an alpha channel
    /// reliably across platforms.
    pub clipboard: Option<Pixmap>,
    /// Where the clipboard contents came from, so a paste lands in place.
    pub clipboard_origin: (i64, i64),

    pub dialog: Option<Dialog>,
    pub status_text: String,
    pub error_text: Option<String>,
    /// Which tab is open in each of the dock's three groups.
    pub color_tab: crate::dock::ColorTab,
    pub info_tab: crate::dock::InfoTab,
    pub layer_tab: crate::dock::LayerTab,
    /// Which colour channels reach the screen. Display only.
    pub channels: crate::dock::ChannelView,
    /// Seeds the current stroke's brush jitter. Kept so the committed
    /// command reproduces exactly the dabs the live preview showed.
    pub stroke_seed: u64,
    /// Handed out one per stroke.
    seed_counter: u64,
    /// The cached brush sample, with the brush and swatch size it was drawn
    /// for, so it is repainted only when one of those changes.
    pub brush_preview: Option<(sable_core::paint::Brush, (u32, u32), egui::TextureHandle)>,
    /// The pen gesture in progress, if any.
    pub pen: crate::pen::Pen,
    /// The anchor Direct Selection has picked, whose handles are shown.
    pub path_sel: Option<crate::pathedit::Target>,
    /// The last filter that was applied, for Filter > Last Filter (Ctrl+F).
    pub last_filter: Option<sable_core::filter::Filter>,
    /// A Direct Selection drag in progress.
    pub path_edit: Option<crate::pathedit::Edit>,
    /// Picker state for the dock's Color tab, so the hue survives a drag to
    /// pure black or white.
    pub dock_picker: crate::widgets::ColorPickerState,
    /// One grey thumbnail per colour channel, rebuilt with the composite.
    pub channel_thumbs: Vec<egui::TextureHandle>,
    channel_thumbs_rev: u64,
    pub show_about: bool,
    /// Set when the user asks to quit with unsaved work.
    pub confirm_quit: bool,
    pub pending_quit: bool,
    /// Set when something off-frame needs the canvas redrawn.
    pub req_repaint: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
        let theme = Theme::default();
        theme.apply(&cc.egui_ctx);
        let doc = Document::new(1280, 800, Some(Rgba::WHITE)).expect("a valid default size");
        let mut app = Self::bare(doc, theme);
        app.build_checker(&cc.egui_ctx);
        if let Some(p) = initial {
            app.open_path(p);
        }
        app
    }

    /// Builds the application state without touching egui.
    ///
    /// Everything except texture upload lives here, which lets the editing
    /// flow — commands, history, saving, cropping — be tested without a
    /// window or a GPU.
    pub fn bare(doc: Document, theme: Theme) -> Self {
        Self {
            history: History::new(&doc),
            doc,
            path: None,
            modified: false,
            tool: Tool::Brush,
            opts: ToolOptions::default(),
            theme,
            view: View::default(),
            texture: None,
            checker: None,
            thumbs: std::collections::HashMap::new(),
            thumbs_rev: u64::MAX,
            doc_rev: 0,
            texture_dirty: true,
            texture_channels: crate::dock::ChannelView::default(),
            texture_nearest: false,
            drag: None,
            stroke: None,
            stroke_backup: None,
            history_source: 0,
            heal_source: None,
            pattern: None,
            show_rulers: true,
            toast: None,
            show_guides: true,
            snap_to_guides: true,
            guide_drag: None,
            liquify_warp: None,
            freeze_mask: Vec::new(),
            freeze_tex: None,
            freeze_dirty: false,
            crop: None,
            actions: Default::default(),
            renaming: None,
            comp_name: String::new(),
            region_name: String::new(),
            edit_region: None,
            region_drag: None,
            region_format: "png",
            show_regions: true,
            tabs: vec![None],
            current_tab: 0,
            confirm_close_tab: None,
            transform: None,
            point_session: None,
            magnetic: None,
            hover_doc: None,
            selection_outline: None,
            ants_phase: 0.0,
            first_frame: true,
            fonts: FontLibrary::load(),
            clipboard: None,
            clipboard_origin: (0, 0),
            dialog: None,
            status_text: "Ready".into(),
            error_text: None,
            color_tab: crate::dock::ColorTab::default(),
            info_tab: crate::dock::InfoTab::default(),
            layer_tab: crate::dock::LayerTab::default(),
            channels: crate::dock::ChannelView::default(),
            stroke_seed: 0,
            seed_counter: 0,
            brush_preview: None,
            pen: crate::pen::Pen::default(),
            path_sel: None,
            last_filter: None,
            path_edit: None,
            dock_picker: crate::widgets::ColorPickerState::default(),
            channel_thumbs: Vec::new(),
            channel_thumbs_rev: u64::MAX,
            show_about: false,
            confirm_quit: false,
            pending_quit: false,
            req_repaint: false,
        }
    }

    // --- document lifecycle ------------------------------------------------

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        format!("{}{} — Sable", name, if self.modified { "*" } else { "" })
    }

    pub fn new_document(&mut self, w: u32, h: u32, background: Option<Rgba>) {
        match Document::new(w, h, background) {
            Ok(d) => {
                self.begin_tab();
                self.doc = d;
                self.clear_freeze();
                self.heal_source = None;
                self.history.reset(&self.doc);
                self.history_source = 0;
                self.path = None;
                self.modified = false;
                self.after_document_replaced();
            }
            Err(e) => self.fail(format!("Could not create that document: {e}")),
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        // A Photoshop file may not survive the trip intact, and the person
        // should hear what changed rather than discover it later.
        let opened = if pio::is_psd_path(&path) {
            std::fs::read(&path)
                .map_err(pio::IoError::from)
                .and_then(|b| pio::photoshop::load(&b))
                .map(|(d, r)| (d, r.lines()))
        } else {
            pio::open_any(&path).map(|d| (d, Vec::new()))
        };

        match opened {
            Ok((d, notes)) => {
                self.begin_tab();
                self.doc = d;
                self.clear_freeze();
                self.heal_source = None;
                self.history.reset(&self.doc);
                self.history_source = 0;
                // A PSD is imported, not opened: saving should not quietly
                // write a Sable project over someone's Photoshop file, nor
                // write a PSD that has lost its text and effects.
                self.path = if pio::is_psd_path(&path) {
                    None
                } else {
                    Some(path.clone())
                };
                self.modified = pio::is_psd_path(&path);
                self.after_document_replaced();
                if notes.is_empty() {
                    self.status(format!("Opened {}", path.display()));
                } else {
                    self.status(format!("Imported {} — {}", path.display(), notes.join(" ")));
                }
            }
            Err(e) => self.fail(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Opens one of the built-in sample pictures in a new tab. It has no
    /// file behind it, so saving asks where to put it.
    pub fn open_sample(&mut self, name: &str) {
        let Some(doc) = sable_core::samples::sample(name) else {
            self.fail(format!("There is no sample called {name}"));
            return;
        };
        self.begin_tab();
        self.doc = doc;
        self.clear_freeze();
        self.heal_source = None;
        self.history.reset(&self.doc);
        self.history_source = 0;
        self.path = None;
        self.modified = false;
        self.after_document_replaced();
        self.status(format!("Opened the {name} sample"));
    }

    /// Adds an image file as a new layer in the current document.
    pub fn place_file(&mut self, path: PathBuf) {
        match pio::load_pixmap(&path) {
            Ok(px) => {
                // Scale to fit so a phone photo does not arrive 50 times the
                // size of the canvas with only a corner visible.
                let k = (self.doc.width as f32 / px.width() as f32)
                    .min(self.doc.height as f32 / px.height() as f32)
                    .min(1.0);
                let (w, h) = (
                    ((px.width() as f32 * k).round() as u32).max(1),
                    ((px.height() as f32 * k).round() as u32).max(1),
                );
                let scaled = match px.resized(w, h) {
                    Ok(s) => s,
                    Err(e) => return self.fail(format!("Could not place that image: {e}")),
                };
                let mut canvas = match Pixmap::new(self.doc.width, self.doc.height) {
                    Ok(c) => c,
                    Err(e) => return self.fail(format!("Could not place that image: {e}")),
                };
                canvas.draw_over(
                    &scaled,
                    (self.doc.width as i64 - w as i64) / 2,
                    (self.doc.height as i64 - h as i64) / 2,
                    1.0,
                );
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Placed")
                    .to_string();
                let above = self.doc.active;
                self.doc
                    .add_layer(Layer::new(LayerId(0), name, canvas), Some(above));
                self.commit_history("Place Image");
            }
            Err(e) => self.fail(format!("Could not read {}: {e}", path.display())),
        }
    }

    pub fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.save_to(p),
            None => self.save_as(),
        }
    }

    pub fn save_as(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Save As")
            .add_filter("Sable project", &["sable"])
            .add_filter("Photoshop", &["psd"])
            .add_filter("PNG", &["png"])
            .add_filter("JPEG", &["jpg", "jpeg"])
            .add_filter("WebP", &["webp"])
            .add_filter("TIFF", &["tif", "tiff"])
            .add_filter("BMP", &["bmp"])
            .set_file_name(
                self.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("untitled.sable"),
            );
        if let Some(mut p) = dialog.save_file() {
            // A path with no extension would have no format; default to the
            // project format rather than failing after the user chose a name.
            if p.extension().is_none() {
                p.set_extension("sable");
            }
            self.save_to(p);
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        match pio::save_any(&self.doc, &path, self.opts.matte) {
            Ok(()) => {
                let flat = !pio::is_project_path(&path);
                // Exporting a flat image is not "saving the project": keep the
                // modified flag so the layered work is not lost by mistake.
                if !flat {
                    self.path = Some(path.clone());
                    self.modified = false;
                }
                self.status(format!(
                    "{} {}",
                    if flat { "Exported to" } else { "Saved" },
                    path.display()
                ));
            }
            Err(e) => self.fail(format!("Could not save {}: {e}", path.display())),
        }
    }

    pub fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Open")
            .add_filter("Images and projects", pio::OPENABLE_EXTENSIONS)
            .add_filter("Photoshop", &["psd"])
            .pick_file()
        {
            self.open_path(p);
        }
    }

    pub(crate) fn after_document_replaced(&mut self) {
        self.crop = None;
        self.transform = None;
        self.point_session = None;
        self.magnetic = None;
        self.drag = None;
        self.stroke = None;
        self.stroke_backup = None;
        self.first_frame = true;
        self.mark_dirty();
    }

    // --- running commands --------------------------------------------------

    /// Runs a command, records it in history and refreshes the view.
    /// Filter > Last Filter: runs the previous filter again, same settings.
    pub fn delete_selected_anchor(&mut self) {
        let (Some(t), Some(i)) = (self.path_sel, self.doc.active_path) else {
            return;
        };
        let Some(path) = self.doc.paths.get(i) else {
            return;
        };
        let edited = crate::pathedit::without_anchor(path, t);
        self.path_sel = None;
        self.run(Command::SetPath {
            index: i,
            path: edited,
        });
    }

    pub fn repeat_last_filter(&mut self) {
        match self.last_filter {
            Some(filter) => self.run(Command::ApplyFilter { filter }),
            None => self.fail("No filter has been applied yet".into()),
        }
    }

    /// Image > Auto Contrast: stretches the tonal range, clipping 0.1% at each end.
    pub fn auto_contrast(&mut self) {
        let Ok(flat) = self.doc.composite() else {
            return;
        };
        match sable_core::prelude::Histogram::of(&flat).auto_levels(0.001) {
            Some(adjustment) => self.run(Command::Adjust { adjustment }),
            None => self.fail("Auto Contrast: the tones already fill the range".into()),
        }
    }

    /// Image > Trim: crops away the border that matches the corner pixel.
    pub fn trim(&mut self) {
        match self.doc.content_bounds() {
            Some(rect) => self.run(Command::Crop { rect }),
            None => self.fail("Trim: the image is one flat colour".into()),
        }
    }

    pub fn run(&mut self, cmd: Command) {
        let undoable = cmd.is_undoable();
        let label = cmd.label();
        let recorded = (undoable && self.actions.recording.is_some())
            .then(|| crate::actions::generalize(&cmd, &self.doc));
        let filter = match &cmd {
            Command::ApplyFilter { filter } => Some(*filter),
            _ => None,
        };
        match cmd.apply(&mut self.doc) {
            Ok(()) => {
                if filter.is_some() {
                    self.last_filter = filter;
                }
                if undoable {
                    self.history.push(label.clone(), &self.doc);
                    self.modified = true;
                }
                if let (Some(c), Some(rec)) = (recorded, self.actions.recording.as_mut()) {
                    rec.push(c);
                }
                // Only edits are worth announcing; moving between layers is
                // already visible in the panel.
                if undoable {
                    self.status(label);
                } else {
                    self.status_quiet(label);
                }
                self.mark_dirty();
            }
            Err(e) => {
                // A failed command may have changed nothing, but restoring the
                // last snapshot is the one guaranteed-consistent recovery.
                if let Some(d) = self.history.jump_to(self.history.cursor()) {
                    self.doc = d;
                }
                self.fail(format!("{label}: {e}"));
                self.mark_dirty();
            }
        }
    }

    /// Records a change made directly on the document (rather than through a
    /// command) in the history.
    pub fn commit_history(&mut self, label: &str) {
        self.history.push(label, &self.doc);
        self.modified = true;
        self.status(label.to_string());
        self.mark_dirty();
    }

    pub fn undo(&mut self) {
        if let Some(d) = self.history.undo() {
            self.doc = d;
            self.modified = true;
            self.status("Undo".into());
            self.mark_dirty();
        } else {
            self.status("Nothing to undo".into());
        }
    }

    pub fn redo(&mut self) {
        if let Some(d) = self.history.redo() {
            self.doc = d;
            self.modified = true;
            self.status("Redo".into());
            self.mark_dirty();
        } else {
            self.status("Nothing to redo".into());
        }
    }

    pub fn jump_history(&mut self, index: usize) {
        if let Some(d) = self.history.jump_to(index) {
            self.doc = d;
            self.mark_dirty();
        }
    }

    // --- view bookkeeping --------------------------------------------------

    pub fn mark_dirty(&mut self) {
        self.texture_dirty = true;
        self.doc_rev = self.doc_rev.wrapping_add(1);
        self.selection_outline = self
            .doc
            .selection
            .as_ref()
            .and_then(|m| selection_outline(m, OUTLINE_CAP));
    }

    pub fn sync_texture(&mut self, ctx: &egui::Context) {
        let want_nearest = self.view.zoom >= 2.0;
        // The channel filter is part of what the texture shows, so it belongs
        // in the cache key: without it, hiding a channel changed nothing on
        // screen until some other edit happened to dirty the texture.
        if !self.texture_dirty
            && self.texture.is_some()
            && want_nearest == self.texture_nearest
            && self.channels == self.texture_channels
        {
            return;
        }
        let mut flat = match self.doc.composite() {
            Ok(f) => f,
            Err(e) => {
                self.fail(format!("Could not draw the image: {e}"));
                return;
            }
        };
        // Channel filtering is a view, not an edit: it happens here, on the
        // way to the texture, and never touches the document.
        self.channels.apply(&mut flat);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [flat.width() as usize, flat.height() as usize],
            flat.data(),
        );
        let options = texture_options(self.view.zoom);
        match &mut self.texture {
            Some(t) => t.set(image, options),
            None => self.texture = Some(ctx.load_texture("canvas", image, options)),
        }
        self.texture_dirty = false;
        self.texture_nearest = want_nearest;
        self.texture_channels = self.channels;
    }

    fn build_checker(&mut self, ctx: &egui::Context) {
        // A 2x2 texture tiled with repeat wrapping draws the whole
        // transparency checkerboard in one quad.
        let (a, b) = match self.theme {
            Theme::ProLight | Theme::ProLightGray | Theme::Classic => {
                ([255u8, 255, 255, 255], [214u8, 214, 218, 255])
            }
            _ => ([108u8, 108, 112, 255], [78u8, 78, 82, 255]),
        };
        let mut px = Vec::with_capacity(16);
        px.extend_from_slice(&a);
        px.extend_from_slice(&b);
        px.extend_from_slice(&b);
        px.extend_from_slice(&a);
        let image = egui::ColorImage::from_rgba_unmultiplied([2, 2], &px);
        self.checker =
            Some(ctx.load_texture("checker", image, egui::TextureOptions::NEAREST_REPEAT));
    }

    pub fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        self.theme = theme;
        theme.apply(ctx);
        self.build_checker(ctx);
    }

    /// The histogram the Curves dialog draws behind the curve: red, green,
    /// blue and luma. Built only for that dialog, since it costs a composite.
    pub fn histogram_for_dialog(&self, dialog: &Dialog) -> Option<[[u32; 256]; 4]> {
        if !matches!(
            dialog,
            Dialog::Adjust {
                adjustment: Adjustment::Curves { .. },
                ..
            }
        ) {
            return None;
        }
        let layer = self.doc.active_layer().ok()?;
        let h = Histogram::of(&layer.pixels);
        Some([h.red, h.green, h.blue, h.luma])
    }

    pub fn font_families(&self) -> Vec<String> {
        self.fonts.family_names().map(|s| s.to_string()).collect()
    }

    /// The topmost visible live-text layer whose inked area contains `p`.
    pub fn text_layer_at(&self, p: (f32, f32)) -> Option<LayerId> {
        let (px, py) = (p.0.floor() as i64, p.1.floor() as i64);
        self.doc.layers.iter().rev().find_map(|l| {
            if !l.visible || l.text.is_none() {
                return None;
            }
            let (w, h) = (l.pixels.width() as i64, l.pixels.height() as i64);
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1i64, -1i64);
            for y in 0..h {
                for x in 0..w {
                    if l.pixels.get(x, y).a > 0 {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                    }
                }
            }
            (px >= x0 && px <= x1 && py >= y0 && py <= y1).then_some(l.id)
        })
    }

    /// Opens the Type dialog on an existing live text layer.
    pub fn edit_text_layer(&mut self, id: LayerId) {
        let Some(at) = self.load_text_settings(id) else {
            return;
        };
        self.run(Command::SelectLayer { layer: id });
        self.tool = Tool::Type;
        self.dialog = Some(Dialog::edit_text(at, id));
    }

    /// Loads a text layer's words and look into the Type options, so the
    /// dialog opens showing what is already there.
    pub fn load_text_settings(&mut self, id: LayerId) -> Option<(f32, f32)> {
        let t = self.doc.layer(id).ok()?.text.clone()?;
        self.opts.text = t.spec;
        self.opts.font_family = t.font;
        Some(t.anchor)
    }

    /// Rasterises the current text settings. With `layer: None` they become a
    /// new live text layer; with `Some`, that layer is re-set in place.
    pub fn place_text(&mut self, at: (f32, f32), layer: Option<LayerId>) {
        let spec = self.opts.text_spec();
        if spec.text.trim().is_empty() {
            self.status("Nothing to set".into());
            return;
        }
        let family = if self.opts.font_family.is_empty() {
            self.fonts.default_family().to_string()
        } else {
            self.opts.font_family.clone()
        };
        let bytes = self.fonts.bytes(&family);
        match sable_core::text::render(&bytes, &spec) {
            Ok((pixels, offset)) => {
                let origin = (
                    (at.0 + offset.0).round() as i64,
                    (at.1 + offset.1).round() as i64,
                );
                self.run(Command::SetText {
                    layer,
                    text: sable_core::text::TextLayer {
                        spec,
                        font: family,
                        anchor: at,
                        origin,
                    },
                    pixels,
                });
            }
            Err(e) => self.fail(format!("Could not set that text: {e}")),
        }
    }

    // --- clipboard ---------------------------------------------------------

    pub fn copy(&mut self) {
        match self.doc.copy_selection() {
            Ok((patch, from)) => {
                let what = if self.doc.selection.is_some() {
                    "selection"
                } else {
                    "layer"
                };
                self.clipboard = Some(patch);
                self.clipboard_origin = (from.x, from.y);
                self.status(format!("Copied the {what}"));
            }
            Err(e) => self.fail(format!("Copy: {e}")),
        }
    }

    pub fn cut(&mut self) {
        if self.doc.selection.is_none() {
            self.fail("Select an area to cut".into());
            return;
        }
        self.copy();
        if self.clipboard.is_some() {
            self.run(Command::Clear);
        }
    }

    pub fn paste(&mut self) {
        let Some(patch) = self.clipboard.clone() else {
            self.status("Nothing copied yet".into());
            return;
        };
        let at = self.clipboard_origin;
        self.run(Command::PlaceImage {
            pixels: patch,
            at,
            name: "Pasted".into(),
        });
    }

    /// Rebuilds the layer thumbnails if the document has changed since they
    /// were made. Called from the Layers panel, so it costs nothing when the
    /// panel is hidden.
    pub fn sync_thumbnails(&mut self, ctx: &egui::Context) {
        if self.thumbs_rev == self.doc_rev {
            return;
        }
        // A document with a great many layers would spend longer on previews
        // than on the picture; past this the rest simply show no thumbnail.
        const MAX_THUMBS: usize = 64;
        self.thumbs.clear();
        for layer in self.doc.layers.iter().take(MAX_THUMBS) {
            let Ok(small) = layer.rendered().thumbnail(THUMB_SIDE) else {
                continue;
            };
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [small.width() as usize, small.height() as usize],
                small.data(),
            );
            let tex = ctx.load_texture(
                format!("thumb{}", layer.id.0),
                image,
                egui::TextureOptions::LINEAR,
            );
            self.thumbs.insert(layer.id, tex);
        }
        self.thumbs_rev = self.doc_rev;
        self.sync_channel_thumbnails(ctx);
    }

    /// One small grey preview per colour channel, for the Channels tab.
    fn sync_channel_thumbnails(&mut self, ctx: &egui::Context) {
        if self.channel_thumbs_rev == self.doc_rev {
            return;
        }
        let Ok(flat) = self.doc.composite() else {
            return;
        };
        let Ok(small) = flat.thumbnail(THUMB_SIDE) else {
            return;
        };
        self.channel_thumbs.clear();
        for channel in crate::dock::Channel::ALL {
            let grey = channel.grey_of(&small);
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [grey.width() as usize, grey.height() as usize],
                grey.data(),
            );
            self.channel_thumbs.push(ctx.load_texture(
                format!("channel{}", channel.label()),
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        self.channel_thumbs_rev = self.doc_rev;
    }

    /// Updates the status bar without a toast, for things the interface
    /// already shows plainly (the active tool, the brush size).
    pub fn status_quiet(&mut self, text: String) {
        self.status_text = text;
        self.error_text = None;
    }

    pub fn status(&mut self, text: String) {
        self.toast = Some(Toast {
            text: text.clone(),
            error: false,
            since: std::time::Instant::now(),
        });
        self.status_text = text;
        self.error_text = None;
    }

    pub fn fail(&mut self, text: String) {
        log::warn!("{text}");
        self.toast = Some(Toast {
            text: text.clone(),
            error: true,
            since: std::time::Instant::now(),
        });
        self.status_text = text.clone();
        self.error_text = Some(text);
    }

    // --- tool support ------------------------------------------------------

    /// Modifier keys choose how a new selection combines with the old one, as
    /// they do in Photoshop: Shift adds, Alt subtracts, both intersect.
    pub fn selection_op(&self, m: egui::Modifiers) -> SelectionOp {
        match (m.shift, m.alt) {
            (true, true) => SelectionOp::Intersect,
            (true, false) => SelectionOp::Add,
            (false, true) => SelectionOp::Subtract,
            _ => self.opts.selection_op,
        }
    }

    /// Applies the options bar's feather value to a selection just made.
    pub fn apply_pending_feather(&mut self) {
        if self.opts.feather > 0 && self.doc.selection.is_some() {
            self.run(Command::FeatherSelection {
                radius: self.opts.feather,
            });
        }
    }

    /// True when the active layer can be painted on, with a message when not.
    pub fn check_layer_editable(&mut self) -> bool {
        match self.doc.active_layer() {
            Err(e) => {
                self.fail(format!("{e}"));
                false
            }
            Ok(l) if l.locked => {
                self.fail(format!("{} is locked", l.name));
                false
            }
            Ok(l) if !l.visible => {
                self.fail(format!("{} is hidden", l.name));
                false
            }
            Ok(_) => true,
        }
    }

    pub fn pick_color(&mut self, x: i64, y: i64, to_background: bool) {
        let Ok(flat) = self.doc.composite() else {
            return;
        };
        if !flat.contains(x, y) {
            return;
        }
        let c = flat.get(x, y);
        if c.a == 0 {
            self.status("Nothing to pick there".into());
            return;
        }
        let picked = Rgba::rgb(c.r, c.g, c.b);
        if to_background {
            self.opts.background = picked;
        } else {
            self.opts.foreground = picked;
        }
        self.status(format!("Picked {}", picked.to_hex()));
    }

    pub fn move_active_layer(&mut self, dx: i64, dy: i64) {
        self.run(Command::MoveLayer { dx, dy });
    }

    /// Re-renders the stroke in progress so painting is visible while the
    /// pointer is down.
    pub fn preview_stroke(&mut self) {
        let Some(stroke) = &self.stroke else { return };
        if self.stroke_backup.is_none() {
            match self.doc.active_layer() {
                Ok(l) => self.stroke_backup = Some(l.pixels.clone()),
                Err(_) => return,
            }
        }
        let backup = self.stroke_backup.clone().expect("just set");
        if stroke.commit_from(&mut self.doc, &backup).is_ok() {
            self.texture_dirty = true;
        }
    }

    /// The active layer as it was at history step `history_source`, for the
    /// History Brush to paint back from.
    /// Edit > Define Pattern: the active layer's pixels inside the selection's
    /// bounding box become the tile the Pattern Stamp paints.
    pub fn define_pattern(&mut self) -> Result<(), String> {
        let b = self
            .doc
            .selection
            .as_ref()
            .and_then(|m| m.bounds())
            .ok_or("Select the area to use as a pattern first")?;
        let layer = self.doc.active_layer().map_err(|e| e.to_string())?;
        let mut tile = Pixmap::new(b.w.max(1), b.h.max(1)).map_err(|e| e.to_string())?;
        for y in 0..b.h as i64 {
            for x in 0..b.w as i64 {
                tile.set(x, y, layer.pixels.get_clamped(b.x + x, b.y + y));
            }
        }
        self.pattern = Some(tile);
        self.status(format!("Pattern defined ({} x {} px)", b.w, b.h));
        Ok(())
    }

    pub fn history_brush_source(&self) -> Result<Pixmap, String> {
        let id = self.doc.active;
        let state = self
            .history
            .peek(self.history_source)
            .ok_or("That history state is gone; mark another one")?;
        let layer = state
            .layer(id)
            .map_err(|_| "The layer did not exist in the marked history state".to_string())?;
        if layer.pixels.width() != self.doc.width || layer.pixels.height() != self.doc.height {
            return Err("The marked state has a different canvas size".into());
        }
        Ok(layer.pixels.clone())
    }

    /// Pushes the live Liquify field onto the layer, from the pixels it had
    /// before the drag began.
    pub fn preview_liquify(&mut self) {
        let (Some(warp), Some(backup)) = (&self.liquify_warp, &self.stroke_backup) else {
            return;
        };
        let out = warp.apply(backup);
        if let Ok(layer) = self.doc.active_layer_mut() {
            layer.pixels = out;
            self.texture_dirty = true;
        }
    }

    /// Starts a live Liquify gesture.
    pub fn begin_liquify(&mut self) {
        if let Ok(l) = self.doc.active_layer() {
            self.stroke_backup = Some(l.pixels.clone());
            let mut warp = sable_core::liquify::Warp::new(self.doc.width, self.doc.height);
            warp.freeze(&self.freeze_mask);
            self.liquify_warp = Some(warp);
        }
    }

    /// Paints the Freeze Mask along one segment of a drag, with a soft edge.
    /// `Thaw` lifts protection instead.
    pub fn paint_freeze(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (w, h) = (self.doc.width as usize, self.doc.height as usize);
        if self.freeze_mask.len() != w * h {
            self.freeze_mask = vec![0; w * h];
        }
        let radius = (self.opts.liquify_size / 2.0).max(1.0);
        let thaw = self.opts.liquify_freeze == crate::tools::FreezeBrush::Thaw;
        let len = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        let steps = (len / (radius / 4.0).max(0.5)).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (cx, cy) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            let x0 = ((cx - radius).floor().max(0.0)) as usize;
            let x1 = ((cx + radius).ceil().min(w as f32 - 1.0)).max(0.0) as usize;
            let y0 = ((cy - radius).floor().max(0.0)) as usize;
            let y1 = ((cy + radius).ceil().min(h as f32 - 1.0)).max(0.0) as usize;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    if d >= radius {
                        continue;
                    }
                    // Solid through the middle, easing off at the rim.
                    let v = ((1.0 - d / radius) * 2.0).min(1.0) * 255.0;
                    let slot = &mut self.freeze_mask[y * w + x];
                    *slot = if thaw {
                        slot.saturating_sub(v as u8)
                    } else {
                        (*slot).max(v as u8)
                    };
                }
            }
        }
        self.freeze_dirty = true;
    }

    pub fn clear_freeze(&mut self) {
        self.freeze_mask.clear();
        self.freeze_dirty = true;
    }

    /// The mask to send with a Liquify command: empty when nothing is frozen,
    /// so unfrozen edits stay as small as they were.
    pub fn frozen_for_command(&self) -> Vec<u8> {
        let right_size = self.freeze_mask.len() == (self.doc.width * self.doc.height) as usize;
        if right_size && self.freeze_mask.iter().any(|v| *v > 0) {
            self.freeze_mask.clone()
        } else {
            Vec::new()
        }
    }

    /// Applies one segment of a Liquify drag to the live field.
    pub fn liquify_segment(&mut self, from: (f32, f32), to: (f32, f32)) {
        if self.opts.liquify_freeze != crate::tools::FreezeBrush::Off {
            self.paint_freeze(from, to);
            return;
        }
        let stroke = self.liquify_stroke(&[from, to]);
        if let Some(w) = &mut self.liquify_warp {
            w.stroke(&stroke);
        }
        self.preview_liquify();
    }

    /// The engine stroke for the current options along `points`.
    pub fn liquify_stroke(&self, points: &[(f32, f32)]) -> sable_core::liquify::Stroke {
        sable_core::liquify::Stroke {
            mode: self.opts.liquify_mode,
            points: points.to_vec(),
            radius: (self.opts.liquify_size / 2.0).max(1.0),
            strength: self.opts.liquify_pressure,
            steps: 1,
        }
    }

    /// Throws away a Liquify gesture's preview.
    pub fn discard_liquify(&mut self) {
        if let (Some(backup), Ok(layer)) = (self.stroke_backup.take(), self.doc.active_layer_mut())
        {
            layer.pixels = backup;
        }
        self.liquify_warp = None;
    }

    /// Throws away the live stroke so the real command can apply from the
    /// original pixels.
    pub fn discard_stroke_preview(&mut self) {
        if let (Some(backup), Ok(layer)) = (self.stroke_backup.take(), self.doc.active_layer_mut())
        {
            layer.pixels = backup;
        }
        self.stroke = None;
    }

    /// Starts a Free Transform on the active layer, or on the selection.
    pub fn begin_transform(&mut self) {
        if self.transform.is_some() {
            return;
        }
        if !self.check_layer_editable() {
            return;
        }
        let Ok(layer) = self.doc.active_layer() else {
            return;
        };
        let before = layer.pixels.clone();
        // Transform the selection when there is one, otherwise the layer's
        // own content: a box around the whole canvas would be useless.
        let bounds = match self.doc.selection.as_ref().and_then(|m| m.bounds()) {
            Some(b) => b,
            None => content_bounds(&before).unwrap_or_else(|| self.doc.bounds()),
        };
        let pivot = (
            bounds.x as f32 + bounds.w as f32 / 2.0,
            bounds.y as f32 + bounds.h as f32 / 2.0,
        );
        let t = sable_core::transform::Transform {
            pivot,
            ..Default::default()
        };
        self.transform = Some(TransformSession {
            transform: t,
            before,
            bounds,
            grab: None,
            grab_start: (0.0, 0.0),
            grab_transform: t,
        });
        self.status(
            "Drag a handle to scale, drag outside a corner to rotate. Enter applies.".into(),
        );
    }

    /// Re-renders the transform preview from the untouched snapshot.
    pub fn preview_transform(&mut self) {
        let Some(session) = &self.transform else {
            return;
        };
        let (t, before) = (session.transform, session.before.clone());
        if let Ok(layer) = self.doc.active_layer_mut() {
            layer.pixels = before;
        }
        let _ = Command::TransformLayer { transform: t }.apply(&mut self.doc);
        self.texture_dirty = true;
    }

    pub fn confirm_transform(&mut self) {
        let Some(session) = self.transform.take() else {
            return;
        };
        // Put the layer back, then let the command do it once, for history.
        if let Ok(layer) = self.doc.active_layer_mut() {
            layer.pixels = session.before;
        }
        if session.transform.is_identity() {
            self.mark_dirty();
            self.status("Transform cancelled".into());
            return;
        }
        self.run(Command::TransformLayer {
            transform: session.transform,
        });
    }

    pub fn cancel_transform(&mut self) {
        let Some(session) = self.transform.take() else {
            return;
        };
        if let Ok(layer) = self.doc.active_layer_mut() {
            layer.pixels = session.before;
        }
        self.mark_dirty();
        self.status("Transform cancelled".into());
    }

    pub fn confirm_crop(&mut self) {
        if let Some(rect) = self.crop.take() {
            self.run(Command::Crop { rect });
            self.view
                .center_on_document(self.doc.width, self.doc.height);
        }
    }

    pub fn export_as(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Export As")
            .add_filter("PNG", &["png"])
            .add_filter("JPEG", &["jpg", "jpeg"])
            .add_filter("WebP", &["webp"])
            .add_filter("TIFF", &["tif", "tiff"])
            .add_filter("BMP", &["bmp"])
            .set_file_name("export.png");
        let Some(path) = dialog.save_file() else {
            return;
        };
        let Some(format) = pio::ExportFormat::from_path(&path) else {
            self.fail(format!(
                "{} is not a format Sable can write",
                path.display()
            ));
            return;
        };
        let format = match format {
            pio::ExportFormat::Jpeg(_) => pio::ExportFormat::Jpeg(self.opts.jpeg_quality),
            other => other,
        };
        match pio::export_document(&self.doc, &path, format, self.opts.matte) {
            Ok(()) => self.status(format!("Exported to {}", path.display())),
            Err(e) => self.fail(format!("Could not export: {e}")),
        }
    }
}

// --- egui application ------------------------------------------------------

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));

        // The marching ants need a repaint even when nothing else changes.
        if self.doc.selection.is_some() {
            self.ants_phase = (self.ants_phase + 0.35) % 8.0;
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);

        self.menu_bar(ctx, frame);
        self.options_bar(ctx);
        self.tab_bar(ctx);
        self.tool_palette(ctx);
        self.side_panels(ctx);
        self.status_bar(ctx);
        crate::dialogs::show(self, ctx);
        self.about_window(ctx);
        self.toast_ui(ctx);
        self.quit_confirmation(ctx);
        self.close_tab_prompt(ctx);
        self.actions_window(ctx);
        self.batch_window(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| self.canvas_ui(ui));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        log::info!("Sable closing");
    }
}

impl App {
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let Some(path) = file.path else { continue };
            // An empty document is replaced; otherwise the file comes in as a
            // layer, which is what dragging onto an open image should mean.
            if self.path.is_none() && !self.modified {
                self.open_path(path);
            } else {
                self.place_file(path);
            }
        }
    }

    /// `p` pulled onto a guide when snapping is on and the guides are shown.
    /// The reach is a fixed number of screen pixels, so it tightens as you
    /// zoom in and loosens as you zoom out.
    pub fn snapped(&self, p: (f32, f32)) -> (f32, f32) {
        if !(self.snap_to_guides && self.show_guides) || self.doc.guides.is_empty() {
            return p;
        }
        self.doc
            .snap_point(p, crate::guides::SNAP_RADIUS / self.view.zoom.max(0.0001))
    }

    /// A fresh seed for the next stroke's brush jitter.
    pub fn next_stroke_seed(&mut self) -> u64 {
        self.seed_counter = self.seed_counter.wrapping_add(1);
        // Mix in the document revision so two strokes in one session, and the
        // same stroke in two sessions, do not land on the same pattern.
        self.stroke_seed = self.seed_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ self.doc_rev.wrapping_mul(0xD1B5_4A32_D192_ED03);
        self.stroke_seed
    }

    /// Shows one colour channel on its own and brings the tab forward, so
    /// the shortcut and the panel never disagree about what is displayed.
    pub fn show_channel(&mut self, channel: crate::dock::Channel) {
        use crate::dock::Channel;
        self.channels = crate::dock::ChannelView {
            red: channel == Channel::Red,
            green: channel == Channel::Green,
            blue: channel == Channel::Blue,
        };
        self.layer_tab = crate::dock::LayerTab::Channels;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // A dialog owns the keyboard while it is open.
        if self.dialog.is_some() || self.show_about || self.confirm_quit {
            return;
        }
        // Typing in a text field must not change tools. Ask egui whether a
        // widget actually wants keyboard input: merely having focus is not
        // enough, because clicking the canvas or a tool button focuses it and
        // that would silently disable every shortcut for the rest of the
        // session.
        if ctx.wants_keyboard_input() {
            return;
        }

        let (keys, modifiers) = ctx.input(|i| {
            let keys: Vec<egui::Key> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => Some(*key),
                    _ => None,
                })
                .collect();
            (keys, i.modifiers)
        });

        for key in keys {
            use egui::Key as K;
            let cmd = modifiers.command;
            let shift = modifiers.shift;
            match (cmd, shift, key) {
                // Photoshop's channel shortcuts: Ctrl+2 is the composite,
                // 3/4/5 each isolate one channel.
                // Enter finishes an open path, Esc throws the gesture away.
                // Both only apply while the pen is mid-gesture, so they do
                // not shadow the ordinary meaning of those keys.
                (false, false, K::Enter) if self.pen.is_active() => {
                    let event = self.pen.finish();
                    self.handle_pen_event(event);
                }
                (false, false, K::Escape) if self.pen.is_active() => self.pen.cancel(),
                (true, false, K::W) => self.request_close_tab(self.current_tab),
                (true, false, K::Tab) => self.next_tab(1),
                (true, true, K::Tab) => self.next_tab(-1),
                (true, false, K::Num2) => self.channels = crate::dock::ChannelView::default(),
                (true, false, K::Num3) => self.show_channel(crate::dock::Channel::Red),
                (true, false, K::Num4) => self.show_channel(crate::dock::Channel::Green),
                (true, false, K::Num5) => self.show_channel(crate::dock::Channel::Blue),
                (true, false, K::N) => self.dialog = Some(Dialog::new_image()),
                (true, false, K::O) => self.open_dialog(),
                (true, false, K::S) => self.save(),
                (true, true, K::S) => self.save_as(),
                (true, true, K::W) if modifiers.alt => self.export_as(),
                (true, false, K::F) => self.repeat_last_filter(),
                (false, false, K::Delete | K::Backspace)
                    if self.tool == Tool::PathSelect && self.path_sel.is_some() =>
                {
                    self.delete_selected_anchor();
                }
                (true, false, K::Z) => self.undo(),
                (true, true, K::Z) => self.redo(),
                (true, false, K::Y) => self.redo(),
                (true, false, K::A) => self.run(Command::SelectAll),
                (true, false, K::D) => self.run(Command::Deselect),
                (true, true, K::I) => self.run(Command::InvertSelection),
                // Photoshop's Ctrl+J: lift the selection onto its own layer,
                // or duplicate the layer when nothing is selected.
                (true, false, K::J) => {
                    if self.doc.selection.is_some() {
                        self.run(Command::LayerViaSelection { cut: false });
                    } else {
                        self.run(Command::DuplicateLayer { layer: None });
                    }
                }
                (true, true, K::J) => self.run(Command::LayerViaSelection { cut: true }),
                (true, true, K::E) if modifiers.alt => self.run(Command::StampVisible),
                (true, true, K::E) => self.run(Command::MergeVisible),
                (true, true, K::N) => self.run(Command::AddLayer { name: None }),
                (true, false, K::E) => self.run(Command::MergeDown { layer: None }),
                (true, true, K::F) => self.run(Command::Flatten),
                (true, false, K::L) => self.dialog = Some(Dialog::levels()),
                (true, false, K::M) => self.dialog = Some(Dialog::curves()),
                (true, false, K::T) => self.select_tool(Tool::Transform),
                (true, false, K::C) => self.copy(),
                (true, true, K::X) => self.select_tool(Tool::Liquify),
                (true, false, K::R) => self.show_rulers = !self.show_rulers,
                (true, false, K::Semicolon) => self.show_guides = !self.show_guides,
                (true, true, K::Semicolon) => self.snap_to_guides = !self.snap_to_guides,
                (false, true, K::F5) => self.run(Command::ContentAwareFill),
                (true, false, K::X) => self.cut(),
                (true, false, K::V) => self.paste(),
                (true, false, K::U) => self.dialog = Some(Dialog::hue_saturation()),
                (true, false, K::I) => self.run(Command::Adjust {
                    adjustment: Adjustment::Invert,
                }),
                (true, false, K::Plus | K::Equals) => self.zoom_by(1.25),
                (true, false, K::Minus) => self.zoom_by(1.0 / 1.25),
                (true, false, K::Num0) => self.first_frame = true, // re-fit next frame
                (true, false, K::Num1) => self.view.zoom = 1.0,
                (false, false, K::Delete | K::Backspace) if self.magnetic.is_some() => {
                    self.magnetic_undo_anchor()
                }
                (false, false, K::Delete | K::Backspace) => self.run(Command::Clear),
                (false, false, K::Enter) => {
                    // Whichever thing is waiting to be confirmed.
                    if self.transform.is_some() {
                        self.confirm_transform();
                    } else if self.point_session.is_some() {
                        self.confirm_point_session();
                    } else if self.magnetic.is_some() {
                        self.magnetic_finish(true);
                    } else {
                        self.confirm_crop();
                    }
                }
                (false, false, K::Escape) => {
                    if self.transform.is_some() {
                        self.cancel_transform();
                    } else if self.point_session.is_some() {
                        self.cancel_point_session();
                    } else if self.magnetic.is_some() {
                        self.cancel_magnetic();
                    } else if self.crop.take().is_some() {
                        self.status("Crop cancelled".into());
                    } else {
                        self.run(Command::Deselect);
                    }
                }
                (false, false, K::X) => self.opts.swap_colors(),
                (false, false, K::D) => self.opts.reset_colors(),
                (false, false, K::OpenBracket) => self.scale_brush(1.0 / 1.2),
                (false, false, K::CloseBracket) => self.scale_brush(1.2),
                (false, false, k) => {
                    if let Some(t) = tool_for_key(k, self.tool) {
                        self.select_tool(t);
                    }
                }
                _ => {}
            }
        }
    }

    /// Switches tool, tidying up whatever the previous one had in progress.
    ///
    /// Leaving a crop box or a half-finished transform on screen after the
    /// user has moved on to another tool is the kind of loose end that makes
    /// an editor feel unfinished.
    pub fn select_tool(&mut self, tool: Tool) {
        if self.tool == tool {
            return;
        }
        if self.tool == Tool::Transform && tool != Tool::Transform {
            self.cancel_transform();
        }
        if self.tool == Tool::Crop && tool != Tool::Crop {
            self.crop = None;
        }
        if self.point_session.is_some() {
            self.cancel_point_session();
        }
        if self.magnetic.is_some() {
            self.cancel_magnetic();
        }
        self.tool = tool;
        self.status_quiet(tool.hint().to_string());
        if tool == Tool::Transform {
            self.begin_transform();
        }
        if tool.uses_points() {
            self.begin_point_session(tool);
            // A refused session (a locked layer) leaves nothing to work on.
            if self.point_session.is_none() {
                self.tool = Tool::Move;
            }
        }
        if tool == Tool::MagneticLasso {
            self.begin_magnetic();
        }
        self.req_repaint = true;
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.view.zoom =
            (self.view.zoom * factor).clamp(crate::canvas::MIN_ZOOM, crate::canvas::MAX_ZOOM);
    }

    fn scale_brush(&mut self, factor: f32) {
        self.opts.brush.size = (self.opts.brush.size * factor).clamp(1.0, 500.0);
        self.status_quiet(format!("Brush {} px", self.opts.brush.size.round()));
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        egui::Window::new("About Sable")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.heading("Sable");
                ui.label(format!("Version {}", sable_core::VERSION));
                ui.add_space(6.0);
                ui.label("An open-source layered image editor, written in Rust.");
                ui.label("Dual-licensed under MIT or Apache-2.0.");
                ui.add_space(6.0);
                ui.label(format!(
                    "{} tools · {} blend modes · {} adjustments",
                    Tool::ALL.len(),
                    BlendMode::ALL.len(),
                    crate::dialogs::ADJUSTMENT_COUNT
                ));
            });
        self.show_about = open;
    }

    fn quit_confirmation(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("This document has changes that have not been saved.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save and quit").clicked() {
                        self.confirm_quit = false;
                        self.save();
                        if !self.modified {
                            self.pending_quit = true;
                        }
                    }
                    if ui.button("Discard and quit").clicked() {
                        self.confirm_quit = false;
                        self.pending_quit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_quit = false;
                    }
                });
            });
        if self.pending_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub fn request_quit(&mut self, ctx: &egui::Context) {
        if self.any_modified() {
            self.confirm_quit = true;
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// The longest side of a layer thumbnail, in pixels.
pub const THUMB_SIDE: u32 = 44;

/// The tight bounding box of a layer's non-transparent pixels.
///
/// Free Transform boxes this rather than the whole canvas, so the handles sit
/// around the artwork instead of around a mostly empty layer.
pub fn content_bounds(px: &Pixmap) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..px.height() {
        for x in 0..px.width() {
            if px.get(x as i64, y as i64).a > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == u32::MAX {
        None
    } else {
        Some(Rect::new(x0 as i64, y0 as i64, x1 - x0 + 1, y1 - y0 + 1))
    }
}

/// Matches an egui key against a tool's shortcut letter.
pub fn key_matches(key: egui::Key, letter: char) -> bool {
    key.name().eq_ignore_ascii_case(&letter.to_string())
}

/// The tool a bare key selects. Tools that share a letter (Dodge and Burn on
/// O) take turns: pressing the key again moves to the next one.
pub fn tool_for_key(key: egui::Key, current: Tool) -> Option<Tool> {
    let hits: Vec<Tool> = Tool::ALL
        .iter()
        .copied()
        .filter(|t| t.shortcut().is_some_and(|c| key_matches(key, c)))
        .collect();
    match hits.iter().position(|t| *t == current) {
        Some(i) => hits.get((i + 1) % hits.len()).copied(),
        None => hits.first().copied(),
    }
}

#[cfg(test)]
mod tests {

    /// Runs one frame with `key` pressed and the command modifier held.
    ///
    /// Driving the real window through XTEST cannot deliver modifiers without
    /// a window manager, so modified shortcuts are checked here instead,
    /// where the dispatch runs exactly as it does in the app.
    fn press_command(app: &mut App, key: egui::Key) {
        press_keys(app, key, true, false);
    }

    /// The same, with explicit Ctrl and Shift.
    fn press_keys(app: &mut App, key: egui::Key, ctrl: bool, shift: bool) {
        press_with(
            app,
            key,
            egui::Modifiers {
                command: ctrl,
                ctrl,
                shift,
                ..Default::default()
            },
        );
    }

    fn press_with(app: &mut App, key: egui::Key, modifiers: egui::Modifiers) {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.handle_shortcuts(ctx));
    }

    #[test]
    fn ctrl_j_lifts_the_selection_to_a_layer_or_duplicates_without_one() {
        let mut a = App::bare(
            sable_core::document::Document::new(16, 16, Some(Rgba::WHITE)).unwrap(),
            Theme::ProMedium,
        );
        press_command(&mut a, egui::Key::J);
        assert_eq!(a.doc.layers.len(), 2);
        assert!(
            a.doc.layers[1].name.ends_with("copy"),
            "no selection: duplicate"
        );
        a.run(Command::SelectAll);
        press_command(&mut a, egui::Key::J);
        assert_eq!(a.doc.layers.len(), 3);
        assert_eq!(a.doc.layers[2].name, "Layer via Copy");
        press_keys(&mut a, egui::Key::J, true, true);
        assert_eq!(a.doc.layers[3].name, "Layer via Cut");
    }

    #[test]
    fn merge_visible_and_stamp_visible_have_photoshops_shortcuts() {
        let mut a = App::bare(
            sable_core::document::Document::new(16, 16, Some(Rgba::WHITE)).unwrap(),
            Theme::ProMedium,
        );
        a.run(Command::AddLayer { name: None });
        let stamp_mods = egui::Modifiers {
            command: true,
            ctrl: true,
            shift: true,
            alt: true,
            ..Default::default()
        };
        press_with(&mut a, egui::Key::E, stamp_mods);
        assert_eq!(a.doc.layers.len(), 3, "stamp adds a layer");
        press_keys(&mut a, egui::Key::E, true, true);
        assert_eq!(a.doc.layers.len(), 1, "merge visible joins them all");
    }

    #[test]
    fn choosing_a_tool_or_resizing_the_brush_does_not_toast() {
        let mut a = app();
        a.select_tool(Tool::Lasso);
        a.scale_brush(1.2);
        assert!(a.toast.is_none(), "those are visible in the options bar");
        assert!(
            !a.status_text.is_empty(),
            "but the status bar still says it"
        );
    }

    #[test]
    fn selecting_a_layer_does_not_toast_but_an_edit_does() {
        let mut a = app();
        let id = a.doc.active;
        a.run(Command::SelectLayer { layer: id });
        assert!(a.toast.is_none());
        a.run(Command::Fill { color: Rgba::BLACK });
        assert_eq!(a.toast.as_ref().map(|t| t.text.as_str()), Some("Fill"));
    }

    #[test]
    fn messages_and_failures_raise_a_toast() {
        let mut a = app();
        a.status("Copied the layer".into());
        let t = a.toast.as_ref().expect("a status shows a toast");
        assert_eq!(t.text, "Copied the layer");
        assert!(!t.error);
        a.fail("Could not do that".into());
        let t = a.toast.as_ref().unwrap();
        assert!(t.error, "a failure is marked as one");
    }

    #[test]
    fn the_ruler_and_guide_shortcuts_toggle_their_switches() {
        let mut a = app();
        assert!(a.show_rulers && a.show_guides && a.snap_to_guides);
        press_keys(&mut a, egui::Key::R, true, false);
        assert!(!a.show_rulers, "Ctrl+R hides the rulers");
        press_keys(&mut a, egui::Key::R, true, false);
        assert!(a.show_rulers);
        press_keys(&mut a, egui::Key::Semicolon, true, false);
        assert!(!a.show_guides, "Ctrl+; hides guides");
        press_keys(&mut a, egui::Key::Semicolon, true, true);
        assert!(!a.snap_to_guides, "Shift+Ctrl+; turns snapping off");
    }

    #[test]
    fn shift_ctrl_x_opens_liquify_and_shift_f5_fills_the_selection() {
        let mut a = app();
        press_keys(&mut a, egui::Key::X, true, true);
        assert_eq!(a.tool, Tool::Liquify);

        a.run(Command::SelectRect {
            rect: Rect::new(4, 4, 8, 8),
            mode: SelectionOp::Replace,
        });
        a.doc.layers[0].pixels.set(6, 6, Rgba::rgb(255, 0, 0));
        let steps = a.history.len();
        press_keys(&mut a, egui::Key::F5, false, true);
        assert_eq!(a.history.len(), steps + 1, "the fill ran");
        assert_eq!(a.history.undo_label(), Some("Content-Aware Fill"));
    }

    #[test]
    fn the_channel_shortcuts_isolate_each_channel() {
        use crate::dock::Channel;
        for (key, channel) in [
            (egui::Key::Num3, Channel::Red),
            (egui::Key::Num4, Channel::Green),
            (egui::Key::Num5, Channel::Blue),
        ] {
            let mut app = app();
            press_command(&mut app, key);
            assert_eq!(
                app.channels.lone_channel(),
                Some(channel),
                "{key:?} should isolate {channel:?}"
            );
            assert_eq!(app.layer_tab, crate::dock::LayerTab::Channels);
        }
    }

    #[test]
    fn the_composite_shortcut_restores_every_channel() {
        let mut app = app();
        app.show_channel(crate::dock::Channel::Red);
        press_command(&mut app, egui::Key::Num2);
        assert!(app.channels.is_full_rgb());
    }

    #[test]
    fn isolating_a_channel_brings_its_tab_forward() {
        // The shortcut and the panel must not disagree about what is on
        // screen: pressing Ctrl+3 with the Layers tab open used to change the
        // canvas with nothing in the dock to explain why.
        let mut app = app();
        app.layer_tab = crate::dock::LayerTab::Layers;
        app.show_channel(crate::dock::Channel::Green);
        assert_eq!(app.layer_tab, crate::dock::LayerTab::Channels);
        assert_eq!(
            app.channels.lone_channel(),
            Some(crate::dock::Channel::Green)
        );
    }

    #[test]
    fn a_channel_view_does_not_touch_the_document() {
        let mut app = app();
        let before = app.doc.composite().unwrap().data().to_vec();
        app.show_channel(crate::dock::Channel::Red);
        let after = app.doc.composite().unwrap().data().to_vec();
        assert_eq!(before, after, "filtering is a view, not an edit");
    }

    #[test]
    fn changing_the_channel_view_rebuilds_the_texture() {
        // The regression this guards: the texture cache keyed only on
        // `texture_dirty`, so hiding a channel changed nothing on screen
        // until an unrelated edit happened to dirty it.
        let ctx = egui::Context::default();
        let mut app = app();
        app.sync_texture(&ctx);
        assert!(!app.texture_dirty);
        app.show_channel(crate::dock::Channel::Blue);
        assert_ne!(
            app.channels, app.texture_channels,
            "the cached texture should now be out of date"
        );
        app.sync_texture(&ctx);
        assert_eq!(app.channels, app.texture_channels);
    }
    use super::*;

    fn app() -> App {
        App::bare(
            Document::new(32, 24, Some(Rgba::WHITE)).unwrap(),
            Theme::ProMedium,
        )
    }

    #[test]
    fn direct_selection_moves_an_anchor_undoably() {
        use sable_core::path::{Anchor, Path, SubPath};
        let mut a = app();
        let mut path = Path::new("P");
        path.subpaths.push(SubPath::new(
            vec![Anchor::corner(5.0, 5.0), Anchor::corner(20.0, 5.0)],
            false,
        ));
        a.run(Command::AddPath { path });
        a.tool = Tool::PathSelect;

        a.begin_drag(Tool::PathSelect, (5.5, 5.5));
        a.continue_drag((9.5, 11.5), egui::Modifiers::NONE);
        a.finish_drag(egui::Modifiers::NONE);
        assert_eq!(a.doc.paths[0].subpaths[0].anchors[0].point, (9.0, 11.0));
        assert!(a.path_edit.is_none());

        a.undo();
        assert_eq!(a.doc.paths[0].subpaths[0].anchors[0].point, (5.0, 5.0));
    }

    #[test]
    fn a_direct_selection_press_on_empty_canvas_edits_nothing() {
        use sable_core::path::{Anchor, Path, SubPath};
        let mut a = app();
        let mut path = Path::new("P");
        path.subpaths
            .push(SubPath::new(vec![Anchor::corner(5.0, 5.0)], false));
        a.run(Command::AddPath { path });
        let before = a.history.len();
        a.begin_drag(Tool::PathSelect, (30.0, 20.0));
        a.continue_drag((31.0, 21.0), egui::Modifiers::NONE);
        a.finish_drag(egui::Modifiers::NONE);
        assert_eq!(a.history.len(), before);
    }

    #[test]
    fn last_filter_repeats_the_previous_filter_and_reports_when_there_is_none() {
        let mut a = app();
        a.repeat_last_filter();
        assert!(a.history.len() == 1, "nothing to repeat yet");
        a.run(Command::ApplyFilter {
            filter: sable_core::filter::Filter::Emboss,
        });
        let n = a.history.len();
        a.repeat_last_filter();
        assert_eq!(a.history.len(), n + 1);
    }

    #[test]
    fn trim_and_auto_contrast_report_instead_of_failing_on_flat_images() {
        let mut a = app();
        let n = a.history.len();
        a.trim();
        a.auto_contrast();
        assert_eq!(a.history.len(), n, "a flat white image has nothing to do");
    }

    #[test]
    fn trim_crops_to_the_content() {
        let mut a = app();
        a.doc.layers[0].pixels.set(4, 3, Rgba::BLACK);
        a.doc.layers[0].pixels.set(9, 7, Rgba::BLACK);
        a.trim();
        assert_eq!((a.doc.width, a.doc.height), (6, 5));
    }

    #[test]
    fn tool_shortcut_letters_map_to_real_keys() {
        for t in Tool::ALL {
            let Some(c) = t.shortcut() else { continue };
            let matched = egui::Key::ALL.iter().any(|k| key_matches(*k, c));
            assert!(matched, "{} has no matching key for {}", t.label(), c);
        }
    }

    #[test]
    fn a_shared_letter_cycles_between_its_tools() {
        use egui::Key;
        assert_eq!(tool_for_key(Key::O, Tool::Brush), Some(Tool::Dodge));
        assert_eq!(tool_for_key(Key::O, Tool::Dodge), Some(Tool::Burn));
        assert_eq!(tool_for_key(Key::O, Tool::Burn), Some(Tool::Dodge));
        assert_eq!(tool_for_key(Key::J, Tool::Brush), Some(Tool::SpotHeal));
        // The whole healing family hangs off J, in Photoshop's order.
        let mut t = Tool::SpotHeal;
        let mut order = Vec::new();
        for _ in 0..5 {
            t = tool_for_key(Key::J, t).unwrap();
            order.push(t);
        }
        assert_eq!(
            order,
            [
                Tool::HealBrush,
                Tool::Patch,
                Tool::ContentMove,
                Tool::RedEye,
                Tool::SpotHeal
            ]
        );
        // The erasers, the brushes and the stamps take turns the same way.
        assert_eq!(
            tool_for_key(Key::E, Tool::Eraser),
            Some(Tool::BackgroundEraser)
        );
        assert_eq!(
            tool_for_key(Key::E, Tool::BackgroundEraser),
            Some(Tool::MagicEraser)
        );
        assert_eq!(tool_for_key(Key::E, Tool::MagicEraser), Some(Tool::Eraser));
        assert_eq!(tool_for_key(Key::B, Tool::Brush), Some(Tool::MixerBrush));
        assert_eq!(
            tool_for_key(Key::S, Tool::CloneStamp),
            Some(Tool::PatternStamp)
        );
        assert_eq!(
            tool_for_key(Key::Y, Tool::HistoryBrush),
            Some(Tool::ArtHistoryBrush)
        );
        assert_eq!(tool_for_key(Key::Y, Tool::Brush), Some(Tool::HistoryBrush));
        assert_eq!(tool_for_key(Key::Num1, Tool::Brush), None);
    }

    #[test]
    fn key_matching_is_case_insensitive_and_exact() {
        assert!(key_matches(egui::Key::B, 'B'));
        assert!(key_matches(egui::Key::B, 'b'));
        assert!(!key_matches(egui::Key::B, 'V'));
    }

    #[test]
    fn a_new_app_is_unmodified_and_cannot_undo() {
        let a = app();
        assert!(!a.modified);
        assert!(!a.history.can_undo());
        assert_eq!(a.title(), "Untitled — Sable");
    }

    #[test]
    fn running_a_command_records_history_and_marks_the_file_modified() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        assert!(a.modified);
        assert!(a.history.can_undo());
        assert_eq!(a.history.undo_label(), Some("Fill"));
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::BLACK);
        assert!(a.title().ends_with("*— Sable") || a.title().contains('*'));
    }

    #[test]
    fn undo_and_redo_walk_the_document_back_and_forward() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.undo();
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::WHITE);
        a.redo();
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::BLACK);
    }

    #[test]
    fn undo_at_the_start_reports_rather_than_panicking() {
        let mut a = app();
        a.undo();
        assert_eq!(a.status_text, "Nothing to undo");
        a.redo();
        assert_eq!(a.status_text, "Nothing to redo");
    }

    #[test]
    fn a_failed_command_restores_the_last_good_state_and_reports() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        let before = a.doc.composite().unwrap();
        // Deleting the only layer must fail.
        a.run(Command::DeleteLayer { layer: None });
        assert!(a.error_text.is_some(), "the failure should be surfaced");
        assert_eq!(
            a.doc.composite().unwrap(),
            before,
            "the document must be intact"
        );
        assert_eq!(a.doc.layers.len(), 1);
    }

    #[test]
    fn a_locked_layer_blocks_painting_and_says_so() {
        let mut a = app();
        a.run(Command::SetLayerLocked {
            layer: None,
            locked: true,
        });
        assert!(!a.check_layer_editable());
        assert!(a.error_text.as_ref().unwrap().contains("locked"));
    }

    #[test]
    fn a_hidden_layer_blocks_painting_and_says_so() {
        let mut a = app();
        a.run(Command::SetLayerVisible {
            layer: None,
            visible: false,
        });
        assert!(!a.check_layer_editable());
        assert!(a.error_text.as_ref().unwrap().contains("hidden"));
    }

    #[test]
    fn modifier_keys_choose_how_a_selection_combines() {
        let a = app();
        let m = |shift, alt| egui::Modifiers {
            shift,
            alt,
            ..Default::default()
        };
        assert_eq!(a.selection_op(m(true, false)), SelectionOp::Add);
        assert_eq!(a.selection_op(m(false, true)), SelectionOp::Subtract);
        assert_eq!(a.selection_op(m(true, true)), SelectionOp::Intersect);
        assert_eq!(a.selection_op(m(false, false)), SelectionOp::Replace);
    }

    #[test]
    fn the_eyedropper_reads_the_composited_image() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(10, 120, 200),
        });
        a.pick_color(4, 4, false);
        assert_eq!(a.opts.foreground, Rgba::rgb(10, 120, 200));
        a.pick_color(4, 4, true);
        assert_eq!(a.opts.background, Rgba::rgb(10, 120, 200));
    }

    #[test]
    fn picking_outside_the_canvas_changes_nothing() {
        let mut a = app();
        let before = a.opts.foreground;
        a.pick_color(999, 999, false);
        assert_eq!(a.opts.foreground, before);
    }

    #[test]
    fn confirming_a_crop_resizes_and_clears_the_box() {
        let mut a = app();
        a.crop = Some(Rect::new(4, 4, 10, 8));
        a.confirm_crop();
        assert_eq!((a.doc.width, a.doc.height), (10, 8));
        assert!(a.crop.is_none());
    }

    #[test]
    fn confirming_with_no_crop_box_does_nothing() {
        let mut a = app();
        a.confirm_crop();
        assert_eq!((a.doc.width, a.doc.height), (32, 24));
    }

    #[test]
    fn a_stroke_preview_is_rolled_back_before_the_command_paints() {
        let mut a = app();
        let before = a.doc.active_layer().unwrap().pixels.clone();

        let mut stroke = sable_core::paint::Stroke::new(
            a.doc.width,
            a.doc.height,
            a.opts.brush,
            Rgba::BLACK,
            false,
        );
        stroke.add_point(16.0, 12.0, 1.0);
        a.stroke = Some(stroke);
        a.preview_stroke();
        assert_ne!(
            a.doc.active_layer().unwrap().pixels,
            before,
            "the preview should show"
        );

        a.discard_stroke_preview();
        assert_eq!(
            a.doc.active_layer().unwrap().pixels,
            before,
            "and roll back cleanly"
        );
        assert!(a.stroke.is_none());
    }

    #[test]
    fn painting_once_through_the_app_matches_painting_once_in_the_engine() {
        // Guards the double-paint bug: previewing then committing must not
        // lay down the stroke twice.
        let mut a = app();
        let before = a.doc.active_layer().unwrap().pixels.clone();
        let brush = Brush {
            size: 10.0,
            opacity: 0.5,
            ..Brush::default()
        };
        a.opts.brush = brush;
        a.opts.foreground = Rgba::BLACK;

        let mut stroke = sable_core::paint::Stroke::new(32, 24, brush, Rgba::BLACK, false);
        stroke.add_point(16.0, 12.0, 1.0);
        a.stroke = Some(stroke);
        a.preview_stroke();
        a.discard_stroke_preview();
        a.run(Command::Paint {
            points: vec![(16.0, 12.0, 1.0)],
            brush,
            color: Rgba::BLACK,
            mode: sable_core::paint::StrokeMode::Paint,
            clone_offset: (0, 0),
            tone_range: Default::default(),
            seed: 0,
        });
        let via_app = a.doc.active_layer().unwrap().pixels.clone();

        let mut plain = Document::new(32, 24, Some(Rgba::WHITE)).unwrap();
        let mut s2 = sable_core::paint::Stroke::new(32, 24, brush, Rgba::BLACK, false);
        s2.add_point(16.0, 12.0, 1.0);
        s2.commit(&mut plain).unwrap();

        assert_eq!(via_app, plain.layers[0].pixels);
        assert_ne!(via_app, before);
    }

    #[test]
    fn opening_a_missing_file_reports_instead_of_replacing_the_document() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.open_path(PathBuf::from("/definitely/not/here.png"));
        assert!(a.error_text.is_some());
        assert_eq!(
            a.doc.composite().unwrap().get(0, 0),
            Rgba::BLACK,
            "document kept"
        );
    }

    #[test]
    fn saving_a_project_clears_the_modified_flag_but_exporting_does_not() {
        let dir = std::env::temp_dir().join("sable-ui-tests");
        std::fs::create_dir_all(&dir).unwrap();

        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(3, 4, 5),
        });
        a.save_to(dir.join("x.sable"));
        assert!(!a.modified, "saving the project should clear it");
        assert!(a.path.is_some());

        a.run(Command::Fill { color: Rgba::BLACK });
        a.save_to(dir.join("x.png"));
        assert!(
            a.modified,
            "a flat export is not a save of the layered work"
        );
        assert_eq!(
            a.path.unwrap().extension().unwrap(),
            "sable",
            "the project path is kept"
        );
    }

    #[test]
    fn opening_a_saved_project_restores_it() {
        let dir = std::env::temp_dir().join("sable-ui-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("round.sable");

        let mut a = app();
        a.run(Command::AddLayer {
            name: Some("Art".into()),
        });
        a.run(Command::Fill {
            color: Rgba::rgb(222, 44, 11),
        });
        a.run(Command::SetLayerBlend {
            layer: None,
            blend: BlendMode::Multiply,
        });
        let expected = a.doc.composite().unwrap();
        a.save_to(path.clone());

        let mut b = app();
        b.open_path(path);
        assert!(b.error_text.is_none(), "{:?}", b.error_text);
        assert_eq!(b.doc.composite().unwrap(), expected);
        assert_eq!(b.doc.layers.len(), 2);
        assert!(
            !b.history.can_undo(),
            "a freshly opened file starts a new history"
        );
    }

    #[test]
    fn jumping_through_history_restores_each_state() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.run(Command::Adjust {
            adjustment: Adjustment::Invert,
        });
        a.jump_history(0);
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::WHITE);
        a.jump_history(2);
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::WHITE);
        a.jump_history(1);
        assert_eq!(a.doc.composite().unwrap().get(0, 0), Rgba::BLACK);
    }

    #[test]
    fn feather_is_applied_after_a_selection_when_the_option_is_set() {
        let mut a = app();
        a.opts.feather = 3;
        a.run(Command::SelectRect {
            rect: Rect::new(8, 6, 16, 12),
            mode: SelectionOp::Replace,
        });
        a.apply_pending_feather();
        let m = a.doc.selection.as_ref().unwrap();
        assert!(m.get(8, 12) < 255, "the edge should be softened");
        assert!(
            m.get(16, 12) > m.get(8, 12),
            "the middle stays more selected than the edge"
        );
    }

    #[test]
    fn copy_and_paste_round_trip_through_the_clipboard() {
        let mut a = app();
        a.run(Command::Fill {
            color: Rgba::rgb(200, 40, 10),
        });
        a.run(Command::SelectRect {
            rect: Rect::new(4, 4, 8, 8),
            mode: SelectionOp::Replace,
        });
        a.copy();
        assert!(a.clipboard.is_some());
        assert_eq!(a.clipboard_origin, (4, 4));

        a.run(Command::Deselect);
        let layers = a.doc.layers.len();
        a.paste();
        assert_eq!(a.doc.layers.len(), layers + 1, "paste adds a layer");
        assert_eq!(
            a.doc.active_layer().unwrap().pixels.get(5, 5),
            Rgba::rgb(200, 40, 10)
        );
        assert_eq!(
            a.doc.active_layer().unwrap().pixels.get(0, 0).a,
            0,
            "and lands in place"
        );
    }

    #[test]
    fn cut_copies_then_clears() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.run(Command::SelectRect {
            rect: Rect::new(0, 0, 8, 8),
            mode: SelectionOp::Replace,
        });
        a.cut();
        assert!(a.clipboard.is_some());
        assert_eq!(
            a.doc.active_layer().unwrap().pixels.get(2, 2).a,
            0,
            "the area was cleared"
        );
        assert_eq!(
            a.doc.active_layer().unwrap().pixels.get(20, 20),
            Rgba::BLACK
        );
    }

    #[test]
    fn cutting_with_no_selection_reports_rather_than_wiping_the_layer() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        a.cut();
        assert!(a.error_text.is_some());
        assert!(a.clipboard.is_none());
        assert_eq!(a.doc.active_layer().unwrap().pixels.get(2, 2), Rgba::BLACK);
    }

    #[test]
    fn pasting_an_empty_clipboard_says_so() {
        let mut a = app();
        a.paste();
        assert_eq!(a.status_text, "Nothing copied yet");
        assert_eq!(a.doc.layers.len(), 1);
    }

    #[test]
    fn a_transform_session_previews_and_can_be_cancelled() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        let before = a.doc.active_layer().unwrap().pixels.clone();

        a.begin_transform();
        assert!(a.transform.is_some());
        if let Some(s) = &mut a.transform {
            s.transform.scale = (0.5, 0.5);
        }
        a.preview_transform();
        assert_ne!(
            a.doc.active_layer().unwrap().pixels,
            before,
            "the preview should show"
        );

        a.cancel_transform();
        assert!(a.transform.is_none());
        assert_eq!(
            a.doc.active_layer().unwrap().pixels,
            before,
            "cancel restores exactly"
        );
    }

    #[test]
    fn confirming_a_transform_records_one_undo_step() {
        let mut a = app();
        a.run(Command::Fill { color: Rgba::BLACK });
        let steps = a.history.len();
        let before = a.doc.active_layer().unwrap().pixels.clone();

        a.begin_transform();
        if let Some(s) = &mut a.transform {
            s.transform.scale = (0.5, 0.5);
        }
        a.preview_transform();
        a.confirm_transform();

        assert!(a.transform.is_none());
        assert_eq!(
            a.history.len(),
            steps + 1,
            "exactly one step, not one per preview"
        );
        assert_ne!(a.doc.active_layer().unwrap().pixels, before);
        a.undo();
        assert_eq!(a.doc.active_layer().unwrap().pixels, before);
    }

    #[test]
    fn confirming_an_untouched_transform_adds_no_history() {
        let mut a = app();
        let steps = a.history.len();
        a.begin_transform();
        a.confirm_transform();
        assert_eq!(
            a.history.len(),
            steps,
            "an identity transform is not an edit"
        );
    }

    #[test]
    fn switching_tools_tidies_up_what_the_last_one_left() {
        let mut a = app();
        a.select_tool(Tool::Crop);
        a.crop = Some(Rect::new(1, 1, 4, 4));
        a.select_tool(Tool::Brush);
        assert!(
            a.crop.is_none(),
            "a crop box must not outlive the crop tool"
        );

        a.run(Command::Fill { color: Rgba::BLACK });
        let before = a.doc.active_layer().unwrap().pixels.clone();
        a.select_tool(Tool::Transform);
        assert!(a.transform.is_some());
        if let Some(s) = &mut a.transform {
            s.transform.rotation = 20.0;
        }
        a.preview_transform();
        a.select_tool(Tool::Brush);
        assert!(a.transform.is_none(), "the session must be cancelled");
        assert_eq!(
            a.doc.active_layer().unwrap().pixels,
            before,
            "and the layer restored"
        );
    }

    #[test]
    fn the_type_tool_places_a_named_layer() {
        let mut a = app();
        a.opts.text.text = "Hello".into();
        a.opts.text.size = 24.0;
        let layers = a.doc.layers.len();
        a.place_text((4.0, 20.0), None);
        assert!(a.error_text.is_none(), "{:?}", a.error_text);
        assert_eq!(a.doc.layers.len(), layers + 1);
        let l = a.doc.active_layer().unwrap();
        assert_eq!(l.name, "Hello");
        assert_eq!(l.text.as_ref().unwrap().spec.text, "Hello");
        let ink = a
            .doc
            .active_layer()
            .unwrap()
            .pixels
            .data()
            .chunks_exact(4)
            .filter(|c| c[3] > 0)
            .count();
        assert!(ink > 10, "the text should have left ink, got {ink}");
    }

    #[test]
    fn editing_a_text_layer_from_the_panel_opens_the_dialog_on_it() {
        let mut a = app();
        a.opts.text.text = "Hello".into();
        a.place_text((4.0, 20.0), None);
        let id = a.doc.active;
        a.run(Command::SelectLayer {
            layer: a.doc.layers[0].id,
        });
        a.opts.text.text = "something else".into();
        a.edit_text_layer(id);
        assert_eq!(a.doc.active, id, "the text layer is selected");
        assert_eq!(a.opts.text.text, "Hello", "its words are loaded");
        assert!(matches!(
            a.dialog,
            Some(Dialog::Type { layer: Some(l), .. }) if l == id
        ));
    }

    #[test]
    fn editing_live_text_rewrites_the_same_layer() {
        let mut a = app();
        a.opts.text.text = "Hello".into();
        a.opts.text.size = 24.0;
        a.place_text((4.0, 20.0), None);
        let id = a.doc.active;
        let layers = a.doc.layers.len();
        let first = a.doc.active_layer().unwrap().pixels.clone();

        a.opts.text.text = "Hi".into();
        a.place_text((4.0, 20.0), Some(id));
        assert_eq!(a.doc.layers.len(), layers, "editing must not add a layer");
        let l = a.doc.layer(id).unwrap();
        assert_eq!(l.text.as_ref().unwrap().spec.text, "Hi");
        assert!(l.pixels != first, "the pixels were re-rendered");
    }

    #[test]
    fn the_type_tool_finds_the_text_layer_under_the_pointer() {
        let mut a = app();
        a.opts.text.text = "Hello".into();
        a.opts.text.size = 24.0;
        a.place_text((4.0, 20.0), None);
        let id = a.doc.active;
        let o = a.doc.layer(id).unwrap().text.as_ref().unwrap().origin;
        // A point inside the rendered glyph box finds it; empty canvas does not.
        let mut hit = None;
        for dy in 0..30 {
            for dx in 0..40 {
                let p = ((o.0 + dx) as f32, (o.1 + dy) as f32);
                if a.text_layer_at(p).is_some() {
                    hit = a.text_layer_at(p);
                }
            }
        }
        assert_eq!(hit, Some(id));
        assert_eq!(a.text_layer_at((30.0, 1.0)), None);
    }

    #[test]
    fn empty_text_places_nothing() {
        let mut a = app();
        a.opts.text.text = "   ".into();
        let layers = a.doc.layers.len();
        a.place_text((4.0, 20.0), None);
        assert_eq!(a.doc.layers.len(), layers);
    }

    #[test]
    fn a_full_editing_session_runs_and_can_be_undone_to_the_start() {
        let mut a = app();
        let start = a.doc.composite().unwrap();
        a.run(Command::AddLayer { name: None });
        a.run(Command::SelectEllipse {
            rect: Rect::new(4, 4, 20, 14),
            mode: SelectionOp::Replace,
        });
        a.run(Command::Fill {
            color: Rgba::rgb(240, 90, 20),
        });
        a.run(Command::Deselect);
        a.run(Command::ApplyFilter {
            filter: Filter::GaussianBlur { radius: 2.0 },
        });
        a.run(Command::Adjust {
            adjustment: Adjustment::Vibrance { amount: 30.0 },
        });
        a.run(Command::MergeDown { layer: None });
        assert!(a.error_text.is_none(), "{:?}", a.error_text);
        assert_eq!(a.doc.layers.len(), 1);

        while a.history.can_undo() {
            a.undo();
        }
        assert_eq!(
            a.doc.composite().unwrap(),
            start,
            "undo must reach the opening state"
        );
    }
}
