//! Modal dialogs: adjustments and filters with a live preview on the canvas,
//! plus the document, colour, type, transform and layer-style dialogs.
//!
//! A preview works by keeping the active layer's pixels from before the dialog
//! opened and re-applying the operation from that snapshot every time a
//! control moves. Cancelling restores the snapshot, so a preview can never
//! leave a half-applied edit behind.

use crate::app::App;
use crate::widgets::{self, ColorPickerState, CurveEditState};
use egui::RichText;
use sable_core::adjust::ColorRange;
use sable_core::curves::{Channel, Curves};
use sable_core::prelude::*;
use sable_core::style::{ColorOverlay, DropShadow, Glow, LayerStyle, StrokeStyle};
use sable_core::text::TextAlign;

pub const ADJUSTMENT_COUNT: usize = ADJUSTMENTS.len();

// These wrap a whole `Dialog`, so the variants differ in size. A menu holds
// only a handful of entries and reads one of them per click, so boxing would
// add an allocation and indirection to save nothing.
#[allow(clippy::large_enum_variant)]
pub enum AdjustmentEntry {
    Dialog(Dialog),
    Direct(Adjustment),
}

// These wrap a whole `Dialog`, so the variants differ in size. A menu holds
// only a handful of entries and reads one of them per click, so boxing would
// add an allocation and indirection to save nothing.
#[allow(clippy::large_enum_variant)]
pub enum FilterEntry {
    Dialog(Dialog),
    Direct(Filter),
}

/// The adjustment a menu entry stands for, with its default settings.
///
/// Adjustment *layers* need the value itself rather than a dialog, because
/// the layer is created first and tuned afterwards.
pub fn adjustment_of(entry: AdjustmentEntry) -> Adjustment {
    match entry {
        AdjustmentEntry::Direct(a) => a,
        AdjustmentEntry::Dialog(Dialog::Adjust { adjustment, .. }) => adjustment,
        AdjustmentEntry::Dialog(_) => Adjustment::Invert,
    }
}

/// A menu entry: its label and a constructor for what it opens.
pub type AdjustmentMenuItem = (&'static str, fn() -> AdjustmentEntry);
pub type FilterMenuItem = (&'static str, fn() -> FilterEntry);

/// The Image ▸ Adjustments menu.
pub const ADJUSTMENTS: &[AdjustmentMenuItem] = &[
    ("Curves…\tCtrl+M", || {
        AdjustmentEntry::Dialog(Dialog::curves())
    }),
    ("Levels…\tCtrl+L", || {
        AdjustmentEntry::Dialog(Dialog::levels())
    }),
    ("Brightness/Contrast…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::BrightnessContrast {
            brightness: 0.0,
            contrast: 0.0,
        }))
    }),
    ("Exposure…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::Exposure { stops: 0.0 }))
    }),
    ("Hue/Saturation…\tCtrl+U", || {
        AdjustmentEntry::Dialog(Dialog::hue_saturation())
    }),
    ("Vibrance…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::Vibrance { amount: 25.0 }))
    }),
    ("Color Balance…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::ColorBalance {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
        }))
    }),
    ("Channel Mixer…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::ChannelMixer {
            red: 1.0,
            green: 1.0,
            blue: 1.0,
        }))
    }),
    ("Gradient Map…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::GradientMap {
            shadow: Rgba::BLACK,
            highlight: Rgba::WHITE,
        }))
    }),
    ("Shadows/Highlights…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::ShadowsHighlights {
            shadows: 35.0,
            highlights: 0.0,
        }))
    }),
    ("Photo Filter…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::PhotoFilter {
            color: Rgba::rgb(236, 138, 0),
            density: 25.0,
        }))
    }),
    ("Black & White…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::BlackWhite {
            reds: 40.0,
            yellows: 60.0,
            greens: 40.0,
            cyans: 60.0,
            blues: 20.0,
            magentas: 80.0,
        }))
    }),
    ("Selective Color…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::SelectiveColor {
            range: ColorRange::Reds,
            cyan: 0.0,
            magenta: 0.0,
            yellow: 0.0,
            black: 0.0,
        }))
    }),
    ("Posterize…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::Posterize { levels: 4 }))
    }),
    ("Threshold…", || {
        AdjustmentEntry::Dialog(Dialog::adjustment(Adjustment::Threshold { level: 128 }))
    }),
    ("Invert\tCtrl+I", || {
        AdjustmentEntry::Direct(Adjustment::Invert)
    }),
    ("Desaturate", || {
        AdjustmentEntry::Direct(Adjustment::Desaturate)
    }),
    ("Sepia", || AdjustmentEntry::Direct(Adjustment::Sepia)),
];

/// The Filter menu.
pub const FILTERS: &[FilterMenuItem] = &[
    ("Gaussian Blur…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::GaussianBlur { radius: 4.0 }))
    }),
    ("Motion Blur…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::MotionBlur {
            angle: 0.0,
            distance: 12.0,
        }))
    }),
    ("Unsharp Mask…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Sharpen {
            amount: 1.0,
            radius: 2.0,
        }))
    }),
    ("Add Noise…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::AddNoise {
            amount: 15.0,
            monochrome: true,
        }))
    }),
    ("Pixelate (Mosaic)…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Pixelate { size: 8 }))
    }),
    ("Oil Paint…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::OilPaint {
            radius: 3,
            levels: 20,
        }))
    }),
    ("Crystallize…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Crystallize { size: 20 }))
    }),
    ("Twirl…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Twirl { angle: 120.0 }))
    }),
    ("Ripple…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Ripple {
            amount: 6.0,
            size: 24.0,
        }))
    }),
    ("Wave…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Wave {
            amplitude: 8.0,
            wavelength: 60.0,
        }))
    }),
    ("High Pass…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::HighPass { radius: 4.0 }))
    }),
    ("Halftone…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Halftone { size: 8 }))
    }),
    ("Solarize", || FilterEntry::Direct(Filter::Solarize)),
    ("Clouds…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Clouds { scale: 80.0 }))
    }),
    ("Pinch / Bulge…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Bulge { amount: 40.0 }))
    }),
    ("Vignette…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Vignette { amount: 50.0 }))
    }),
    ("Median…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::Median { radius: 2 }))
    }),
    ("Lens Blur…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::LensBlur { radius: 6.0 }))
    }),
    ("Surface Blur…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::SurfaceBlur {
            radius: 4.0,
            threshold: 30.0,
        }))
    }),
    ("Smart Sharpen…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::SmartSharpen {
            amount: 1.5,
            radius: 1.5,
            reduce_noise: 20.0,
        }))
    }),
    ("Lens Correction…", || {
        FilterEntry::Dialog(Dialog::filter(Filter::LensCorrection { distortion: 10.0 }))
    }),
    ("Emboss", || FilterEntry::Direct(Filter::Emboss)),
    ("Find Edges", || FilterEntry::Direct(Filter::FindEdges)),
];

/// Extra state an adjustment dialog needs beyond its parameters.
#[derive(Debug, Default)]
pub struct AdjustExtras {
    pub channel: Channel,
    pub curve_state: CurveEditState,
}

