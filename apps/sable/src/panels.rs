//! Menus, the tool palette, the options bar and the docked panels.

use crate::app::App;
use crate::dialogs::Dialog;
use crate::dock::{ColorTab, InfoTab, LayerTab};
use crate::theme::Theme;
use crate::tools::Tool;
use egui::{Color32, RichText};
use sable_core::adjust::Adjustment;
use sable_core::paint::ToneRange;
use sable_core::prelude::*;
use sable_core::style::LayerStyle;

/// A 0..1 value shown as a percentage, which is how these read in every
/// editor and avoids a row of "0.65" sliders.
fn percent(v: &mut f32) -> egui::Slider<'_> {
    egui::Slider::new(v, 0.0..=1.0)
        .custom_formatter(|x, _| format!("{:.0}%", x * 100.0))
        .custom_parser(|s| {
            s.trim_end_matches('%')
                .parse::<f64>()
                .ok()
                .map(|p| p / 100.0)
        })
}

impl App {
    pub fn menu_bar(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("menubar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(self.theme.chrome()))
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("New…\tCtrl+N").clicked() {
                            self.dialog = Some(Dialog::new_image());
                            ui.close_menu();
                        }
                        if ui.button("Open…\tCtrl+O").clicked() {
                            self.open_dialog();
                            ui.close_menu();
                        }
                        ui.menu_button("Open Sample", |ui| {
                            for name in sable_core::samples::SAMPLE_NAMES {
                                if ui.button(name).clicked() {
                                    self.open_sample(name);
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui
                            .add_enabled(true, egui::Button::new("Close\tCtrl+W"))
                            .clicked()
                        {
                            self.request_close_tab(self.current_tab);
                            ui.close_menu();
                        }
                        ui.menu_button("Automate", |ui| {
                            if ui.button("Actions…").clicked() {
                                self.actions.show = true;
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    !self.actions.list.is_empty(),
                                    egui::Button::new("Batch…"),
                                )
                                .on_disabled_hover_text("Record or load an action first")
                                .clicked()
                            {
                                self.actions.show_batch = true;
                                ui.close_menu();
                            }
                            let any = !self.doc.artboards.is_empty() || !self.doc.slices.is_empty();
                            if ui
                                .add_enabled(any, egui::Button::new("Export Artboards and Slices…"))
                                .on_disabled_hover_text("Add an artboard or slice first")
                                .clicked()
                            {
                                self.export_regions_dialog();
                                ui.close_menu();
                            }
                        });
                        if ui.button("Place image as layer…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Images", sable_io::raster::READ_EXTENSIONS)
                                .pick_file()
                            {
                                self.place_file(p);
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Save\tCtrl+S").clicked() {
                            self.save();
                            ui.close_menu();
                        }
                        if ui.button("Save As…\tCtrl+Shift+S").clicked() {
                            self.save_as();
                            ui.close_menu();
                        }
                        if ui.button("Export As…\tCtrl+Alt+Shift+W").clicked() {
                            self.export_as();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Quit").clicked() {
                            self.request_quit(ctx);
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        let undo = self
                            .history
                            .undo_label()
                            .map(|l| format!("Undo {l}\tCtrl+Z"))
                            .unwrap_or_else(|| "Undo\tCtrl+Z".into());
                        if ui
                            .add_enabled(self.history.can_undo(), egui::Button::new(undo))
                            .clicked()
                        {
                            self.undo();
                            ui.close_menu();
                        }
                        let redo = self
                            .history
                            .redo_label()
                            .map(|l| format!("Redo {l}\tCtrl+Shift+Z"))
                            .unwrap_or_else(|| "Redo\tCtrl+Shift+Z".into());
                        if ui
                            .add_enabled(self.history.can_redo(), egui::Button::new(redo))
                            .clicked()
                        {
                            self.redo();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Cut\tCtrl+X").clicked() {
                            self.cut();
                            ui.close_menu();
                        }
                        if ui.button("Copy\tCtrl+C").clicked() {
                            self.copy();
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.clipboard.is_some(),
                                egui::Button::new("Paste\tCtrl+V"),
                            )
                            .clicked()
                        {
                            self.paste();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Free Transform\tCtrl+T").clicked() {
                            self.select_tool(Tool::Transform);
                            ui.close_menu();
                        }
                        ui.separator();
                        for (label, tool) in [
                            ("Warp", Tool::Warp),
                            ("Puppet Warp", Tool::PuppetWarp),
                            ("Perspective Warp", Tool::PerspectiveWarp),
                        ] {
                            if ui.button(label).clicked() {
                                self.select_tool(tool);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui
                            .add_enabled(
                                self.doc.selection.is_some(),
                                egui::Button::new("Define Pattern"),
                            )
                            .on_disabled_hover_text("Select the area to use as a pattern first")
                            .clicked()
                        {
                            if let Err(e) = self.define_pattern() {
                                self.fail(e);
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.doc.selection.is_some(),
                                egui::Button::new("Content-Aware Fill\tShift+F5"),
                            )
                            .on_disabled_hover_text("Select the area to remove first")
                            .clicked()
                        {
                            self.run(Command::ContentAwareFill);
                            ui.close_menu();
                        }
                        if ui.button("Fill with foreground").clicked() {
                            self.run(Command::Fill {
                                color: self.opts.foreground,
                            });
                            ui.close_menu();
                        }
                        if ui.button("Clear\tDelete").clicked() {
                            self.run(Command::Clear);
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.menu_button("Theme", |ui| {
                            for t in Theme::ALL {
                                if ui.radio(self.theme == t, t.label()).clicked() {
                                    self.set_theme(ctx, t);
                                    ui.close_menu();
                                }
                            }
                        });
                    });

                    ui.menu_button("Image", |ui| {
                        if ui.button("Image Size…").clicked() {
                            self.dialog = Some(Dialog::image_size(self.doc.width, self.doc.height));
                            ui.close_menu();
                        }
                        if ui.button("Content-Aware Scale…").clicked() {
                            self.dialog =
                                Some(Dialog::content_aware_scale(self.doc.width, self.doc.height));
                            ui.close_menu();
                        }
                        if ui.button("Canvas Size…").clicked() {
                            self.dialog =
                                Some(Dialog::canvas_size(self.doc.width, self.doc.height));
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.doc.selection.is_some(),
                                egui::Button::new("Crop to Selection"),
                            )
                            .clicked()
                        {
                            self.run(Command::CropToSelection);
                            ui.close_menu();
                        }
                        if ui.button("Trim").clicked() {
                            self.trim();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Auto Contrast").clicked() {
                            self.auto_contrast();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Rotate 90° Clockwise").clicked() {
                            self.run(Command::Rotate { quarter_turns: 1 });
                            ui.close_menu();
                        }
                        if ui.button("Rotate 90° Anticlockwise").clicked() {
                            self.run(Command::Rotate { quarter_turns: -1 });
                            ui.close_menu();
                        }
                        if ui.button("Rotate 180°").clicked() {
                            self.run(Command::Rotate { quarter_turns: 2 });
                            ui.close_menu();
                        }
                        if ui.button("Flip Horizontal").clicked() {
                            self.run(Command::Flip { horizontal: true });
                            ui.close_menu();
                        }
                        if ui.button("Flip Vertical").clicked() {
                            self.run(Command::Flip { horizontal: false });
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Match Color…").clicked() {
                            self.dialog = Some(Dialog::match_color());
                            ui.close_menu();
                        }
                        ui.menu_button("Adjustments", |ui| {
                            for (name, make) in crate::dialogs::ADJUSTMENTS {
                                if ui.button(*name).clicked() {
                                    match make() {
                                        crate::dialogs::AdjustmentEntry::Dialog(d) => {
                                            self.dialog = Some(d)
                                        }
                                        crate::dialogs::AdjustmentEntry::Direct(a) => {
                                            self.run(Command::Adjust { adjustment: a })
                                        }
                                    }
                                    ui.close_menu();
                                }
                            }
                        });
                    });

                    ui.menu_button("Layer", |ui| {
                        if ui.button("New Layer\tCtrl+Shift+N").clicked() {
                            self.run(Command::AddLayer { name: None });
                            ui.close_menu();
                        }
                        if ui.button("Duplicate Layer\tCtrl+J").clicked() {
                            self.run(Command::DuplicateLayer { layer: None });
                            ui.close_menu();
                        }
                        if ui.button("Delete Layer").clicked() {
                            self.run(Command::DeleteLayer { layer: None });
                            ui.close_menu();
                        }
                        let has_sel = self.doc.selection.is_some();
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Layer via Copy\tCtrl+J"))
                            .on_disabled_hover_text("Make a selection first")
                            .clicked()
                        {
                            self.run(Command::LayerViaSelection { cut: false });
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Layer via Cut\tCtrl+Shift+J"))
                            .on_disabled_hover_text("Make a selection first")
                            .clicked()
                        {
                            self.run(Command::LayerViaSelection { cut: true });
                            ui.close_menu();
                        }
                        ui.separator();
                        let smart = self
                            .doc
                            .active_layer()
                            .map(|l| l.is_smart())
                            .unwrap_or(false);
                        if ui
                            .add_enabled(!smart, egui::Button::new("Convert to Smart Object"))
                            .on_hover_text(
                                "Keeps the original pixels, so scaling the layer \
                                 down and back up does not lose detail",
                            )
                            .on_disabled_hover_text("This layer is already a smart object")
                            .clicked()
                        {
                            self.run(Command::ConvertToSmartObject { layer: None });
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Layer Style…").clicked() {
                            let current =
                                self.doc.active_layer().map(|l| l.style).unwrap_or_default();
                            self.dialog = Some(Dialog::style(current));
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.doc
                                    .active_layer()
                                    .map(|l| !l.style.is_empty())
                                    .unwrap_or(false),
                                egui::Button::new("Clear Layer Style"),
                            )
                            .clicked()
                        {
                            self.run(Command::SetLayerStyle {
                                layer: None,
                                style: Default::default(),
                            });
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Add Layer Mask").clicked() {
                            self.run(Command::AddLayerMask { layer: None });
                            ui.close_menu();
                        }
                        if ui.button("Apply Layer Mask").clicked() {
                            self.run(Command::ApplyLayerMask { layer: None });
                            ui.close_menu();
                        }
                        ui.menu_button("Vector Mask", |ui| {
                            let has_vm = self
                                .doc
                                .active_layer()
                                .map(|l| l.vector_mask.is_some())
                                .unwrap_or(false);
                            let path = self.doc.active_path;
                            if ui
                                .add_enabled(path.is_some(), egui::Button::new("From Active Path"))
                                .on_disabled_hover_text("Select a saved path in the Paths panel")
                                .clicked()
                            {
                                if let Some(path_index) = path {
                                    self.run(Command::SetVectorMask {
                                        layer: None,
                                        path_index,
                                    });
                                }
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has_vm, egui::Button::new("Delete Vector Mask"))
                                .clicked()
                            {
                                self.run(Command::ClearVectorMask { layer: None });
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has_vm, egui::Button::new("Rasterize Vector Mask"))
                                .clicked()
                            {
                                self.run(Command::RasterizeVectorMask { layer: None });
                                ui.close_menu();
                            }
                        });
                        let filters: Vec<(String, bool)> =
                            match self.doc.active_layer().map(|l| &l.kind) {
                                Ok(sable_core::layer::LayerKind::Smart { filters, .. }) => filters
                                    .iter()
                                    .map(|f| (f.filter.label().to_string(), f.enabled))
                                    .collect(),
                                _ => Vec::new(),
                            };
                        ui.add_enabled_ui(
                            self.doc
                                .active_layer()
                                .map(|l| l.is_smart())
                                .unwrap_or(false),
                            |ui| {
                                ui.menu_button("Smart Filters", |ui| {
                                    if filters.is_empty() {
                                        ui.label(
                                            RichText::new("Apply a filter from the Filter menu.")
                                                .weak()
                                                .small(),
                                        );
                                    }
                                    for (i, (name, on)) in filters.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let mut enabled = *on;
                                            if ui.checkbox(&mut enabled, name).changed() {
                                                self.run(Command::SetSmartFilterEnabled {
                                                    layer: None,
                                                    index: i,
                                                    enabled,
                                                });
                                            }
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Delete")
                                                .clicked()
                                            {
                                                self.run(Command::RemoveSmartFilter {
                                                    layer: None,
                                                    index: i,
                                                });
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                            },
                        );
                        ui.separator();
                        if ui.button("Merge Down\tCtrl+E").clicked() {
                            self.run(Command::MergeDown { layer: None });
                            ui.close_menu();
                        }
                        if ui.button("Merge Visible\tCtrl+Shift+E").clicked() {
                            self.run(Command::MergeVisible);
                            ui.close_menu();
                        }
                        if ui.button("Stamp Visible\tCtrl+Alt+Shift+E").clicked() {
                            self.run(Command::StampVisible);
                            ui.close_menu();
                        }
                        if ui.button("Delete Hidden Layers").clicked() {
                            self.run(Command::DeleteHiddenLayers);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Flatten Image\tCtrl+Shift+F").clicked() {
                            self.run(Command::Flatten);
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Select", |ui| {
                        if ui.button("All\tCtrl+A").clicked() {
                            self.run(Command::SelectAll);
                            ui.close_menu();
                        }
                        if ui.button("Deselect\tCtrl+D").clicked() {
                            self.run(Command::Deselect);
                            ui.close_menu();
                        }
                        let has = self.doc.selection.is_some();
                        if ui
                            .add_enabled(has, egui::Button::new("Inverse\tCtrl+Shift+I"))
                            .clicked()
                        {
                            self.run(Command::InvertSelection);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Color Range…").clicked() {
                            self.dialog = Some(Dialog::color_range(self.opts.foreground));
                            ui.close_menu();
                        }
                        ui.separator();
                        for (label, grow) in [("Select Similar…", false), ("Grow…", true)] {
                            if ui.add_enabled(has, egui::Button::new(label)).clicked() {
                                self.dialog = Some(Dialog::tolerance(grow));
                                ui.close_menu();
                            }
                        }
                        if ui.add_enabled(has, egui::Button::new("Smooth…")).clicked() {
                            self.dialog = Some(Dialog::smooth());
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has, egui::Button::new("Refine Edge…"))
                            .clicked()
                        {
                            self.dialog = Some(Dialog::refine());
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.add_enabled(has, egui::Button::new("Feather…")).clicked() {
                            self.dialog = Some(Dialog::feather());
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has, egui::Button::new("Expand by 2 px"))
                            .clicked()
                        {
                            self.run(Command::ExpandSelection { amount: 2 });
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has, egui::Button::new("Contract by 2 px"))
                            .clicked()
                        {
                            self.run(Command::ExpandSelection { amount: -2 });
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Filter", |ui| {
                        let last = self.last_filter.as_ref().map(|f| f.label());
                        let text = match last {
                            Some(l) => format!("Last Filter: {l}\tCtrl+F"),
                            None => "Last Filter\tCtrl+F".to_string(),
                        };
                        if ui
                            .add_enabled(last.is_some(), egui::Button::new(text))
                            .clicked()
                        {
                            self.repeat_last_filter();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Liquify…\tShift+Ctrl+X").clicked() {
                            self.select_tool(Tool::Liquify);
                            ui.close_menu();
                        }
                        ui.menu_button("Blur Gallery", |ui| {
                            for (i, name) in crate::gallery::BLUR_NAMES.iter().enumerate() {
                                if ui.button(format!("{name} Blur…")).clicked() {
                                    self.dialog = Some(Dialog::blur_gallery(
                                        i,
                                        self.doc.width,
                                        self.doc.height,
                                    ));
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Filter Gallery…").clicked() {
                            self.dialog = Some(Dialog::filter_gallery());
                            ui.close_menu();
                        }
                        ui.separator();
                        for (name, make) in crate::dialogs::FILTERS {
                            if ui.button(*name).clicked() {
                                match make() {
                                    crate::dialogs::FilterEntry::Dialog(d) => self.dialog = Some(d),
                                    crate::dialogs::FilterEntry::Direct(f) => {
                                        self.run(Command::ApplyFilter { filter: f })
                                    }
                                }
                                ui.close_menu();
                            }
                        }
                    });

                    ui.menu_button("View", |ui| {
                        if ui.button("Zoom In\tCtrl++").clicked() {
                            self.zoom_by(1.25);
                            ui.close_menu();
                        }
                        if ui.button("Zoom Out\tCtrl+-").clicked() {
                            self.zoom_by(1.0 / 1.25);
                            ui.close_menu();
                        }
                        if ui.button("Fit on Screen\tCtrl+0").clicked() {
                            self.first_frame = true;
                            ui.close_menu();
                        }
                        if ui.button("Actual Pixels\tCtrl+1").clicked() {
                            self.view.zoom = 1.0;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut self.show_rulers, "Rulers\tCtrl+R")
                            .clicked()
                        {
                            self.first_frame = true;
                            ui.close_menu();
                        }
                        ui.checkbox(&mut self.show_guides, "Guides\tCtrl+;");
                        ui.checkbox(&mut self.snap_to_guides, "Snap to Guides\tShift+Ctrl+;");
                        if ui.button("New Guide…").clicked() {
                            self.dialog = Some(Dialog::new_guide());
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                !self.doc.guides.is_empty(),
                                egui::Button::new("Clear Guides"),
                            )
                            .clicked()
                        {
                            self.run(Command::ClearGuides);
                            ui.close_menu();
                        }
                        ui.separator();
                        // The dock is tabbed, so a Window menu entry brings a
                        // panel to the front of its group rather than
                        // toggling it on and off.
                        ui.menu_button("Panels", |ui| {
                            for tab in ColorTab::ALL {
                                if ui.radio(self.color_tab == tab, tab.label()).clicked() {
                                    self.color_tab = tab;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            for tab in InfoTab::ALL {
                                if ui.radio(self.info_tab == tab, tab.label()).clicked() {
                                    self.info_tab = tab;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            for tab in LayerTab::ALL {
                                if ui.radio(self.layer_tab == tab, tab.label()).clicked() {
                                    self.layer_tab = tab;
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.separator();
                        let full = self.channels.is_full_rgb();
                        if ui.radio(full, "RGB\tCtrl+2").clicked() {
                            self.channels = crate::dock::ChannelView::default();
                            ui.close_menu();
                        }
                        for channel in crate::dock::Channel::ALL {
                            let lone = self.channels.lone_channel() == Some(channel);
                            let label = format!("{}\tCtrl+{}", channel.label(), channel.shortcut());
                            if ui.radio(lone, label).clicked() {
                                self.channels = crate::dock::ChannelView {
                                    red: channel == crate::dock::Channel::Red,
                                    green: channel == crate::dock::Channel::Green,
                                    blue: channel == crate::dock::Channel::Blue,
                                };
                                self.layer_tab = LayerTab::Channels;
                                ui.close_menu();
                            }
                        }
                    });

                    ui.menu_button("Help", |ui| {
                        if ui.button("About Sable").clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(self.tool.hint()).weak().small());
                    });
                });
            });
    }

    pub fn options_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("options")
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(self.theme.chrome()))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(self.tool.label()).strong());
                    ui.separator();
                    match self.tool {
                        t if t.stroke_mode().is_some() => self.brush_options(ui, t),
                        Tool::HistoryBrush | Tool::ArtHistoryBrush => {
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.brush.size)
                                    .range(1.0..=500.0)
                                    .speed(0.5)
                                    .suffix(" px"),
                            );
                            ui.label("Hardness:");
                            ui.add(percent(&mut self.opts.brush.hardness));
                            ui.label("Opacity:");
                            ui.add(percent(&mut self.opts.brush.opacity));
                            ui.separator();
                            let label = self
                                .history
                                .labels()
                                .nth(self.history_source)
                                .unwrap_or("(gone)")
                                .to_string();
                            ui.label(
                                RichText::new(format!("Source: {label}"))
                                    .color(self.theme.dim_text()),
                            )
                            .on_hover_text(
                                "Click the box beside a step in the History panel to change it",
                            );
                        }
                        Tool::RedEye => {
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.brush.size)
                                    .range(2.0..=500.0)
                                    .suffix(" px"),
                            );
                            ui.label("Darken:");
                            ui.add(
                                egui::Slider::new(&mut self.opts.red_eye_darken, 0.0..=100.0)
                                    .suffix("%"),
                            );
                        }
                        Tool::MagicEraser => {
                            ui.label("Tolerance:");
                            ui.add(egui::DragValue::new(&mut self.opts.tolerance).range(0..=255));
                            ui.checkbox(&mut self.opts.contiguous, "Contiguous");
                        }
                        Tool::BackgroundEraser | Tool::PatternStamp | Tool::MixerBrush => {
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.brush.size)
                                    .range(1.0..=500.0)
                                    .speed(0.5)
                                    .suffix(" px"),
                            );
                            ui.label("Hardness:");
                            ui.add(percent(&mut self.opts.brush.hardness));
                            ui.separator();
                            match self.tool {
                                Tool::BackgroundEraser => {
                                    ui.label("Tolerance:");
                                    ui.add(
                                        egui::DragValue::new(&mut self.opts.tolerance)
                                            .range(0..=255),
                                    );
                                }
                                Tool::PatternStamp => {
                                    let text = match &self.pattern {
                                        Some(p) => {
                                            format!("Pattern: {} x {} px", p.width(), p.height())
                                        }
                                        None => "No pattern: Edit > Define Pattern".to_string(),
                                    };
                                    ui.label(RichText::new(text).color(self.theme.dim_text()));
                                }
                                _ => {
                                    ui.label("Wet:");
                                    ui.add(
                                        egui::Slider::new(&mut self.opts.mixer_wetness, 0.0..=100.0)
                                            .suffix("%"),
                                    );
                                    ui.label("Load:");
                                    ui.add(
                                        egui::Slider::new(&mut self.opts.mixer_load, 0.0..=100.0)
                                            .suffix("%"),
                                    );
                                    ui.label("Mix:");
                                    ui.add(
                                        egui::Slider::new(&mut self.opts.mixer_mix, 0.0..=100.0)
                                            .suffix("%"),
                                    );
                                }
                            }
                        }
                        Tool::SpotHeal | Tool::HealBrush => {
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.brush.size)
                                    .range(1.0..=500.0)
                                    .speed(0.5)
                                    .suffix(" px"),
                            );
                            ui.separator();
                            ui.label(RichText::new(self.tool.hint()).weak());
                        }
                        Tool::Liquify => {
                            ui.label("Mode:");
                            egui::ComboBox::from_id_salt("opt_liquify_mode")
                                .selected_text(self.opts.liquify_mode.label())
                                .show_ui(ui, |ui| {
                                    for m in sable_core::liquify::Mode::ALL {
                                        ui.selectable_value(
                                            &mut self.opts.liquify_mode,
                                            m,
                                            m.label(),
                                        );
                                    }
                                });
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.liquify_size)
                                    .range(2.0..=1000.0)
                                    .speed(0.5)
                                    .suffix(" px"),
                            );
                            ui.label("Pressure:");
                            ui.add(percent(&mut self.opts.liquify_pressure));
                            ui.separator();
                            ui.label("Brush:");
                            egui::ComboBox::from_id_salt("opt_freeze")
                                .selected_text(self.opts.liquify_freeze.label())
                                .show_ui(ui, |ui| {
                                    for f in crate::tools::FreezeBrush::ALL {
                                        ui.selectable_value(
                                            &mut self.opts.liquify_freeze,
                                            f,
                                            f.label(),
                                        );
                                    }
                                });
                            if ui
                                .add_enabled(
                                    self.freeze_mask.iter().any(|v| *v > 0),
                                    egui::Button::new("Clear Freeze"),
                                )
                                .on_hover_text("Remove the whole Freeze Mask")
                                .clicked()
                            {
                                self.clear_freeze();
                            }
                        }
                        Tool::PaintBucket | Tool::MagicWand => {
                            ui.label("Tolerance:");
                            ui.add(egui::Slider::new(&mut self.opts.tolerance, 0..=255));
                            ui.checkbox(&mut self.opts.contiguous, "Contiguous");
                            if self.tool == Tool::MagicWand {
                                ui.separator();
                                self.selection_mode_options(ui);
                            }
                        }
                        Tool::Gradient => {
                            ui.label("Type:");
                            egui::ComboBox::from_id_salt("type")
                                .selected_text(match self.opts.gradient {
                                    GradientKind::Linear => "Linear",
                                    GradientKind::Radial => "Radial",
                                    GradientKind::Fade => "Foreground to transparent",
                                    GradientKind::Angle => "Angle",
                                    GradientKind::Reflected => "Reflected",
                                    GradientKind::Diamond => "Diamond",
                                })
                                .show_ui(ui, |ui| {
                                    for (k, name) in [
                                        (GradientKind::Linear, "Linear"),
                                        (GradientKind::Radial, "Radial"),
                                        (GradientKind::Fade, "Foreground to transparent"),
                                        (GradientKind::Angle, "Angle"),
                                        (GradientKind::Reflected, "Reflected"),
                                        (GradientKind::Diamond, "Diamond"),
                                    ] {
                                        ui.selectable_value(&mut self.opts.gradient, k, name);
                                    }
                                });
                            ui.label("Gradient:");
                            let shown = self.opts.gradient_stops.clone().unwrap_or_else(|| {
                                vec![
                                    sable_core::paint::GradientStop {
                                        pos: 0.0,
                                        color: self.opts.foreground,
                                    },
                                    sable_core::paint::GradientStop {
                                        pos: 1.0,
                                        color: self.opts.background,
                                    },
                                ]
                            });
                            if crate::gallery::gradient_swatch(ui, &shown, egui::vec2(96.0, 18.0))
                                .clicked()
                            {
                                self.dialog = Some(Dialog::gradient_editor(shown));
                            }
                            if self.opts.gradient_stops.is_some()
                                && ui
                                    .small_button("Use colours")
                                    .on_hover_text("Go back to foreground to background")
                                    .clicked()
                            {
                                self.opts.gradient_stops = None;
                            }
                            ui.checkbox(&mut self.opts.gradient_reverse, "Reverse");
                            ui.label("Opacity:");
                            ui.add(percent(&mut self.opts.opacity));
                        }
                        Tool::Pen => {
                            ui.label("Make:");
                            for output in crate::pen::PenOutput::ALL {
                                if ui
                                    .selectable_label(
                                        self.opts.pen_output == output,
                                        output.label(),
                                    )
                                    .clicked()
                                {
                                    self.opts.pen_output = output;
                                }
                            }
                            ui.separator();
                            ui.label("Fill:");
                            if crate::widgets::color_chip(
                                ui,
                                self.opts.foreground,
                                18.0,
                                "Fill colour",
                            )
                            .clicked()
                            {
                                self.dialog = Some(Dialog::pick_color(true, self.opts.foreground));
                            }
                            ui.separator();
                            if self.pen.is_active() {
                                ui.label(
                                    RichText::new("Enter to finish, Esc to discard")
                                        .color(self.theme.dim_text()),
                                );
                            }
                        }
                        Tool::PathSelect => {
                            let target = self.path_sel;
                            let has_path = self.doc.active_path.is_some();
                            if ui
                                .add_enabled(target.is_some(), egui::Button::new("Delete point"))
                                .clicked()
                            {
                                self.delete_selected_anchor();
                            }
                            let hint = if !has_path {
                                "Draw a path with the Pen, or pick one in the Paths panel."
                            } else {
                                "Alt-drag a corner to pull out handles; Alt-drag a handle to break it."
                            };
                            ui.label(RichText::new(hint).color(self.theme.dim_text()));
                        }
                        Tool::Shape => {
                            ui.label("Shape:");
                            egui::ComboBox::from_id_salt("shape")
                                .selected_text(match self.opts.shape {
                                    ShapeKind::Rectangle => "Rectangle",
                                    ShapeKind::Ellipse => "Ellipse",
                                    ShapeKind::Line => "Line",
                                })
                                .show_ui(ui, |ui| {
                                    for (k, name) in [
                                        (ShapeKind::Rectangle, "Rectangle"),
                                        (ShapeKind::Ellipse, "Ellipse"),
                                        (ShapeKind::Line, "Line"),
                                    ] {
                                        ui.selectable_value(&mut self.opts.shape, k, name);
                                    }
                                });
                            ui.checkbox(&mut self.opts.shape_fill, "Fill");
                            ui.checkbox(&mut self.opts.shape_stroke, "Stroke");
                            if self.opts.shape_stroke || self.opts.shape == ShapeKind::Line {
                                ui.add(
                                    egui::DragValue::new(&mut self.opts.stroke_width)
                                        .range(1.0..=80.0)
                                        .suffix(" px"),
                                );
                            }
                            ui.label("Opacity:");
                            ui.add(percent(&mut self.opts.opacity));
                        }
                        Tool::Type => {
                            ui.label("Size:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.text.size)
                                    .range(4.0..=800.0)
                                    .suffix(" px"),
                            );
                            let families: Vec<String> =
                                self.fonts.family_names().map(str::to_string).collect();
                            crate::dialogs::font_picker(
                                ui,
                                "opt_font",
                                &mut self.opts.font_family,
                                &families,
                                190.0,
                            );
                            for a in crate::tools::TEXT_ALIGNS {
                                if ui
                                    .selectable_label(self.opts.text.align == a, a.label())
                                    .clicked()
                                {
                                    self.opts.text.align = a;
                                }
                            }
                            ui.separator();
                            ui.label(RichText::new(self.tool.hint()).weak());
                        }
                        Tool::MagneticLasso => {
                            self.selection_mode_options(ui);
                            ui.label("Width:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.magnetic_width)
                                    .range(3..=300)
                                    .suffix(" px"),
                            )
                            .on_hover_text("How far the line may stray to find an edge");
                            ui.separator();
                            if let Some(m) = &self.magnetic {
                                ui.label(format!("{} points", m.anchors.len()));
                                if ui.button("Close").clicked() {
                                    self.magnetic_finish(true);
                                }
                                if ui.button("Cancel").clicked() {
                                    self.cancel_magnetic();
                                }
                            }
                            ui.label(RichText::new(self.tool.hint()).weak());
                        }
                        t if t.uses_points() => {
                            if self.point_session.is_some() {
                                if ui.button("Apply").clicked() {
                                    self.confirm_point_session();
                                }
                                if ui.button("Cancel").clicked() {
                                    self.cancel_point_session();
                                }
                                if t != Tool::PerspectiveCrop && ui.button("Reset").clicked() {
                                    if let Some(s) = &mut self.point_session {
                                        s.points = s.home.clone();
                                        if t == Tool::PuppetWarp {
                                            s.points.clear();
                                            s.home.clear();
                                        }
                                    }
                                    self.preview_point_session();
                                }
                                ui.separator();
                                if let (
                                    Tool::PerspectiveCrop,
                                    Some(Command::PerspectiveCrop { width, height, .. }),
                                ) = (t, self.point_command())
                                {
                                    ui.label(format!("{width} × {height} px"));
                                }
                            }
                            ui.label(RichText::new(t.hint()).weak());
                        }
                        Tool::Transform => {
                            if self.transform.is_some() {
                                if ui.button("Apply").clicked() {
                                    self.confirm_transform();
                                }
                                if ui.button("Cancel").clicked() {
                                    self.cancel_transform();
                                }
                                ui.separator();
                                if let Some(session) = &self.transform {
                                    ui.label(format!(
                                        "{:.0}% × {:.0}%   {:.1}°",
                                        session.transform.scale.0 * 100.0,
                                        session.transform.scale.1 * 100.0,
                                        session.transform.rotation
                                    ));
                                }
                                ui.separator();
                                if ui.button("Numeric…").clicked() {
                                    self.dialog = Some(Dialog::transform());
                                }
                            } else {
                                if ui.button("Start").clicked() {
                                    self.begin_transform();
                                }
                                ui.label(RichText::new(self.tool.hint()).weak());
                            }
                        }
                        t if t.is_selection() => {
                            self.selection_mode_options(ui);
                            ui.label("Feather:");
                            ui.add(
                                egui::DragValue::new(&mut self.opts.feather)
                                    .range(0..=100)
                                    .suffix(" px"),
                            );
                        }
                        Tool::Crop => {
                            if let Some(c) = self.crop {
                                ui.label(format!("{} × {} px", c.w, c.h));
                                if ui.button("Apply").clicked() {
                                    self.confirm_crop();
                                }
                                if ui.button("Cancel").clicked() {
                                    self.crop = None;
                                }
                            } else {
                                ui.label(RichText::new(self.tool.hint()).weak());
                            }
                        }
                        _ => {
                            ui.label(RichText::new(self.tool.hint()).weak());
                        }
                    }
                });
                ui.add_space(2.0);
            });
    }

    /// Brush size, hardness, opacity and flow, plus whatever the specific
    /// retouching tool adds.
    fn brush_options(&mut self, ui: &mut egui::Ui, tool: Tool) {
        ui.label("Size:");
        ui.add(
            egui::DragValue::new(&mut self.opts.brush.size)
                .range(1.0..=500.0)
                .speed(0.5)
                .suffix(" px"),
        );
        ui.label("Hardness:");
        ui.add(percent(&mut self.opts.brush.hardness));
        ui.label(if tool == Tool::Smudge {
            "Strength"
        } else {
            "Opacity"
        });
        ui.add(percent(&mut self.opts.brush.opacity));
        if matches!(tool, Tool::Brush | Tool::Eraser | Tool::CloneStamp) {
            ui.label("Flow:");
            ui.add(percent(&mut self.opts.brush.flow));
        }
        match tool {
            Tool::Dodge | Tool::Burn => {
                ui.separator();
                ui.label("Range:");
                for r in ToneRange::ALL {
                    if ui
                        .selectable_label(self.opts.tone_range == r, r.label())
                        .clicked()
                    {
                        self.opts.tone_range = r;
                    }
                }
            }
            Tool::CloneStamp => {
                ui.separator();
                ui.checkbox(&mut self.opts.clone_aligned, "Aligned")
                    .on_hover_text("Keep the source a fixed distance from the brush");
                match self.opts.clone_source {
                    Some((x, y)) => {
                        ui.label(
                            RichText::new(format!("Source {}, {}", x.round(), y.round())).weak(),
                        );
                        if ui.small_button("Clear").clicked() {
                            self.opts.clone_source = None;
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new("Alt-click the canvas to set the source")
                                .color(Color32::from_rgb(235, 170, 90)),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn selection_mode_options(&mut self, ui: &mut egui::Ui) {
        ui.label("Mode:");
        for (op, name, tip) in [
            (SelectionOp::Replace, "New", "Replace the selection"),
            (SelectionOp::Add, "Add", "Add to it (or hold Shift)"),
            (SelectionOp::Subtract, "Subtract", "Take away (or hold Alt)"),
            (
                SelectionOp::Intersect,
                "Intersect",
                "Keep the overlap (Shift+Alt)",
            ),
        ] {
            if ui
                .selectable_label(self.opts.selection_op == op, name)
                .on_hover_text(tip)
                .clicked()
            {
                self.opts.selection_op = op;
            }
        }
    }

    pub fn tool_palette(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("tools")
            .exact_width(78.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_space(crate::theme::space::ITEM);
                ui.spacing_mut().item_spacing = egui::Vec2::splat(crate::theme::space::INLINE);

                // Two columns: twenty-two tools in one column would not fit a
                // laptop screen alongside the menu and options bars.
                for group in crate::tools::ToolGroup::ALL {
                    let tools = group.tools();
                    // Photoshop separates groups with a hairline, not a caption;
                    // the caption was also clipped at this width.
                    if group != crate::tools::ToolGroup::ALL[0] {
                        let w = ui.available_width() - 12.0;
                        let (r, _) = ui
                            .allocate_exact_size(egui::vec2(w.max(0.0), 7.0), egui::Sense::hover());
                        ui.painter().hline(
                            r.x_range().shrink(2.0),
                            r.center().y,
                            egui::Stroke::new(
                                1.0_f32,
                                ui.visuals().widgets.noninteractive.bg_stroke.color,
                            ),
                        );
                    }
                    for pair in tools.chunks(2) {
                        ui.horizontal(|ui| {
                            for tool in pair {
                                self.tool_button(ui, *tool);
                            }
                        });
                    }
                }

                ui.add_space(8.0);
                // Foreground and background, with the reset and swap controls
                // beside them, as a familiar editor puts them.
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if crate::widgets::color_chip(
                        ui,
                        self.opts.foreground,
                        26.0,
                        "Foreground colour — click to choose",
                    )
                    .clicked()
                    {
                        self.dialog = Some(Dialog::pick_color(true, self.opts.foreground));
                    }
                    if crate::widgets::color_chip(
                        ui,
                        self.opts.background,
                        26.0,
                        "Background colour — click to choose",
                    )
                    .clicked()
                    {
                        self.dialog = Some(Dialog::pick_color(false, self.opts.background));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if crate::icons::swap_button(ui).clicked() {
                        self.opts.swap_colors();
                    }
                    if ui
                        .small_button("B/W")
                        .on_hover_text("Black and white (D)")
                        .clicked()
                    {
                        self.opts.reset_colors();
                    }
                });
            });
    }

    /// One tool button: a drawn icon, an accent fill when active, and a
    /// tooltip naming the tool and its key.
    fn tool_button(&mut self, ui: &mut egui::Ui, tool: Tool) {
        let selected = self.tool == tool;
        let side = crate::theme::space::ICON_BUTTON + crate::theme::space::INLINE;
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(side, crate::theme::space::ICON_BUTTON),
            egui::Sense::click(),
        );
        // Where the button sits when it is not the active tool. Hover is
        // instant: it tracks the pointer, and lagging behind it would feel
        // broken rather than smooth.
        let resting = if response.hovered() {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        // Selection is the part that animates: the highlight grows in, so a
        // tool change reads as something the click did.
        let lit = crate::motion::toward(
            ui.ctx(),
            egui::Id::new(("tool", tool)),
            selected,
            crate::motion::QUICK,
        );
        let bg = crate::motion::blend(resting, self.theme.accent(), lit);
        ui.painter().rect_filled(rect, 2.0, bg);
        // Photoshop marks a tool that shares its slot with others by a small
        // triangle in the corner. Sable shows every tool at once, so the mark
        // means "this one belongs to a family" rather than "hold to reveal",
        // which is still the information the corner is there to carry.
        if tool.group_has_siblings() {
            let c = rect.right_bottom() + egui::vec2(-2.0, -2.0);
            let ink = if selected {
                crate::theme::SELECTED_TEXT
            } else {
                self.theme.dim_text()
            };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![c, c + egui::vec2(-4.0, 0.0), c + egui::vec2(0.0, -4.0)],
                ink,
                egui::Stroke::NONE,
            ));
        }
        let ink = if selected {
            crate::theme::SELECTED_TEXT
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        crate::icons::tool_icon(ui.painter(), rect, tool, ink);
        if response.on_hover_text(tool_tip(tool)).clicked() {
            self.select_tool(tool);
        }
    }

    /// Draws a row of tabs and returns the chosen one.
    ///
    /// The active tab carries the panel's own fill so it reads as the front
    /// of the group; the rest sit on the darker chrome behind it.
    fn tab_strip<T: PartialEq + Copy>(
        &self,
        ui: &mut egui::Ui,
        current: T,
        tabs: &[T],
        label: impl Fn(T) -> &'static str,
    ) -> T {
        let mut chosen = current;
        let panel = ui.visuals().panel_fill;
        egui::Frame::none()
            .fill(self.theme.chrome())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for &tab in tabs {
                        let active = tab == current;
                        let text = RichText::new(label(tab)).color(if active {
                            ui.visuals().widgets.inactive.fg_stroke.color
                        } else {
                            self.theme.dim_text()
                        });
                        let button = egui::Button::new(text)
                            .fill(if active { panel } else { Color32::TRANSPARENT })
                            .stroke(egui::Stroke::NONE)
                            .min_size(egui::vec2(0.0, crate::theme::space::CONTROL_H));
                        if ui.add(button).clicked() {
                            chosen = tab;
                        }
                    }
                });
            });
        chosen
    }

    pub fn side_panels(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("docks")
            .frame(
                egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(
                    crate::theme::space::PANEL_PAD,
                    crate::theme::space::ITEM,
                )),
            )
            .default_width(272.0)
            .width_range(220.0..=420.0)
            .show(ctx, |ui| {
                // Photoshop's Essentials order: colour at the top, what the
                // document is in the middle, and the layer stack taking the
                // height that is left.
                self.color_tab =
                    self.tab_strip(ui, self.color_tab, &ColorTab::ALL, ColorTab::label);
                crate::motion::arrive(ui, egui::Id::new("dock.color"), self.color_tab, |ui| {
                    match self.color_tab {
                        ColorTab::Color => self.color_panel(ui),
                        ColorTab::Swatches => self.swatches_panel(ui),
                    }
                });

                ui.add_space(crate::theme::space::SECTION);
                self.info_tab = self.tab_strip(ui, self.info_tab, &InfoTab::ALL, InfoTab::label);
                crate::motion::arrive(
                    ui,
                    egui::Id::new("dock.info"),
                    self.info_tab,
                    |ui| match self.info_tab {
                        InfoTab::Properties => self.properties_panel(ui),
                        InfoTab::Brush => self.brush_panel(ui),
                        InfoTab::Histogram => self.histogram_panel(ui),
                    },
                );

                ui.add_space(crate::theme::space::SECTION);
                self.layer_tab =
                    self.tab_strip(ui, self.layer_tab, &LayerTab::ALL, LayerTab::label);
                // This group takes the height the two above it leave, which
                // is what keeps the layer stack usable in a short window.
                crate::motion::arrive(ui, egui::Id::new("dock.layer"), self.layer_tab, |ui| {
                    match self.layer_tab {
                        LayerTab::Layers => self.layers_panel(ui),
                        LayerTab::Channels => self.channels_panel(ui),
                        LayerTab::Paths => self.paths_panel(ui),
                        LayerTab::History => self.history_panel(ui),
                        LayerTab::Comps => self.comps_panel(ui),
                        LayerTab::Export => self.export_panel(ui),
                    }
                });
            });
    }

    /// Foreground and background, with the sliders to mix one.
    fn color_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::theme::space::ITEM);
        let mut fg = self.opts.foreground;
        if crate::widgets::color_picker_sized(ui, &mut fg, &mut self.dock_picker, 84.0) {
            self.opts.foreground = fg;
        }
    }