/// A modal dialog, and the state it needs.
pub enum Dialog {
    NewImage {
        width: u32,
        height: u32,
        background: usize,
    },
    ImageSize {
        width: u32,
        height: u32,
        link: bool,
        ratio: f32,
    },
    CanvasSize {
        width: u32,
        height: u32,
        anchor_center: bool,
    },
    /// View > New Guide: a guide at an exact position.
    NewGuide {
        vertical: bool,
        position: f32,
    },
    /// Image > Content-Aware Scale: shrink by removing quiet seams.
    ContentAwareScale {
        width: u32,
        height: u32,
        /// The size when the dialog opened; it can only shrink from here.
        from: (u32, u32),
    },
    RenameLayer {
        id: LayerId,
        name: String,
    },
    Feather {
        radius: u32,
    },
    /// Color Range: pick the colour to select by.
    ColorRange {
        color: Rgba,
        fuzziness: u8,
    },
    /// Select Similar (`grow` false) or Grow (`grow` true).
    Tolerance {
        grow: bool,
        tolerance: u8,
    },
    Smooth {
        radius: u32,
    },
    /// Image > Adjustments > Match Color: borrow another image's colours.
    MatchColor {
        /// The file's name and its flattened pixels, once chosen.
        source: Option<(String, Pixmap)>,
        intensity: f32,
        luminance: f32,
        neutralize: bool,
        error: Option<String>,
    },
    /// Filter > Blur Gallery: one of five blurs, previewed live.
    BlurGallery {
        spec: sable_core::blurgallery::BlurSpec,
        before: Option<Pixmap>,
    },
    /// Filter > Filter Gallery: a stack of filters applied as one step.
    FilterGallery {
        stack: Vec<Filter>,
        selected: usize,
        before: Option<Pixmap>,
    },
    /// The gradient editor, opened from the Gradient tool's options.
    GradientEditor {
        stops: Vec<sable_core::paint::GradientStop>,
        selected: usize,
    },
    /// Select and Mask's edge controls.
    Refine {
        smooth: u32,
        feather: u32,
        contrast: f32,
        shift: i32,
    },
    PickColor {
        foreground: bool,
        color: Rgba,
        state: ColorPickerState,
    },
    /// A live-previewed adjustment. `before` is the layer as it was.
    Adjust {
        adjustment: Adjustment,
        before: Option<Pixmap>,
        extras: AdjustExtras,
    },
    /// A live-previewed filter.
    Filtering {
        filter: Filter,
        before: Option<Pixmap>,
        preview_ready: bool,
    },
    /// Non-destructive layer effects, previewed live.
    Style {
        style: LayerStyle,
        before: Option<LayerStyle>,
        applied: bool,
    },
    /// Setting a run of text, placed at `at` in document coordinates.
    Type {
        at: (f32, f32),
        /// `Some` when an existing live text layer is being edited.
        layer: Option<sable_core::layer::LayerId>,
    },
    /// Re-tuning an adjustment layer that already exists.
    EditAdjustmentLayer {
        adjustment: Adjustment,
        /// The value the layer held when the dialog opened, so Cancel can put
        /// it back.
        before: Option<Adjustment>,
        extras: AdjustExtras,
    },
    /// Free Transform, previewed live on the layer.
    Transform {
        transform: sable_core::transform::Transform,
        before: Option<Pixmap>,
    },
}

impl Dialog {
    pub fn new_image() -> Dialog {
        Dialog::NewImage {
            width: 1280,
            height: 800,
            background: 0,
        }
    }

    pub fn image_size(w: u32, h: u32) -> Dialog {
        Dialog::ImageSize {
            width: w,
            height: h,
            link: true,
            ratio: w as f32 / h.max(1) as f32,
        }
    }

    pub fn new_guide() -> Dialog {
        Dialog::NewGuide {
            vertical: true,
            position: 0.0,
        }
    }

    pub fn content_aware_scale(w: u32, h: u32) -> Dialog {
        Dialog::ContentAwareScale {
            width: w,
            height: h,
            from: (w, h),
        }
    }

    pub fn canvas_size(w: u32, h: u32) -> Dialog {
        Dialog::CanvasSize {
            width: w,
            height: h,
            anchor_center: true,
        }
    }

    pub fn rename_layer(id: LayerId, name: String) -> Dialog {
        Dialog::RenameLayer { id, name }
    }

    pub fn feather() -> Dialog {
        Dialog::Feather { radius: 4 }
    }

    pub fn color_range(color: Rgba) -> Dialog {
        Dialog::ColorRange {
            color,
            fuzziness: 40,
        }
    }

    pub fn tolerance(grow: bool) -> Dialog {
        Dialog::Tolerance {
            grow,
            tolerance: 32,
        }
    }

    pub fn match_color() -> Dialog {
        Dialog::MatchColor {
            source: None,
            intensity: 100.0,
            luminance: 100.0,
            neutralize: false,
            error: None,
        }
    }

    pub fn smooth() -> Dialog {
        Dialog::Smooth { radius: 3 }
    }

    pub fn blur_gallery(kind: usize, w: u32, h: u32) -> Dialog {
        Dialog::BlurGallery {
            spec: crate::gallery::default_blur(kind, w, h),
            before: None,
        }
    }

    pub fn filter_gallery() -> Dialog {
        Dialog::FilterGallery {
            stack: vec![Filter::GaussianBlur { radius: 4.0 }],
            selected: 0,
            before: None,
        }
    }

    pub fn gradient_editor(stops: Vec<sable_core::paint::GradientStop>) -> Dialog {
        Dialog::GradientEditor { stops, selected: 0 }
    }

    /// The filter a `Filtering` dialog holds, for the Filter Gallery's menu.
    pub fn filter_value(&self) -> Option<Filter> {
        match self {
            Dialog::Filtering { filter, .. } => Some(*filter),
            _ => None,
        }
    }

    pub fn refine() -> Dialog {
        Dialog::Refine {
            smooth: 0,
            feather: 0,
            contrast: 0.0,
            shift: 0,
        }
    }

    pub fn pick_color(foreground: bool, current: Rgba) -> Dialog {
        Dialog::PickColor {
            foreground,
            color: current,
            state: ColorPickerState::default(),
        }
    }

    pub fn adjustment(a: Adjustment) -> Dialog {
        Dialog::Adjust {
            adjustment: a,
            before: None,
            extras: AdjustExtras::default(),
        }
    }

    pub fn curves() -> Dialog {
        Dialog::adjustment(Adjustment::Curves {
            curves: Curves::default(),
        })
    }

    pub fn levels() -> Dialog {
        Dialog::adjustment(Adjustment::Levels {
            black: 0,
            white: 255,
            gamma: 1.0,
        })
    }

    pub fn hue_saturation() -> Dialog {
        Dialog::adjustment(Adjustment::HueSaturation {
            hue: 0.0,
            saturation: 0.0,
            lightness: 0.0,
        })
    }

    pub fn filter(f: Filter) -> Dialog {
        Dialog::Filtering {
            filter: f,
            before: None,
            preview_ready: false,
        }
    }

    pub fn style(current: LayerStyle) -> Dialog {
        Dialog::Style {
            style: current,
            before: None,
            applied: false,
        }
    }

    pub fn text_at(at: (f32, f32)) -> Dialog {
        Dialog::Type { at, layer: None }
    }

    pub fn edit_text(at: (f32, f32), layer: sable_core::layer::LayerId) -> Dialog {
        Dialog::Type {
            at,
            layer: Some(layer),
        }
    }

    pub fn edit_adjustment_layer(a: Adjustment) -> Dialog {
        Dialog::EditAdjustmentLayer {
            adjustment: a.clone(),
            before: Some(a),
            extras: AdjustExtras::default(),
        }
    }

    pub fn transform() -> Dialog {
        Dialog::Transform {
            transform: sable_core::transform::Transform::default(),
            before: None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Dialog::NewImage { .. } => "New Image",
            Dialog::ImageSize { .. } => "Image Size",
            Dialog::CanvasSize { .. } => "Canvas Size",
            Dialog::ContentAwareScale { .. } => "Content-Aware Scale",
            Dialog::NewGuide { .. } => "New Guide",
            Dialog::RenameLayer { .. } => "Rename Layer",
            Dialog::Feather { .. } => "Feather Selection",
            Dialog::ColorRange { .. } => "Color Range",
            Dialog::Tolerance { grow: false, .. } => "Select Similar",
            Dialog::Tolerance { grow: true, .. } => "Grow Selection",
            Dialog::Smooth { .. } => "Smooth Selection",
            Dialog::MatchColor { .. } => "Match Color",
            Dialog::BlurGallery { .. } => "Blur Gallery",
            Dialog::FilterGallery { .. } => "Filter Gallery",
            Dialog::GradientEditor { .. } => "Gradient Editor",
            Dialog::Refine { .. } => "Refine Edge",
            Dialog::PickColor { .. } => "Colour Picker",
            Dialog::Adjust { adjustment, .. } => adjustment.label(),
            Dialog::Filtering { filter, .. } => filter.label(),
            Dialog::Style { .. } => "Layer Style",
            Dialog::Type { layer: Some(_), .. } => "Edit Text",
            Dialog::Type { .. } => "Type",
            Dialog::EditAdjustmentLayer { adjustment, .. } => adjustment.label(),
            Dialog::Transform { .. } => "Free Transform",
        }
    }

    fn previews(&self) -> bool {
        matches!(
            self,
            Dialog::Adjust { .. }
                | Dialog::Filtering { .. }
                | Dialog::BlurGallery { .. }
                | Dialog::FilterGallery { .. }
                | Dialog::Style { .. }
                | Dialog::Transform { .. }
                | Dialog::EditAdjustmentLayer { .. }
        )
    }

    /// Dialogs wide enough to need more room than the default.
    fn width(&self) -> f32 {
        match self {
            Dialog::Adjust {
                adjustment: Adjustment::Curves { .. },
                ..
            } => 300.0,
            Dialog::PickColor { .. } => 250.0,
            Dialog::Style { .. } => 360.0,
            Dialog::BlurGallery { .. } | Dialog::FilterGallery { .. } => 400.0,
            Dialog::GradientEditor { .. } => 420.0,
            Dialog::Type { .. } => 380.0,
            _ => 330.0,
        }
    }
}

/// Draws whichever dialog is open and applies its result.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if app.dialog.is_none() {
        crate::motion::rearm(ctx, egui::Id::new("dialog.open"));
        return;
    }
    let mut dialog = app.dialog.take().expect("checked above");
    let mut outcome = Outcome::Stay;
    let accent = app.theme.accent();
    // Captured before the window borrows the app mutably.
    let histogram = app.histogram_for_dialog(&dialog);
    let font_families = app.font_families();

    let window = egui::Window::new(dialog.title())
        .collapsible(false)
        .resizable(false);
    // The Blur Gallery's handles sit on the picture, so its window starts to
    // the side, where it does not cover them, and can be moved.
    let window = if matches!(dialog, Dialog::BlurGallery { .. }) {
        window.default_pos(egui::pos2(ctx.screen_rect().right() - 780.0, 90.0))
    } else {
        window.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
    };
    window.show(ctx, |ui| {
        crate::motion::open_fade(ui, egui::Id::new("dialog.open"));
        ui.set_min_width(dialog.width());
        let mut changed = false;
        match &mut dialog {
            Dialog::NewImage {
                width,
                height,
                background,
            } => {
                size_row(ui, "Width", width);
                size_row(ui, "Height", height);
                ui.label("Background:");
                egui::ComboBox::from_id_salt("background")
                    .selected_text(["White", "Background colour", "Transparent"][*background])
                    .show_ui(ui, |ui| {
                        for (i, name) in ["White", "Background colour", "Transparent"]
                            .iter()
                            .enumerate()
                        {
                            ui.selectable_value(background, i, *name);
                        }
                    });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, w, h) in [
                        ("1080²", 1080u32, 1080u32),
                        ("Full HD", 1920, 1080),
                        ("4K", 3840, 2160),
                        ("A4 @300", 2480, 3508),
                    ] {
                        if ui.small_button(label).clicked() {
                            *width = w;
                            *height = h;
                        }
                    }
                });
            }
            Dialog::ImageSize {
                width,
                height,
                link,
                ratio,
            } => {
                let before = (*width, *height);
                size_row(ui, "Width", width);
                size_row(ui, "Height", height);
                ui.checkbox(link, "Keep proportions");
                if *link {
                    if *width != before.0 {
                        *height = ((*width as f32 / *ratio).round() as u32).max(1);
                    } else if *height != before.1 {
                        *width = ((*height as f32 * *ratio).round() as u32).max(1);
                    }
                }
                ui.label(RichText::new("Resamples every layer.").weak().small());
            }
            Dialog::CanvasSize {
                width,
                height,
                anchor_center,
            } => {
                size_row(ui, "Width", width);
                size_row(ui, "Height", height);
                ui.checkbox(anchor_center, "Centre the existing image");
                ui.label(
                    RichText::new("Adds or removes space without resampling.")
                        .weak()
                        .small(),
                );
            }
            Dialog::NewGuide { vertical, position } => {
                ui.horizontal(|ui| {
                    ui.label("Orientation");
                    ui.selectable_value(vertical, false, "Horizontal");
                    ui.selectable_value(vertical, true, "Vertical");
                });
                ui.horizontal(|ui| {
                    ui.label("Position");
                    ui.add(
                        egui::DragValue::new(position)
                            .speed(1.0)
                            .range(-100_000.0..=100_000.0)
                            .suffix(" px"),
                    );
                });
            }
            Dialog::ContentAwareScale {
                width,
                height,
                from,
            } => {
                size_row(ui, "Width", width);
                size_row(ui, "Height", height);
                *width = (*width).clamp(1, from.0);
                *height = (*height).clamp(1, from.1);
                ui.label(
                    RichText::new(
                        "Removes the least interesting seams, so faces and edges keep \
                             their shape. It can shrink the picture but not enlarge it.",
                    )
                    .weak()
                    .small(),
                );
            }
            Dialog::RenameLayer { name, .. } => {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(name);
                });
            }
            Dialog::Feather { radius } => {
                ui.add(egui::Slider::new(radius, 0..=100).text("Radius (px)"));
            }
            Dialog::ColorRange { color, fuzziness } => {
                color_row(ui, "Select", color);
                ui.add(egui::Slider::new(fuzziness, 0..=200).text("Fuzziness"));
            }
            Dialog::Tolerance { tolerance, .. } => {
                ui.add(egui::Slider::new(tolerance, 0..=255).text("Tolerance"));
            }
            Dialog::BlurGallery { spec, .. } => {
                changed = crate::gallery::blur_controls(ui, spec, (app.doc.width, app.doc.height));
                ui.label(
                    RichText::new("Pins and points are in image pixels.")
                        .weak()
                        .small(),
                );
            }
            Dialog::FilterGallery {
                stack, selected, ..
            } => {
                changed = crate::gallery::gallery_controls(ui, stack, selected, &mut |ui, f| {
                    filter_controls(ui, f)
                });
            }
            Dialog::GradientEditor { stops, selected } => {
                crate::gallery::gradient_controls(
                    ui,
                    stops,
                    selected,
                    app.opts.foreground,
                    app.opts.background,
                );
            }
            Dialog::MatchColor {
                source,
                intensity,
                luminance,
                neutralize,
                error,
            } => {
                ui.horizontal(|ui| {
                    ui.label("Source:");
                    ui.label(match source {
                        Some((name, _)) => name.as_str(),
                        None => "none chosen",
                    });
                    let others = app.other_documents();
                    if !others.is_empty() {
                        egui::ComboBox::from_id_salt("match-open")
                            .selected_text("Open document")
                            .show_ui(ui, |ui| {
                                for (name, doc) in &others {
                                    if ui.selectable_label(false, name).clicked() {
                                        match doc.composite() {
                                            Ok(px) => {
                                                *error = None;
                                                *source = Some((name.clone(), px));
                                            }
                                            Err(e) => *error = Some(e.to_string()),
                                        }
                                    }
                                }
                            });
                    }
                    if ui.button("Choose image…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("Match colours to")
                            .add_filter("Images", sable_io::OPENABLE_EXTENSIONS)
                            .pick_file()
                        {
                            *error = None;
                            match sable_io::open_any(&path)
                                .and_then(|d| d.composite().map_err(sable_io::IoError::from))
                            {
                                Ok(px) => {
                                    let name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_default();
                                    *source = Some((name, px));
                                }
                                Err(e) => *error = Some(e.to_string()),
                            }
                        }
                    }
                });
                if let Some(e) = error {
                    ui.colored_label(egui::Color32::from_rgb(230, 90, 80), e.as_str());
                }
                ui.add(egui::Slider::new(intensity, 0.0..=100.0).text("Intensity"));
                ui.add(egui::Slider::new(luminance, 0.0..=200.0).text("Luminance"));
                ui.checkbox(neutralize, "Neutralize").on_hover_text(
                    "Remove the picture's colour cast instead of copying the source's",
                );
                ui.label(
                    RichText::new(
                        "Moves this layer's brightness and colour toward the source's. \
                             Only the selection is changed when there is one.",
                    )
                    .weak()
                    .small(),
                );
            }
            Dialog::Smooth { radius } => {
                ui.add(egui::Slider::new(radius, 1..=40).text("Sample radius (px)"));
            }
            Dialog::Refine {
                smooth,
                feather,
                contrast,
                shift,
            } => {
                ui.add(egui::Slider::new(smooth, 0..=40).text("Smooth"));
                ui.add(egui::Slider::new(feather, 0..=100).text("Feather (px)"));
                ui.add(egui::Slider::new(contrast, 0.0..=100.0).text("Contrast (%)"));
                ui.add(egui::Slider::new(shift, -100..=100).text("Shift edge (px)"));
            }
            Dialog::PickColor { color, state, .. } => {
                widgets::color_picker(ui, color, state);
            }
            Dialog::Adjust {
                adjustment, extras, ..
            } => {
                changed = adjustment_controls(ui, adjustment, extras, accent, &histogram);
            }
            Dialog::EditAdjustmentLayer {
                adjustment, extras, ..
            } => {
                changed = adjustment_controls(ui, adjustment, extras, accent, &histogram);
                ui.label(
                    RichText::new("This layer re-colours everything beneath it.")
                        .weak()
                        .small(),
                );
            }
            Dialog::Filtering {
                filter,
                preview_ready,
                ..
            } => {
                changed = filter_controls(ui, filter);
                if !*preview_ready {
                    changed = true;
                    *preview_ready = true;
                }
            }
            Dialog::Style { style, applied, .. } => {
                changed = style_controls(ui, style);
                if !*applied {
                    changed = true;
                    *applied = true;
                }
            }
            Dialog::Type { .. } => {
                changed = type_controls(ui, app, &font_families);
            }
            Dialog::Transform { transform, .. } => {
                changed = transform_controls(ui, transform);
            }
        }

        if dialog.previews() {
            ui.label(
                RichText::new("The preview is live on the canvas.")
                    .weak()
                    .small(),
            );
            if changed {
                outcome = Outcome::Preview;
            }
        }

        ui.add_space(crate::theme::space::ITEM);
        ui.separator();
        ui.horizontal(|ui| {
            // Confirm and cancel share one width, so the pair reads as a
            // pair however long the labels are.
            let footer = egui::vec2(
                crate::theme::space::DIALOG_BUTTON_W,
                crate::theme::space::CONTROL_H,
            );
            if ui.add_sized(footer, egui::Button::new("OK")).clicked() {
                outcome = Outcome::Accept;
            }
            if ui.add_sized(footer, egui::Button::new("Cancel")).clicked() {
                outcome = Outcome::Cancel;
            }
            if let Dialog::Adjust {
                adjustment, extras, ..
            } = &mut dialog
            {
                if ui.button("Reset").clicked() {
                    reset_adjustment(adjustment, extras);
                    outcome = Outcome::Preview;
                }
            }
            if let Dialog::Transform { transform, .. } = &mut dialog {
                if ui.button("Reset").clicked() {
                    *transform = sable_core::transform::Transform::default();
                    outcome = Outcome::Preview;
                }
            }
        });
    });

    // Escape and Enter work as they do in every dialog, unless a text field
    // has the keyboard, where Enter belongs to the field.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = Outcome::Cancel;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !ctx.wants_keyboard_input() {
        outcome = Outcome::Accept;
    }

    match outcome {
        Outcome::Stay => app.dialog = Some(dialog),
        Outcome::Preview => {
            update_preview(app, &mut dialog);
            app.dialog = Some(dialog);
        }
        Outcome::Cancel => {
            restore_preview(app, &mut dialog);
            app.status("Cancelled".into());
        }
        Outcome::Accept => {
            restore_preview(app, &mut dialog);
            accept(app, dialog);
        }
    }
}