    /// A small fixed palette, because the colours people reach for are few.
    fn swatches_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::theme::space::ITEM);
        let side = 20.0_f32;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(crate::theme::space::INLINE);
            for (name, [r, g, b]) in crate::dock::SWATCHES {
                let (rect, response) =
                    ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
                let colour = Color32::from_rgb(r, g, b);
                ui.painter().rect_filled(rect, 2.0, colour);
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    egui::Stroke::new(1.0_f32, ui.visuals().widgets.inactive.bg_stroke.color),
                );
                if response
                    .on_hover_text(format!("{name}  —  click to set the foreground"))
                    .clicked()
                {
                    self.opts.foreground = Rgba::rgb(r, g, b);
                }
            }
        });
    }

    /// What the document is, and what the active layer is.
    fn properties_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::theme::space::ITEM);
        let (w, h) = (self.doc.width, self.doc.height);
        egui::Grid::new("properties")
            .num_columns(2)
            .spacing([crate::theme::space::ITEM, crate::theme::space::INLINE + 2.0])
            .show(ui, |ui| {
                let mut row = |label: &str, value: String| {
                    ui.label(RichText::new(label).color(self.theme.dim_text()));
                    ui.label(value);
                    ui.end_row();
                };
                row("Width", format!("{w} px"));
                row("Height", format!("{h} px"));
                row("Mode", "RGB/8".into());
                row("Layers", self.doc.layer_count().to_string());
                if let Ok(layer) = self.doc.active_layer() {
                    row("Selected", layer.name.clone());
                    row("Blend", layer.blend.label().into());
                    row("Opacity", format!("{}%", (layer.opacity * 100.0).round()));
                }
            });
    }

    /// Brush presets and the dynamics behind them.
    fn brush_panel(&mut self, ui: &mut egui::Ui) {
        use crate::brushes::{matching, PRESETS};
        ui.add_space(crate::theme::space::ITEM);

        let selected = matching(&self.opts.brush);
        ui.label("Preset:");
        egui::ComboBox::from_id_salt("preset")
            .selected_text(match selected {
                Some(i) => PRESETS[i].name,
                // Any edit makes the brush its own thing; saying so is
                // better than leaving a preset highlighted that no longer
                // describes what the brush does.
                None => "Custom",
            })
            .show_ui(ui, |ui| {
                for (i, p) in PRESETS.iter().enumerate() {
                    if ui
                        .selectable_label(selected == Some(i), p.name)
                        .on_hover_text(p.about)
                        .clicked()
                    {
                        self.opts.brush = p.brush;
                    }
                }
            });

        ui.add_space(crate::theme::space::ITEM);
        self.draw_brush_preview(ui);
        ui.add_space(crate::theme::space::ITEM);

        let b = &mut self.opts.brush;
        ui.add(
            egui::Slider::new(&mut b.size, 1.0..=400.0)
                .text("Size")
                .suffix(" px"),
        );
        ui.add(egui::Slider::new(&mut b.hardness, 0.0..=1.0).text("Hardness"));
        ui.add(egui::Slider::new(&mut b.spacing, 0.01..=1.0).text("Spacing"));

        ui.add_space(crate::theme::space::ITEM);
        ui.label(RichText::new("Tip shape").color(self.theme.dim_text()));
        let d = &mut b.dynamics;
        ui.add(egui::Slider::new(&mut d.roundness, 0.05..=1.0).text("Roundness"));
        ui.add(
            egui::Slider::new(&mut d.angle, -180.0..=180.0)
                .text("Angle")
                .suffix("°"),
        );

        ui.add_space(crate::theme::space::ITEM);
        ui.label(RichText::new("Variation").color(self.theme.dim_text()));
        ui.add(egui::Slider::new(&mut d.size_jitter, 0.0..=1.0).text("Size jitter"));
        ui.add(egui::Slider::new(&mut d.scatter, 0.0..=2.0).text("Scatter"));
        ui.add(egui::Slider::new(&mut d.angle_jitter, 0.0..=180.0).text("Angle jitter"));
        ui.add(egui::Slider::new(&mut d.flow_jitter, 0.0..=1.0).text("Flow jitter"));
    }

    /// A short sample stroke, drawn with the current brush.
    ///
    /// Sliders for roundness and scatter mean very little as numbers; one
    /// look at a stroke says what they do. The sample is the real painting
    /// code, so what it shows is what the brush does.
    fn draw_brush_preview(&mut self, ui: &mut egui::Ui) {
        let height = 56.0_f32;
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);

        let w = rect.width().max(8.0).round() as u32;
        let h = height as u32;

        // Rebuild only when the brush or the swatch size changes: painting a
        // sample stroke every frame would cost more than the panel is worth.
        let stale = match &self.brush_preview {
            Some((brush, size, _)) => *brush != self.opts.brush || *size != (w, h),
            None => true,
        };
        if stale {
            if let Some(image) = sample_stroke(self.opts.brush, w, h) {
                let tex =
                    ui.ctx()
                        .load_texture("brush-preview", image, egui::TextureOptions::LINEAR);
                self.brush_preview = Some((self.opts.brush, (w, h), tex));
            }
        }

        if let Some((_, _, tex)) = &self.brush_preview {
            let ink = ui.visuals().widgets.inactive.fg_stroke.color;
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                ink,
            );
        }
    }

    /// Saved paths, with the row of actions Photoshop puts at the foot of
    /// the panel: fill, stroke, turn into a selection, make a shape layer.
    fn paths_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(crate::theme::space::ITEM);

        if self.doc.paths.is_empty() {
            ui.label(
                RichText::new("No saved paths.\nDraw one with the Pen tool (P).")
                    .color(self.theme.dim_text()),
            );
            return;
        }

        let mut action: Option<Command> = None;
        let mut select: Option<usize> = None;
        let active = self.doc.active_path;
        let rows = self.doc.paths.len();

        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - crate::theme::space::CONTROL_H * 2.0)
            .show(ui, |ui| {
                for i in 0..rows {
                    let is_active = active == Some(i);
                    let path = &self.doc.paths[i];
                    let label = if path.name.is_empty() {
                        format!("Path {}", i + 1)
                    } else {
                        path.name.clone()
                    };
                    let detail = format!(
                        "{} {}",
                        path.anchor_count(),
                        if path.anchor_count() == 1 {
                            "point"
                        } else {
                            "points"
                        }
                    );

                    let row = ui
                        .selectable_label(is_active, RichText::new(format!("{label}    {detail}")));
                    // The row the click landed on is the one thing that
                    // changed; filling it instantly leaves the click feeling
                    // unacknowledged on a busy panel.
                    crate::motion::selection_fill(
                        ui,
                        row.rect,
                        egui::Id::new(("path-row", i)),
                        is_active,
                        self.theme.accent().gamma_multiply(0.3),
                    );
                    if row.clicked() {
                        select = Some(i);
                    }
                    row.context_menu(|ui| {
                        if ui.button("Make Selection").clicked() {
                            action = Some(Command::PathToSelection { index: i });
                            ui.close_menu();
                        }
                        if ui.button("Fill Path").clicked() {
                            action = Some(Command::FillPath {
                                index: i,
                                color: self.opts.foreground,
                            });
                            ui.close_menu();
                        }
                        if ui.button("Stroke Path").clicked() {
                            action = Some(Command::StrokePath {
                                index: i,
                                color: self.opts.foreground,
                                width: self.opts.brush.size.max(1.0),
                            });
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Delete Path").clicked() {
                            action = Some(Command::DeletePath { index: i });
                            ui.close_menu();
                        }
                    });
                }
            });

        ui.add_space(crate::theme::space::ITEM);
        ui.horizontal(|ui| {
            let Some(i) = active else { return };
            if ui
                .button("Selection")
                .on_hover_text("Replace the selection with this path")
                .clicked()
            {
                action = Some(Command::PathToSelection { index: i });
            }
            if ui.button("Fill").clicked() {
                action = Some(Command::FillPath {
                    index: i,
                    color: self.opts.foreground,
                });
            }
            if ui.button("Stroke").clicked() {
                action = Some(Command::StrokePath {
                    index: i,
                    color: self.opts.foreground,
                    width: self.opts.brush.size.max(1.0),
                });
            }
            if ui
                .button("Shape")
                .on_hover_text("Make a vector shape layer from this path")
                .clicked()
            {
                let path = self.doc.paths[i].clone();
                action = Some(Command::AddShapeLayer {
                    name: if path.name.is_empty() {
                        format!("Shape {}", i + 1)
                    } else {
                        path.name.clone()
                    },
                    path,
                    fill: Some(self.opts.foreground),
                    stroke: None,
                });
            }
        });

        if let Some(i) = select {
            self.doc.active_path = Some(i);
        }
        if let Some(cmd) = action {
            self.run(cmd);
        }
    }

    /// The colour channels, each of which can be hidden to inspect it.
    fn channels_panel(&mut self, ui: &mut egui::Ui) {
        use crate::dock::Channel;
        ui.add_space(crate::theme::space::ITEM);

        let all = self.channels.is_full_rgb();
        let mut composite = all;
        if ui.checkbox(&mut composite, "RGB").changed() {
            self.channels = crate::dock::ChannelView::default();
        }
        ui.add_space(crate::theme::space::INLINE);

        for channel in Channel::ALL {
            ui.horizontal(|ui| {
                let shown = match channel {
                    Channel::Red => &mut self.channels.red,
                    Channel::Green => &mut self.channels.green,
                    Channel::Blue => &mut self.channels.blue,
                };
                let mut on = *shown;
                if ui.checkbox(&mut on, "").changed() {
                    *shown = on;
                }
                if let Some(tex) = self.channel_thumbs.get(channel as usize) {
                    ui.image((tex.id(), egui::vec2(32.0, 32.0)));
                }
                ui.label(channel.label());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Ctrl+{}", channel.shortcut()))
                            .small()
                            .color(self.theme.dim_text()),
                    );
                });
            });
        }

        if !self.channels.is_full_rgb() {
            ui.add_space(crate::theme::space::ITEM);
            ui.label(
                RichText::new("Channel view only — the document is unchanged.")
                    .small()
                    .color(self.theme.dim_text()),
            );
        }
    }

    fn histogram_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("Histogram").strong());
        let Ok(flat) = self.doc.composite() else {
            return;
        };
        let h = Histogram::of(&flat);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
        let peak = h.peak().max(1) as f32;
        for (channel, color) in [
            (&h.red, Color32::from_rgba_unmultiplied(230, 70, 70, 150)),
            (&h.green, Color32::from_rgba_unmultiplied(70, 210, 110, 150)),
            (&h.blue, Color32::from_rgba_unmultiplied(80, 140, 240, 150)),
        ] {
            let mut points = Vec::with_capacity(256);
            for (i, &v) in channel.iter().enumerate() {
                let x = rect.left() + rect.width() * i as f32 / 255.0;
                let y = rect.bottom() - rect.height() * (v as f32 / peak).sqrt();
                points.push(egui::pos2(x, y));
            }
            painter.add(egui::Shape::line(points, egui::Stroke::new(1.0_f32, color)));
        }
        ui.label(
            RichText::new(format!("{} opaque pixels", h.counted))
                .weak()
                .small(),
        );
        ui.separator();
    }

    fn layers_panel(&mut self, ui: &mut egui::Ui) {
        self.sync_thumbnails(ui.ctx());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Layers").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Delete")
                    .on_hover_text("Delete the active layer")
                    .clicked()
                {
                    self.run(Command::DeleteLayer { layer: None });
                }
                if ui
                    .small_button("Copy")
                    .on_hover_text("Duplicate the active layer")
                    .clicked()
                {
                    self.run(Command::DuplicateLayer { layer: None });
                }
                if ui
                    .small_button("Group")
                    .on_hover_text("Add a group")
                    .clicked()
                {
                    self.run(Command::AddGroup { name: None });
                }
                ui.menu_button("Adjust", |ui| {
                    for (name, make) in crate::dialogs::ADJUSTMENTS {
                        if ui.button(*name).clicked() {
                            let a = crate::dialogs::adjustment_of(make());
                            self.run(Command::AddAdjustmentLayer { adjustment: a });
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text("Add a non-destructive adjustment layer");
                if ui
                    .small_button("New")
                    .on_hover_text("Add a layer (Ctrl+Shift+N)")
                    .clicked()
                {
                    self.run(Command::AddLayer { name: None });
                }
            });
        });

        // Blend mode and opacity act on the active layer.
        if let Ok(active) = self.doc.active_layer() {
            let (mut blend, mut opacity) = (active.blend, active.opacity);
            let mut changed_blend = false;
            let mut released_opacity = false;
            egui::ComboBox::from_id_salt("blend")
                .width(ui.available_width() - 4.0)
                .selected_text(blend.label())
                .show_ui(ui, |ui| {
                    let mut group = "";
                    for m in BlendMode::ALL {
                        if m.group() != group {
                            if !group.is_empty() {
                                ui.separator();
                            }
                            group = m.group();
                        }
                        if ui.selectable_value(&mut blend, m, m.label()).clicked() {
                            changed_blend = true;
                        }
                    }
                });
            ui.horizontal(|ui| {
                ui.label("Opacity");
                let r = ui.add(
                    egui::Slider::new(&mut opacity, 0.0..=1.0)
                        .show_value(false)
                        .custom_formatter(|x, _| format!("{:.0}%", x * 100.0)),
                );
                ui.label(format!("{:>3}%", (opacity * 100.0).round()));
                // One history entry when the drag ends, not one per frame.
                if r.changed() {
                    if let Ok(l) = self.doc.active_layer_mut() {
                        l.opacity = opacity;
                    }
                    self.mark_dirty();
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    released_opacity = true;
                }
            });
            if changed_blend {
                self.run(Command::SetLayerBlend { layer: None, blend });
            }
            if released_opacity {
                self.run(Command::SetLayerOpacity {
                    layer: None,
                    opacity,
                });
            }
        }

        ui.add_space(2.0);
        let mut action: Option<Command> = None;
        let mut rename: Option<(LayerId, String)> = None;
        let mut style_for: Option<LayerStyle> = None;
        let mut edit_adjustment: Option<Adjustment> = None;
        let mut edit_text: Option<LayerId> = None;
        let mut group_move: Option<(LayerId, Option<LayerId>)> = None;
        let accent = self.theme.accent();
        // Leave room for the History panel; a fixed cap clipped the bottom
        // layer as soon as a document had four of them.
        let list_height = (ui.available_height() - 150.0).clamp(140.0, 520.0);

        egui::ScrollArea::vertical()
            .id_salt("layers_scroll")
            .max_height(list_height)
            .show(ui, |ui| {
                // Top of the stack first, with groups indented beneath them.
                let rows: Vec<(LayerId, usize)> = self
                    .doc
                    .flattened()
                    .iter()
                    .map(|(l, d)| (l.id, *d))
                    .collect();
                let count = self.doc.layer_count();
                for (id, depth) in rows {
                    let Ok(layer) = self.doc.layer(id) else {
                        continue;
                    };
                    let is_active = self.doc.active == id;
                    let name = layer.name.clone();
                    let (visible, locked, clipped) = (layer.visible, layer.locked, layer.clipped);
                    let has_mask = layer.mask.is_some();
                    let (blend, opacity) = (layer.blend, layer.opacity);
                    let style = layer.style;
                    let is_group = layer.is_group();
                    let is_adjustment = layer.is_adjustment();
                    // A smart object and a shape layer both show a preview,
                    // so a corner badge is what tells them apart from an
                    // ordinary raster layer.
                    let badge = match () {
                        _ if layer.is_smart() => Some("S"),
                        _ if layer.is_shape() => Some("V"),
                        _ => None,
                    };
                    let collapsed = matches!(
                        &layer.kind,
                        sable_core::layer::LayerKind::Group {
                            collapsed: true,
                            ..
                        }
                    );
                    let is_text = layer.text.is_some();
                    let adjustment = match &layer.kind {
                        sable_core::layer::LayerKind::Adjustment { adjustment } => {
                            Some(adjustment.clone())
                        }
                        _ => None,
                    };
                    // Groups and adjustment layers have no picture of their
                    // own; a small glyph says what they are instead.
                    let thumb = if is_group || is_adjustment {
                        None
                    } else {
                        self.thumbs.get(&id).cloned()
                    };

                    let fill = if is_active {
                        accent.gamma_multiply(0.30)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let frame = egui::Frame::none()
                        .fill(fill)
                        .stroke(if is_active {
                            egui::Stroke::new(1.0_f32, accent)
                        } else {
                            egui::Stroke::NONE
                        })
                        .inner_margin(egui::Margin::symmetric(5.0, 4.0))
                        .rounding(5.0);

                    let resp = frame
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if depth > 0 {
                                    ui.add_space(depth as f32 * 14.0);
                                }
                                if is_group {
                                    let arrow = if collapsed { "▸" } else { "▾" };
                                    if ui
                                        .add(egui::Button::new(arrow).frame(false))
                                        .on_hover_text(if collapsed {
                                            "Expand"
                                        } else {
                                            "Collapse"
                                        })
                                        .clicked()
                                    {
                                        action = Some(Command::SetGroupCollapsed {
                                            layer: id,
                                            collapsed: !collapsed,
                                        });
                                    }
                                }
                                let mut vis = visible;
                                if ui
                                    .checkbox(&mut vis, "")
                                    .on_hover_text(if visible { "Hide" } else { "Show" })
                                    .changed()
                                {
                                    action = Some(Command::SetLayerVisible {
                                        layer: Some(id),
                                        visible: vis,
                                    });
                                }
                                // The thumbnail, on the transparency check so
                                // an empty layer reads as empty.
                                let (tr, _) = ui.allocate_exact_size(
                                    egui::vec2(46.0, 34.0),
                                    egui::Sense::hover(),
                                );
                                if let Some(checker) = &self.checker {
                                    ui.painter().image(
                                        checker.id(),
                                        tr,
                                        egui::Rect::from_min_size(
                                            egui::Pos2::ZERO,
                                            egui::vec2(tr.width() / 12.0, tr.height() / 12.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                }
                                if let Some(t) = &thumb {
                                    // Fit the preview inside the slot without
                                    // stretching it.
                                    let s = t.size_vec2();
                                    let k = (tr.width() / s.x).min(tr.height() / s.y);
                                    let fitted = egui::Rect::from_center_size(tr.center(), s * k);
                                    ui.painter().image(
                                        t.id(),
                                        fitted,
                                        egui::Rect::from_min_max(
                                            egui::Pos2::ZERO,
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                }
                                if let Some(mark) = badge {
                                    // Small, in the corner, over the preview:
                                    // the thumbnail is still the useful part.
                                    let corner = egui::Rect::from_min_size(
                                        tr.left_top(),
                                        egui::Vec2::splat(12.0),
                                    );
                                    ui.painter().rect_filled(corner, 2.0, accent);
                                    ui.painter().text(
                                        corner.center(),
                                        egui::Align2::CENTER_CENTER,
                                        mark,
                                        egui::FontId::proportional(9.0),
                                        crate::theme::SELECTED_TEXT,
                                    );
                                }
                                if is_group || is_adjustment {
                                    // A filled chip with an initial reads at
                                    // this size where an icon would not.
                                    ui.painter().rect_filled(
                                        tr,
                                        2.0,
                                        ui.visuals().widgets.inactive.bg_fill,
                                    );
                                    ui.painter().text(
                                        tr.center(),
                                        egui::Align2::CENTER_CENTER,
                                        if is_group { "G" } else { "A" },
                                        egui::FontId::proportional(15.0),
                                        if is_adjustment {
                                            accent
                                        } else {
                                            ui.visuals().text_color()
                                        },
                                    );
                                }
                                ui.painter().rect_stroke(
                                    tr,
                                    2.0,
                                    egui::Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
                                );

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        if clipped {
                                            ui.label(RichText::new("⌐").small().color(accent))
                                                .on_hover_text("Clipped to the layer below");
                                        }
                                        ui.label(RichText::new(&name).color(if is_active {
                                            crate::theme::SELECTED_TEXT
                                        } else {
                                            ui.visuals().text_color()
                                        }));
                                    });
                                    let mut notes: Vec<String> = Vec::new();
                                    if blend != BlendMode::Normal {
                                        notes.push(blend.label().to_string());
                                    }
                                    if opacity < 1.0 {
                                        notes.push(format!("{:.0}%", opacity * 100.0));
                                    }
                                    if has_mask {
                                        notes.push("mask".into());
                                    }
                                    if !style.is_empty() {
                                        notes.push(style.summary().to_lowercase());
                                    }
                                    if locked {
                                        notes.push("locked".into());
                                    }
                                    if !notes.is_empty() {
                                        let sub = RichText::new(notes.join(" · ")).small();
                                        // On the accent row the sub-label has
                                        // to lighten, not fade: `weak()` on a
                                        // filled row is what made it
                                        // unreadable before.
                                        ui.label(if is_active {
                                            sub.color(
                                                crate::theme::SELECTED_TEXT.gamma_multiply(0.85),
                                            )
                                        } else {
                                            sub.color(self.theme.dim_text())
                                        });
                                    }
                                });
                            });
                        })
                        .response;

                    let resp = resp.interact(egui::Sense::click());
                    if resp.clicked() {
                        action = Some(Command::SelectLayer { layer: id });
                    }
                    if resp.double_clicked() {
                        match &adjustment {
                            Some(a) => {
                                action = Some(Command::SelectLayer { layer: id });
                                edit_adjustment = Some(a.clone());
                            }
                            None if is_text => edit_text = Some(id),
                            None => rename = Some((id, name.clone())),
                        }
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Rename…").clicked() {
                            rename = Some((id, name.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Layer style…").clicked() {
                            style_for = Some(style);
                            action = Some(Command::SelectLayer { layer: id });
                            ui.close_menu();
                        }
                        if ui.button(if locked { "Unlock" } else { "Lock" }).clicked() {
                            action = Some(Command::SetLayerLocked {
                                layer: Some(id),
                                locked: !locked,
                            });
                            ui.close_menu();
                        }
                        if ui
                            .button(if clipped {
                                "Release clipping"
                            } else {
                                "Clip to layer below"
                            })
                            .clicked()
                        {
                            action = Some(Command::SetLayerClipped {
                                layer: Some(id),
                                clipped: !clipped,
                            });
                            ui.close_menu();
                        }
                        if is_text && ui.button("Edit text…").clicked() {
                            edit_text = Some(id);
                            ui.close_menu();
                        }
                        if is_adjustment && ui.button("Edit adjustment…").clicked() {
                            action = Some(Command::SelectLayer { layer: id });
                            edit_adjustment = adjustment.clone();
                            ui.close_menu();
                        }
                        ui.separator();
                        if depth > 0 && ui.button("Move out of group").clicked() {
                            group_move = Some((id, None));
                            ui.close_menu();
                        }
                        let groups: Vec<(LayerId, String)> = self
                            .doc
                            .flattened()
                            .iter()
                            .filter(|(l, _)| l.is_group() && l.id != id)
                            .map(|(l, _)| (l.id, l.name.clone()))
                            .collect();
                        if !groups.is_empty() {
                            ui.menu_button("Move into group", |ui| {
                                for (gid, gname) in groups {
                                    if ui.button(gname).clicked() {
                                        group_move = Some((id, Some(gid)));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                        ui.separator();
                        if ui.button("Duplicate").clicked() {
                            action = Some(Command::DuplicateLayer { layer: Some(id) });
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(count > 1, egui::Button::new("Delete"))
                            .clicked()
                        {
                            action = Some(Command::DeleteLayer { layer: Some(id) });
                            ui.close_menu();
                        }
                    });

                    // Reorder controls, on the active row only, to keep the
                    // list quiet.
                    if is_active {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            if crate::icons::arrow_button(ui, true, "Bring forward").clicked() {
                                action = Some(Command::ReorderLayer {
                                    layer: Some(id),
                                    delta: 1,
                                });
                            }
                            if crate::icons::arrow_button(ui, false, "Send backward").clicked() {
                                action = Some(Command::ReorderLayer {
                                    layer: Some(id),
                                    delta: -1,
                                });
                            }
                            if ui
                                .small_button("Style")
                                .on_hover_text("Layer effects")
                                .clicked()
                            {
                                style_for = Some(style);
                            }
                            let mut clip = clipped;
                            if ui
                                .checkbox(&mut clip, "Clip")
                                .on_hover_text("Clip to the layer below")
                                .changed()
                            {
                                action = Some(Command::SetLayerClipped {
                                    layer: Some(id),
                                    clipped: clip,
                                });
                            }
                        });
                    }
                    ui.add_space(2.0);
                }
            });

        if let Some(cmd) = action {
            self.run(cmd);
        }
        if let Some((id, name)) = rename {
            self.dialog = Some(Dialog::rename_layer(id, name));
        }
        if let Some(id) = edit_text {
            self.edit_text_layer(id);
        }
        if let Some(style) = style_for {
            self.dialog = Some(Dialog::style(style));
        }
        if let Some(a) = edit_adjustment {
            self.dialog = Some(Dialog::edit_adjustment_layer(a));
        }
        if let Some((layer, group)) = group_move {
            self.run(Command::MoveToGroup { layer, group });
        }
        ui.separator();
    }

    fn history_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("History").strong());
        let cursor = self.history.cursor();
        let labels: Vec<String> = self.history.labels().map(|s| s.to_string()).collect();
        let mut jump = None;
        let mut source = None;
        egui::ScrollArea::vertical()
            .id_salt("history_scroll")
            .max_height(180.0)
            .show(ui, |ui| {
                for (i, label) in labels.iter().enumerate() {
                    let text = if i > cursor {
                        RichText::new(label).weak().italics()
                    } else {
                        RichText::new(label)
                    };
                    ui.horizontal(|ui| {
                        let marked = i == self.history_source;
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                        let col = if marked {
                            self.theme.accent()
                        } else if resp.hovered() {
                            ui.visuals().widgets.hovered.fg_stroke.color
                        } else {
                            ui.visuals().widgets.noninteractive.bg_stroke.color
                        };
                        ui.painter().rect(
                            r.shrink(3.0),
                            2.0,
                            if marked {
                                col
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                            egui::Stroke::new(1.0_f32, col),
                        );
                        if resp.on_hover_text("Source for the History Brush").clicked() {
                            source = Some(i);
                        }
                        if ui.selectable_label(i == cursor, text).clicked() {
                            jump = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = source {
            self.history_source = i;
        }
        if let Some(i) = jump {
            self.jump_history(i);
        }
        ui.label(
            RichText::new(format!(
                "{} steps · {:.0} MB",
                self.history.len(),
                self.history.total_bytes() as f32 / 1_048_576.0
            ))
            .weak()
            .small(),
        );
    }

    pub fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(self.theme.chrome()))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{:.0}%", self.view.zoom * 100.0));
                    ui.separator();
                    ui.label(format!("{} × {} px", self.doc.width, self.doc.height));
                    ui.separator();
                    ui.label(format!(
                        "{} layer{}",
                        self.doc.layers.len(),
                        if self.doc.layers.len() == 1 { "" } else { "s" }
                    ));
                    if let Some((x, y)) = self.hover_doc {
                        ui.separator();
                        ui.label(format!("{}, {}", x.floor() as i64, y.floor() as i64));
                    }
                    if self.doc.selection.is_some() {
                        ui.separator();
                        ui.label("Selection");
                    }
                    if self.transform.is_some() {
                        ui.separator();
                        ui.colored_label(self.theme.accent(), "Transforming — Enter to apply");
                    }
                    if self.clipboard.is_some() {
                        ui.separator();
                        ui.label(RichText::new("Clipboard").weak());
                    }
                    ui.separator();
                    match &self.error_text {
                        Some(e) => {
                            ui.colored_label(Color32::from_rgb(235, 120, 90), e);
                        }
                        None => {
                            ui.label(RichText::new(&self.status_text).weak());
                        }
                    }
                });
            });
    }
}