enum Outcome {
    Stay,
    Preview,
    Cancel,
    Accept,
}

fn reset_adjustment(a: &mut Adjustment, extras: &mut AdjustExtras) {
    let neutral = match &*a {
        Adjustment::Curves { .. } => Adjustment::Curves {
            curves: Curves::default(),
        },
        Adjustment::Levels { .. } => Adjustment::Levels {
            black: 0,
            white: 255,
            gamma: 1.0,
        },
        Adjustment::BrightnessContrast { .. } => Adjustment::BrightnessContrast {
            brightness: 0.0,
            contrast: 0.0,
        },
        Adjustment::Exposure { .. } => Adjustment::Exposure { stops: 0.0 },
        Adjustment::HueSaturation { .. } => Adjustment::HueSaturation {
            hue: 0.0,
            saturation: 0.0,
            lightness: 0.0,
        },
        Adjustment::Vibrance { .. } => Adjustment::Vibrance { amount: 0.0 },
        Adjustment::ColorBalance { .. } => Adjustment::ColorBalance {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
        },
        Adjustment::ChannelMixer { .. } => Adjustment::ChannelMixer {
            red: 1.0,
            green: 1.0,
            blue: 1.0,
        },
        Adjustment::Posterize { .. } => Adjustment::Posterize { levels: 4 },
        Adjustment::Threshold { .. } => Adjustment::Threshold { level: 128 },
        Adjustment::GradientMap { .. } => Adjustment::GradientMap {
            shadow: Rgba::BLACK,
            highlight: Rgba::WHITE,
        },
        other => other.clone(),
    };
    *a = neutral;
    extras.curve_state = CurveEditState::default();
}