/// Paints a sample stroke and returns it as a white-on-transparent image,
/// so the caller can tint it to whatever the theme wants.
fn sample_stroke(brush: sable_core::paint::Brush, w: u32, h: u32) -> Option<egui::ColorImage> {
    if w < 8 || h < 8 {
        return None;
    }
    // Keep the sample inside the swatch however large the brush is set.
    let size = brush.size.min(h as f32 * 0.55);
    let mut stroke = sable_core::paint::Stroke::with_mode(
        w,
        h,
        sable_core::paint::Brush { size, ..brush },
        sable_core::color::Rgba::BLACK,
        sable_core::paint::StrokeMode::Paint,
    );
    stroke.set_seed(0x5AB1E);

    // A gentle arc rather than a straight line: it shows how the tip behaves
    // as the direction changes, which is the point of a flat nib.
    let steps = 64;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = size * 0.6 + t * (w as f32 - size * 1.2);
        let y = h as f32 / 2.0 + (t * std::f32::consts::PI * 2.0).sin() * h as f32 * 0.2;
        stroke.add_point(x, y, 1.0);
    }

    let pixels: Vec<u8> = stroke
        .coverage()
        .iter()
        .flat_map(|c| [255, 255, 255, *c])
        .collect();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &pixels,
    ))
}

/// "Brush  (B)" for a tool with a letter, and the menu route for the rest.
fn tool_tip(tool: Tool) -> String {
    match (tool.shortcut(), tool) {
        (Some(c), _) => format!("{}  ({})", tool.label(), c),
        (None, Tool::Transform) => format!("{}  (Ctrl+T)", tool.label()),
        (None, Tool::Liquify) => format!("{}  (Shift+Ctrl+X)", tool.label()),
        (None, _) => tool.label().to_string(),
    }
}