/// Applies the dialog's operation to the active layer, from the snapshot taken
/// when the dialog opened.
pub(crate) fn update_preview(app: &mut App, dialog: &mut Dialog) {
    match dialog {
        Dialog::Adjust {
            adjustment, before, ..
        } => {
            let Some(base) = snapshot_pixels(app, before) else {
                return;
            };
            if let Ok(layer) = app.doc.active_layer_mut() {
                layer.pixels = base;
            }
            let a = adjustment.clone();
            // Reuse the command so the preview and the committed edit go
            // through identical code.
            let _ = Command::Adjust { adjustment: a }.apply(&mut app.doc);
        }
        Dialog::Filtering { filter, before, .. } => {
            let Some(base) = snapshot_pixels(app, before) else {
                return;
            };
            if let Ok(layer) = app.doc.active_layer_mut() {
                layer.pixels = base;
            }
            let f = *filter;
            let _ = Command::ApplyFilter { filter: f }.apply(&mut app.doc);
        }
        Dialog::BlurGallery { spec, before } => {
            let Some(base) = snapshot_pixels(app, before) else {
                return;
            };
            if let Ok(layer) = app.doc.active_layer_mut() {
                layer.pixels = base;
            }
            let _ = Command::BlurGallery { spec: spec.clone() }.apply(&mut app.doc);
        }
        Dialog::FilterGallery { stack, before, .. } => {
            let Some(base) = snapshot_pixels(app, before) else {
                return;
            };
            if let Ok(layer) = app.doc.active_layer_mut() {
                layer.pixels = base;
            }
            let _ = gallery_command(stack).apply(&mut app.doc);
        }
        Dialog::Transform { transform, before } => {
            let Some(base) = snapshot_pixels(app, before) else {
                return;
            };
            if let Ok(layer) = app.doc.active_layer_mut() {
                layer.pixels = base;
            }
            let t = *transform;
            let _ = Command::TransformLayer { transform: t }.apply(&mut app.doc);
        }
        Dialog::EditAdjustmentLayer { adjustment, .. } => {
            // The layer is already non-destructive, so previewing is just
            // setting it; `before` puts the old value back on Cancel.
            let a = adjustment.clone();
            let _ = Command::SetLayerAdjustment {
                layer: None,
                adjustment: a,
            }
            .apply(&mut app.doc);
        }
        Dialog::Style { style, before, .. } => {
            // Styles are already non-destructive, so the preview just sets
            // them and remembers what they were.
            if before.is_none() {
                if let Ok(l) = app.doc.active_layer() {
                    *before = Some(l.style);
                }
            }
            if let Ok(l) = app.doc.active_layer_mut() {
                l.style = *style;
            }
        }
        _ => {}
    }
    app.mark_dirty();
}

/// The stack of filters as one undo step.
fn gallery_command(stack: &[Filter]) -> Command {
    Command::Sequence {
        label: "Filter Gallery".into(),
        commands: stack
            .iter()
            .map(|f| Command::ApplyFilter { filter: *f })
            .collect(),
    }
}

/// Takes the pre-dialog snapshot the first time, then returns a copy of it.
fn snapshot_pixels(app: &App, before: &mut Option<Pixmap>) -> Option<Pixmap> {
    if before.is_none() {
        *before = Some(app.doc.active_layer().ok()?.pixels.clone());
    }
    before.clone()
}

/// Puts the layer back the way it was before the preview.
fn restore_preview(app: &mut App, dialog: &mut Dialog) {
    match dialog {
        Dialog::Adjust { before, .. }
        | Dialog::Filtering { before, .. }
        | Dialog::BlurGallery { before, .. }
        | Dialog::FilterGallery { before, .. }
        | Dialog::Transform { before, .. } => {
            if let Some(px) = before.take() {
                if let Ok(layer) = app.doc.active_layer_mut() {
                    layer.pixels = px;
                }
                app.mark_dirty();
            }
        }
        Dialog::EditAdjustmentLayer { before, .. } => {
            if let Some(a) = before.take() {
                let _ = Command::SetLayerAdjustment {
                    layer: None,
                    adjustment: a,
                }
                .apply(&mut app.doc);
                app.mark_dirty();
            }
        }
        Dialog::Style { before, .. } => {
            if let Some(st) = before.take() {
                if let Ok(layer) = app.doc.active_layer_mut() {
                    layer.style = st;
                }
                app.mark_dirty();
            }
        }
        _ => {}
    }
}

fn accept(app: &mut App, dialog: Dialog) {
    match dialog {
        Dialog::NewImage {
            width,
            height,
            background,
        } => {
            let bg = match background {
                0 => Some(Rgba::WHITE),
                1 => Some(app.opts.background),
                _ => None,
            };
            app.new_document(width, height, bg);
        }
        Dialog::ImageSize { width, height, .. } => app.run(Command::Resize { width, height }),
        Dialog::NewGuide { vertical, position } => {
            app.run(Command::AddGuide { vertical, position })
        }
        Dialog::ContentAwareScale { width, height, .. } => {
            app.run(Command::ContentAwareScale { width, height })
        }
        Dialog::CanvasSize {
            width,
            height,
            anchor_center,
        } => {
            let offset = if anchor_center {
                (
                    (width as i64 - app.doc.width as i64) / 2,
                    (height as i64 - app.doc.height as i64) / 2,
                )
            } else {
                (0, 0)
            };
            app.run(Command::ResizeCanvas {
                width,
                height,
                offset,
            });
        }
        Dialog::RenameLayer { id, name } => {
            if !name.trim().is_empty() {
                app.run(Command::RenameLayer {
                    layer: Some(id),
                    name,
                });
            }
        }
        Dialog::Feather { radius } => app.run(Command::FeatherSelection { radius }),
        Dialog::ColorRange { color, fuzziness } => app.run(Command::SelectColorRange {
            color,
            fuzziness,
            mode: SelectionOp::Replace,
        }),
        Dialog::Tolerance { grow, tolerance } => app.run(if grow {
            Command::GrowSelection { tolerance }
        } else {
            Command::SelectSimilar { tolerance }
        }),
        Dialog::MatchColor {
            source,
            intensity,
            luminance,
            neutralize,
            ..
        } => match source {
            Some((_, source)) => app.run(Command::MatchColor {
                source,
                intensity,
                luminance,
                neutralize,
            }),
            None => app.fail("Choose the image to match first".into()),
        },
        Dialog::Smooth { radius } => app.run(Command::SmoothSelection { radius }),
        Dialog::Refine {
            smooth,
            feather,
            contrast,
            shift,
        } => app.run(Command::RefineEdge {
            smooth,
            feather,
            contrast,
            shift,
        }),
        Dialog::PickColor {
            foreground, color, ..
        } => {
            if foreground {
                app.opts.foreground = color;
            } else {
                app.opts.background = color;
            }
            app.status(format!("Colour {}", color.to_hex()));
        }
        Dialog::Adjust { adjustment, .. } => app.run(Command::Adjust { adjustment }),
        Dialog::Filtering { filter, .. } => app.run(Command::ApplyFilter { filter }),
        Dialog::BlurGallery { spec, .. } => app.run(Command::BlurGallery { spec }),
        Dialog::FilterGallery { stack, .. } => {
            if stack.is_empty() {
                app.fail("Add at least one filter to the stack".into());
            } else {
                app.run(gallery_command(&stack));
            }
        }
        Dialog::GradientEditor { stops, .. } => {
            app.opts.gradient_stops = Some(stops);
            app.status("Gradient updated".into());
        }
        Dialog::Style { style, .. } => app.run(Command::SetLayerStyle { layer: None, style }),
        Dialog::EditAdjustmentLayer { adjustment, .. } => {
            // `restore_preview` has already put the original value back, so
            // this runs as a single undoable change from that state.
            app.run(Command::SetLayerAdjustment {
                layer: None,
                adjustment,
            });
        }
        Dialog::Transform { transform, .. } => app.run(Command::TransformLayer { transform }),
        Dialog::Type { at, layer } => app.place_text(at, layer),
    }
}

fn size_row(ui: &mut egui::Ui, label: &str, value: &mut u32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(value).range(1..=16_384).suffix(" px"));
    });
}

/// Draws the controls for one adjustment; returns true when a value changed.
fn adjustment_controls(
    ui: &mut egui::Ui,
    a: &mut Adjustment,
    extras: &mut AdjustExtras,
    accent: egui::Color32,
    histogram: &Option<[[u32; 256]; 4]>,
) -> bool {
    let mut changed = false;
    match a {
        Adjustment::Curves { curves } => {
            ui.horizontal(|ui| {
                ui.label("Channel");
                for c in Channel::ALL {
                    if ui
                        .selectable_label(extras.channel == c, c.label())
                        .clicked()
                    {
                        extras.channel = c;
                        extras.curve_state = CurveEditState::default();
                    }
                }
            });
            let hist = histogram.as_ref().map(|h| match extras.channel {
                Channel::Rgb => &h[3],
                Channel::Red => &h[0],
                Channel::Green => &h[1],
                Channel::Blue => &h[2],
            });
            let channel = extras.channel;
            changed |= widgets::curve_editor(
                ui,
                curves.curve_mut(channel),
                hist,
                accent,
                &mut extras.curve_state,
            );
            ui.label(
                RichText::new("Drag to shape. Click to add a point, Alt-click to remove one.")
                    .weak()
                    .small(),
            );
        }
        Adjustment::BrightnessContrast {
            brightness,
            contrast,
        } => {
            changed |= ui
                .add(egui::Slider::new(brightness, -100.0..=100.0).text("Brightness"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(contrast, -100.0..=100.0).text("Contrast"))
                .changed();
        }
        Adjustment::Levels {
            black,
            white,
            gamma,
        } => {
            changed |= ui
                .add(egui::Slider::new(black, 0..=254).text("Black point"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(white, 1..=255).text("White point"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(gamma, 0.1..=3.0).text("Gamma"))
                .changed();
            if *black >= *white {
                ui.label(
                    RichText::new("The black point should sit below the white point.")
                        .small()
                        .color(egui::Color32::from_rgb(235, 150, 90)),
                );
            }
        }
        Adjustment::Exposure { stops } => {
            changed |= ui
                .add(egui::Slider::new(stops, -5.0..=5.0).text("Stops"))
                .changed();
        }
        Adjustment::HueSaturation {
            hue,
            saturation,
            lightness,
        } => {
            changed |= ui
                .add(egui::Slider::new(hue, -180.0..=180.0).text("Hue"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(saturation, -100.0..=100.0).text("Saturation"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(lightness, -100.0..=100.0).text("Lightness"))
                .changed();
        }
        Adjustment::Vibrance { amount } => {
            changed |= ui
                .add(egui::Slider::new(amount, -100.0..=100.0).text("Vibrance"))
                .changed();
        }
        Adjustment::ColorBalance { red, green, blue } => {
            changed |= ui
                .add(egui::Slider::new(red, -100.0..=100.0).text("Cyan — Red"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(green, -100.0..=100.0).text("Magenta — Green"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(blue, -100.0..=100.0).text("Yellow — Blue"))
                .changed();
        }
        Adjustment::ChannelMixer { red, green, blue } => {
            changed |= ui
                .add(egui::Slider::new(red, 0.0..=3.0).text("Red"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(green, 0.0..=3.0).text("Green"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(blue, 0.0..=3.0).text("Blue"))
                .changed();
        }
        Adjustment::Posterize { levels } => {
            changed |= ui
                .add(egui::Slider::new(levels, 2..=32).text("Levels"))
                .changed();
        }
        Adjustment::Threshold { level } => {
            changed |= ui
                .add(egui::Slider::new(level, 0..=255).text("Level"))
                .changed();
        }
        Adjustment::GradientMap { shadow, highlight } => {
            changed |= color_row(ui, "Shadows", shadow);
            changed |= color_row(ui, "Highlights", highlight);
        }
        Adjustment::ShadowsHighlights {
            shadows,
            highlights,
        } => {
            changed |= ui
                .add(egui::Slider::new(shadows, 0.0..=100.0).text("Shadows"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(highlights, 0.0..=100.0).text("Highlights"))
                .changed();
        }
        Adjustment::PhotoFilter { color, density } => {
            changed |= color_row(ui, "Filter", color);
            changed |= ui
                .add(egui::Slider::new(density, 0.0..=100.0).text("Density (%)"))
                .changed();
        }
        Adjustment::BlackWhite {
            reds,
            yellows,
            greens,
            cyans,
            blues,
            magentas,
        } => {
            for (label, v) in [
                ("Reds", reds),
                ("Yellows", yellows),
                ("Greens", greens),
                ("Cyans", cyans),
                ("Blues", blues),
                ("Magentas", magentas),
            ] {
                changed |= ui
                    .add(egui::Slider::new(v, -200.0..=300.0).text(label))
                    .changed();
            }
        }
        Adjustment::SelectiveColor {
            range,
            cyan,
            magenta,
            yellow,
            black,
        } => {
            ui.horizontal(|ui| {
                ui.label("Colors");
                egui::ComboBox::from_id_salt("selective_range")
                    .selected_text(range.label())
                    .show_ui(ui, |ui| {
                        for r in ColorRange::ALL {
                            changed |= ui.selectable_value(range, r, r.label()).changed();
                        }
                    });
            });
            for (label, v) in [
                ("Cyan", cyan),
                ("Magenta", magenta),
                ("Yellow", yellow),
                ("Black", black),
            ] {
                changed |= ui
                    .add(egui::Slider::new(v, -100.0..=100.0).text(label))
                    .changed();
            }
        }
        Adjustment::Invert | Adjustment::Desaturate | Adjustment::Sepia => {
            ui.label("No settings.");
        }
    }
    changed
}

pub(crate) fn filter_controls(ui: &mut egui::Ui, f: &mut Filter) -> bool {
    let mut changed = false;
    match f {
        Filter::GaussianBlur { radius } => {
            changed |= ui
                .add(egui::Slider::new(radius, 0.0..=60.0).text("Radius (px)"))
                .changed();
        }
        Filter::MotionBlur { angle, distance } => {
            changed |= ui
                .add(egui::Slider::new(angle, 0.0..=360.0).text("Angle (°)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(distance, 1.0..=100.0).text("Distance (px)"))
                .changed();
        }
        Filter::Sharpen { amount, radius } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=5.0).text("Amount"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(radius, 0.5..=20.0).text("Radius (px)"))
                .changed();
        }
        Filter::AddNoise { amount, monochrome } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=100.0).text("Amount"))
                .changed();
            changed |= ui.checkbox(monochrome, "Monochrome").changed();
        }
        Filter::Pixelate { size } => {
            changed |= ui
                .add(egui::Slider::new(size, 2..=80).text("Cell size (px)"))
                .changed();
        }
        Filter::Median { radius } => {
            changed |= ui
                .add(egui::Slider::new(radius, 1..=10).text("Radius (px)"))
                .changed();
        }
        Filter::LensBlur { radius } => {
            changed |= ui
                .add(egui::Slider::new(radius, 0.0..=30.0).text("Radius (px)"))
                .changed();
        }
        Filter::SurfaceBlur { radius, threshold } => {
            changed |= ui
                .add(egui::Slider::new(radius, 1.0..=15.0).text("Radius (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(threshold, 1.0..=255.0).text("Threshold"))
                .changed();
        }
        Filter::SmartSharpen {
            amount,
            radius,
            reduce_noise,
        } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=5.0).text("Amount"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(radius, 0.5..=20.0).text("Radius (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(reduce_noise, 0.0..=100.0).text("Reduce noise (%)"))
                .changed();
        }
        Filter::OilPaint { radius, levels } => {
            changed |= ui
                .add(egui::Slider::new(radius, 1..=8).text("Brush size"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(levels, 4..=64).text("Detail levels"))
                .changed();
        }
        Filter::Crystallize { size } => {
            changed |= ui
                .add(egui::Slider::new(size, 3..=80).text("Cell size (px)"))
                .changed();
        }
        Filter::LensCorrection { distortion } => {
            changed |= ui
                .add(egui::Slider::new(distortion, -100.0..=100.0).text("Distortion"))
                .changed();
        }
        Filter::Vignette { amount } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=100.0).text("Amount"))
                .changed();
        }
        Filter::Bulge { amount } => {
            changed |= ui
                .add(egui::Slider::new(amount, -100.0..=100.0).text("Pinch — Bulge"))
                .changed();
        }
        Filter::Twirl { angle } => {
            changed |= ui
                .add(egui::Slider::new(angle, -720.0..=720.0).text("Angle (°)"))
                .changed();
        }
        Filter::Ripple { amount, size } => {
            changed |= ui
                .add(egui::Slider::new(amount, -40.0..=40.0).text("Amount (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(size, 4.0..=200.0).text("Ripple size (px)"))
                .changed();
        }
        Filter::Wave {
            amplitude,
            wavelength,
        } => {
            changed |= ui
                .add(egui::Slider::new(amplitude, -60.0..=60.0).text("Amplitude (px)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(wavelength, 8.0..=400.0).text("Wavelength (px)"))
                .changed();
        }
        Filter::HighPass { radius } => {
            changed |= ui
                .add(egui::Slider::new(radius, 0.5..=60.0).text("Radius (px)"))
                .changed();
        }
        Filter::Halftone { size } => {
            changed |= ui
                .add(egui::Slider::new(size, 3..=40).text("Dot spacing (px)"))
                .changed();
        }
        Filter::Clouds { scale } => {
            changed |= ui
                .add(egui::Slider::new(scale, 8.0..=400.0).text("Scale (px)"))
                .changed();
        }
        Filter::Emboss | Filter::FindEdges | Filter::Solarize => {
            ui.label("No settings.");
        }
    }
    changed
}

fn style_controls(ui: &mut egui::Ui, style: &mut LayerStyle) -> bool {
    let mut changed = false;

    changed |= effect_section(
        ui,
        "Drop shadow",
        &mut style.drop_shadow,
        DropShadow::default,
        |ui, s| {
            let mut c = false;
            c |= color_row(ui, "Colour", &mut s.color);
            c |= ui
                .add(egui::Slider::new(&mut s.offset.0, -60.0..=60.0).text("Offset X"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut s.offset.1, -60.0..=60.0).text("Offset Y"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut s.blur, 0.0..=40.0).text("Blur"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut s.spread, 0.0..=20.0).text("Spread"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut s.opacity, 0.0..=1.0).text("Opacity"))
                .changed();
            c
        },
    );

    changed |= effect_section(
        ui,
        "Outer glow",
        &mut style.outer_glow,
        Glow::default,
        |ui, g| {
            let mut c = false;
            c |= color_row(ui, "Colour", &mut g.color);
            c |= ui
                .add(egui::Slider::new(&mut g.radius, 1.0..=50.0).text("Size"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut g.opacity, 0.0..=1.0).text("Opacity"))
                .changed();
            c
        },
    );

    changed |= effect_section(
        ui,
        "Stroke",
        &mut style.stroke,
        StrokeStyle::default,
        |ui, s| {
            let mut c = false;
            c |= color_row(ui, "Colour", &mut s.color);
            c |= ui
                .add(egui::Slider::new(&mut s.width, 1.0..=30.0).text("Width"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut s.opacity, 0.0..=1.0).text("Opacity"))
                .changed();
            c |= ui.checkbox(&mut s.outside, "Outside the shape").changed();
            c
        },
    );

    changed |= effect_section(
        ui,
        "Colour overlay",
        &mut style.color_overlay,
        ColorOverlay::default,
        |ui, o| {
            let mut c = false;
            c |= color_row(ui, "Colour", &mut o.color);
            c |= ui
                .add(egui::Slider::new(&mut o.opacity, 0.0..=1.0).text("Opacity"))
                .changed();
            c
        },
    );

    if style.is_empty() {
        ui.label(RichText::new("No effects enabled.").weak().small());
    }
    changed
}

/// One collapsible effect with an on/off checkbox.
fn effect_section<T>(
    ui: &mut egui::Ui,
    name: &str,
    slot: &mut Option<T>,
    make: impl Fn() -> T,
    body: impl FnOnce(&mut egui::Ui, &mut T) -> bool,
) -> bool {
    let mut changed = false;
    let mut on = slot.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut on, RichText::new(name).strong()).changed() {
            *slot = if on { Some(make()) } else { None };
            changed = true;
        }
    });
    if let Some(v) = slot.as_mut() {
        ui.indent(name, |ui| {
            changed |= body(ui, v);
        });
    }
    changed
}

/// A font drop-down with a search box, because the bundled set is long.
/// The search text lives in egui's temporary memory, so it resets with the
/// popup rather than needing a field on the app.
pub(crate) fn font_picker(
    ui: &mut egui::Ui,
    id: &str,
    family: &mut String,
    families: &[String],
    width: f32,
) -> bool {
    let mut changed = false;
    let current = if family.is_empty() {
        "(default)".to_string()
    } else {
        family.clone()
    };
    let filter_id = egui::Id::new((id, "filter"));
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(current)
        .show_ui(ui, |ui| {
            let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
            let search = ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .hint_text("Search fonts")
                    .desired_width(f32::INFINITY),
            );
            if search.changed() {
                ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
            }
            let needle = filter.to_lowercase();
            let shown: Vec<&String> = families
                .iter()
                .filter(|f| needle.is_empty() || f.to_lowercase().contains(&needle))
                .collect();
            ui.label(egui::RichText::new(format!("{} fonts", shown.len())).weak());
            egui::ScrollArea::vertical().max_height(280.0).show_rows(
                ui,
                22.0,
                shown.len(),
                |ui, range| {
                    for f in &shown[range] {
                        if ui.selectable_label(*family == **f, f.as_str()).clicked() {
                            *family = (*f).clone();
                            changed = true;
                        }
                    }
                },
            );
        });
    changed
}

fn type_controls(ui: &mut egui::Ui, app: &mut App, families: &[String]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Font");
        changed |= font_picker(ui, "type_font", &mut app.opts.font_family, families, 230.0);
    });
    ui.horizontal(|ui| {
        ui.label("Size");
        changed |= ui
            .add(
                egui::DragValue::new(&mut app.opts.text.size)
                    .range(4.0..=800.0)
                    .suffix(" px"),
            )
            .changed();
        ui.label("Tracking");
        changed |= ui
            .add(
                egui::DragValue::new(&mut app.opts.text.tracking)
                    .range(-20.0..=60.0)
                    .speed(0.2),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Line height");
        changed |= ui
            .add(egui::Slider::new(&mut app.opts.text.line_height, 0.6..=3.0).show_value(false))
            .changed();
        ui.label("Align");
        for a in TextAlign::ALL {
            if ui
                .selectable_label(app.opts.text.align == a, a.label())
                .clicked()
            {
                app.opts.text.align = a;
                changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Colour");
        let mut c = app.opts.foreground;
        if color_row_inline(ui, &mut c) {
            app.opts.foreground = c;
            changed = true;
        }
    });
    ui.add_space(4.0);
    changed |= ui
        .add(
            egui::TextEdit::multiline(&mut app.opts.text.text)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text("Type here"),
        )
        .changed();
    changed
}

fn transform_controls(ui: &mut egui::Ui, t: &mut sable_core::transform::Transform) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Scale");
        changed |= ui
            .add(egui::Slider::new(&mut t.scale.0, 0.05..=4.0).text("X"))
            .changed();
    });
    ui.horizontal(|ui| {
        ui.add_space(38.0);
        changed |= ui
            .add(egui::Slider::new(&mut t.scale.1, 0.05..=4.0).text("Y"))
            .changed();
    });
    if ui.button("Match X to Y").clicked() {
        t.scale.1 = t.scale.0;
        changed = true;
    }
    changed |= ui
        .add(egui::Slider::new(&mut t.rotation, -180.0..=180.0).text("Rotate (°)"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut t.skew.0, -60.0..=60.0).text("Skew X (°)"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut t.skew.1, -60.0..=60.0).text("Skew Y (°)"))
        .changed();
    ui.horizontal(|ui| {
        ui.label("Move");
        changed |= ui
            .add(egui::DragValue::new(&mut t.translate.0).prefix("x "))
            .changed();
        changed |= ui
            .add(egui::DragValue::new(&mut t.translate.1).prefix("y "))
            .changed();
    });
    changed
}

fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Rgba) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = color_row_inline(ui, c);
    });
    changed
}

fn color_row_inline(ui: &mut egui::Ui, c: &mut Rgba) -> bool {
    let mut rgb = [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0];
    if ui.color_edit_button_rgb(&mut rgb).changed() {
        *c = Rgba::rgb(
            (rgb[0] * 255.0).round() as u8,
            (rgb[1] * 255.0).round() as u8,
            (rgb[2] * 255.0).round() as u8,
        );
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_color_needs_a_source_and_then_is_one_undo_step() {
        let mut app = App::bare(
            sable_core::document::Document::new(8, 8, Some(Rgba::rgb(40, 60, 120))).unwrap(),
            crate::theme::Theme::ProMedium,
        );
        let steps = app.history.len();
        accept(&mut app, Dialog::match_color());
        assert_eq!(app.history.len(), steps, "no source, no change");
        assert!(app.error_text.is_some());
        let mut d = Dialog::match_color();
        if let Dialog::MatchColor { source, .. } = &mut d {
            *source = Some((
                "warm.png".into(),
                Pixmap::filled(4, 4, Rgba::rgb(220, 160, 90)).unwrap(),
            ));
        }
        accept(&mut app, d);
        assert_eq!(app.history.len(), steps + 1);
        assert!(
            app.doc.layers[0].pixels.get(0, 0).r > 150,
            "pulled toward warm"
        );
    }

    fn blank() -> App {
        App::bare(
            sable_core::document::Document::new(40, 30, Some(Rgba::rgb(200, 40, 40))).unwrap(),
            crate::theme::Theme::ProMedium,
        )
    }

    #[test]
    fn the_filter_gallery_runs_its_whole_stack_as_one_undo_step() {
        let mut app = blank();
        let steps = app.history.len();
        let d = Dialog::FilterGallery {
            stack: vec![Filter::Emboss],
            selected: 0,
            before: None,
        };
        accept(&mut app, d);
        assert_eq!(app.history.len(), steps + 1);
    }

    #[test]
    fn an_empty_filter_gallery_changes_nothing() {
        let mut app = blank();
        let steps = app.history.len();
        accept(
            &mut app,
            Dialog::FilterGallery {
                stack: vec![],
                selected: 0,
                before: None,
            },
        );
        assert_eq!(app.history.len(), steps);
        assert!(app.error_text.is_some());
    }

    #[test]
    fn every_blur_in_the_gallery_applies() {
        for kind in 0..crate::gallery::BLUR_NAMES.len() {
            let mut app = blank();
            let steps = app.history.len();
            accept(&mut app, Dialog::blur_gallery(kind, 40, 30));
            assert_eq!(
                app.history.len(),
                steps + 1,
                "{}",
                crate::gallery::BLUR_NAMES[kind]
            );
            assert!(
                app.error_text.is_none(),
                "{}",
                crate::gallery::BLUR_NAMES[kind]
            );
        }
    }

    #[test]
    fn accepting_the_gradient_editor_sets_the_tool_stops() {
        let mut app = blank();
        let stops = crate::gallery::presets(Rgba::BLACK, Rgba::WHITE)
            .remove(3)
            .1;
        accept(&mut app, Dialog::gradient_editor(stops.clone()));
        assert_eq!(app.opts.gradient_stops, Some(stops));
    }

    #[test]
    fn every_menu_entry_builds_something() {
        for (name, make) in ADJUSTMENTS {
            match make() {
                AdjustmentEntry::Dialog(d) => assert!(!d.title().is_empty(), "{name}"),
                AdjustmentEntry::Direct(a) => assert!(!a.label().is_empty(), "{name}"),
            }
        }
        for (name, make) in FILTERS {
            match make() {
                FilterEntry::Dialog(d) => assert!(!d.title().is_empty(), "{name}"),
                FilterEntry::Direct(f) => assert!(!f.label().is_empty(), "{name}"),
            }
        }
    }

    #[test]
    fn an_adjustment_layer_dialog_remembers_what_to_restore() {
        let d = Dialog::edit_adjustment_layer(Adjustment::Invert);
        match d {
            Dialog::EditAdjustmentLayer { before, .. } => {
                assert_eq!(
                    before,
                    Some(Adjustment::Invert),
                    "Cancel needs the old value"
                );
            }
            _ => panic!("wrong dialog"),
        }
    }

    #[test]
    fn only_previewing_dialogs_report_that_they_preview() {
        assert!(Dialog::levels().previews());
        assert!(Dialog::curves().previews());
        assert!(Dialog::filter(Filter::Emboss).previews());
        assert!(Dialog::style(LayerStyle::default()).previews());
        assert!(Dialog::transform().previews());
        assert!(!Dialog::new_image().previews());
        assert!(!Dialog::feather().previews());
        assert!(!Dialog::text_at((0.0, 0.0)).previews());
    }

    #[test]
    fn the_menus_cover_the_engine() {
        // A filter added to the engine but forgotten in the menu is the easy
        // mistake; this keeps the two in step.
        assert_eq!(
            FILTERS.len(),
            23,
            "the Filter menu should list every filter"
        );
        assert_eq!(
            ADJUSTMENT_COUNT, 18,
            "the Adjustments menu should list every adjustment"
        );
    }

    #[test]
    fn reset_returns_each_adjustment_to_its_neutral_setting() {
        let mut extras = AdjustExtras::default();
        let mut a = Adjustment::Levels {
            black: 40,
            white: 200,
            gamma: 2.0,
        };
        reset_adjustment(&mut a, &mut extras);
        assert_eq!(
            a,
            Adjustment::Levels {
                black: 0,
                white: 255,
                gamma: 1.0
            }
        );

        let mut c = Adjustment::Curves {
            curves: Curves::from_rgb(sable_core::curves::Curve::from_points(vec![
                (0.0, 0.0),
                (128.0, 200.0),
                (255.0, 255.0),
            ])),
        };
        reset_adjustment(&mut c, &mut extras);
        match c {
            Adjustment::Curves { curves } => assert!(curves.is_identity()),
            other => panic!("reset changed the kind: {other:?}"),
        }
    }

    #[test]
    fn dialog_widths_are_sane() {
        for d in [
            Dialog::curves(),
            Dialog::pick_color(true, Rgba::BLACK),
            Dialog::style(LayerStyle::default()),
            Dialog::text_at((0.0, 0.0)),
            Dialog::new_image(),
        ] {
            assert!(
                d.width() >= 240.0 && d.width() <= 420.0,
                "{} is {}",
                d.title(),
                d.width()
            );
        }
    }
}
