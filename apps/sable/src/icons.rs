//! Tool and interface iconography.
//!
//! The pictograms are Lucide SVGs, embedded by [`crate::icon_data`] and
//! rasterised on demand. Lucide draws everything on one 24 px grid with a
//! single stroke width, which is what makes a toolbar look designed rather
//! than assembled: hand-drawn glyphs drift in weight and optical size.
//!
//! Each icon is rendered white on transparent and tinted at draw time, so one
//! cached texture serves every state and theme.

use crate::icon_data;
use crate::tools::Tool;
use egui::{Color32, Context, Painter, Rect, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;

/// The Lucide icon each tool is drawn with.
///
/// Where Lucide has no glyph for a darkroom idea, the nearest honest metaphor
/// is used: a sun for Dodge, a flame for Burn, a fingertip for Smudge.
pub fn tool_icon_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Move => "move",
        Tool::RectSelect => "square-dashed",
        Tool::EllipseSelect => "circle-dashed",
        Tool::Lasso => "lasso",
        Tool::MagneticLasso => "magnet",
        Tool::PerspectiveCrop => "frame",
        Tool::Warp => "grid-2x2",
        Tool::PuppetWarp => "map-pin",
        Tool::PerspectiveWarp => "move-3d",
        Tool::MagicWand => "wand-sparkles",
        Tool::Crop => "crop",
        Tool::Transform => "scaling",
        Tool::Brush => "brush",
        Tool::Eraser => "eraser",
        Tool::HistoryBrush => "history",
        Tool::SpotHeal => "bandage",
        Tool::HealBrush => "cross",
        Tool::Patch => "sticker",
        Tool::ContentMove => "square-dashed-mouse-pointer",
        Tool::RedEye => "eye",
        Tool::MagicEraser => "sparkles",
        Tool::BackgroundEraser => "slice",
        Tool::PatternStamp => "grid-3x3",
        Tool::MixerBrush => "droplets",
        Tool::ArtHistoryBrush => "palette",
        Tool::Liquify => "waves",
        Tool::CloneStamp => "stamp",
        Tool::Smudge => "fingerprint",
        Tool::Blur => "droplet",
        Tool::Sharpen => "triangle",
        Tool::Dodge => "sun",
        Tool::Burn => "flame",
        Tool::PaintBucket => "paint-bucket",
        Tool::Gradient => "blend",
        Tool::Pen => "pen-tool",
        Tool::PathSelect => "mouse-pointer-2",
        Tool::Shape => "shapes",
        Tool::Type => "type",
        Tool::Eyedropper => "pipette",
        Tool::Hand => "hand",
        Tool::Zoom => "zoom-in",
    }
}

/// Rasterised icons, kept in egui's memory so they survive between frames and
/// are dropped with the context.
#[derive(Default)]
struct IconCache {
    textures: HashMap<(&'static str, u32), Option<TextureHandle>>,
}

/// Rasterises one icon at `px` square, white on transparent.
///
/// Lucide strokes are `currentColor`, which usvg cannot resolve on its own, so
/// the colour is substituted before parsing.
fn rasterise(svg: &str, px: u32) -> Option<egui::ColorImage> {
    let svg = svg.replace("currentColor", "#ffffff");

    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;

    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    Some(egui::ColorImage::from_rgba_unmultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

/// The texture for `name` at `px`, rasterising it the first time it is asked
/// for. Returns `None` for an icon that is not embedded or fails to parse, so
/// a missing glyph degrades to nothing drawn rather than a panic.
fn texture(ctx: &Context, name: &'static str, px: u32) -> Option<TextureHandle> {
    let key = egui::Id::new("sable.icons");
    if let Some(found) = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<IconCache>>>(key)
            .lock()
            .ok()
            .and_then(|c| c.textures.get(&(name, px)).cloned())
    }) {
        return found;
    }

    let handle = icon_data::svg(name)
        .and_then(|svg| rasterise(svg, px))
        .map(|image| ctx.load_texture(format!("icon:{name}:{px}"), image, TextureOptions::LINEAR));

    ctx.data_mut(|d| {
        if let Ok(mut c) = d
            .get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<IconCache>>>(key)
            .lock()
        {
            c.textures.insert((name, px), handle.clone());
        }
    });
    handle
}

/// Draws `name` centred in `rect`, tinted `color`.
pub fn icon(painter: &Painter, rect: Rect, name: &'static str, color: Color32) {
    // Rasterise at the physical pixel size so the stroke stays crisp on a
    // high-DPI display, then draw into the logical rect.
    let px = ((rect.width().min(rect.height()) * painter.ctx().pixels_per_point()).round() as u32)
        .clamp(8, 128);
    let Some(tex) = texture(painter.ctx(), name, px) else {
        return;
    };

    let side = rect.width().min(rect.height());
    let draw = Rect::from_center_size(rect.center(), Vec2::splat(side));
    painter.image(
        tex.id(),
        draw,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        color,
    );
}

/// Draws the pictogram for `tool`, centred in `rect`.
pub fn tool_icon(painter: &Painter, rect: Rect, tool: Tool, color: Color32) {
    // Lucide's artwork sits on a 24 px grid with its own margin; shrinking a
    // little keeps the glyph from crowding the button edge.
    let inset = rect.width().min(rect.height()) * 0.12;
    icon(painter, rect.shrink(inset), tool_icon_name(tool), color);
}

/// A small icon button, used for the layer reorder arrows.
pub fn arrow_button(ui: &mut egui::Ui, up: bool, hover: &str) -> egui::Response {
    let size = Vec2::splat(ui.spacing().interact_size.y.min(20.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let ink = ui.visuals().widgets.inactive.fg_stroke.color;
        let ink = if response.hovered() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ink
        };
        icon(
            ui.painter(),
            rect.shrink(2.0),
            if up { "arrow-up" } else { "arrow-down" },
            ink,
        );
    }
    response.on_hover_text(hover)
}

/// The foreground/background swap control.
pub fn swap_button(ui: &mut egui::Ui) -> egui::Response {
    let size = Vec2::splat(16.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let ink = if response.hovered() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        icon(ui.painter(), rect, "undo-2", ink);
    }
    response.on_hover_text("Swap foreground and background colours (X)")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Tool as T;

    #[test]
    fn every_tool_has_an_embedded_icon() {
        for tool in &T::ALL {
            let name = tool_icon_name(*tool);
            assert!(
                icon_data::svg(name).is_some(),
                "{tool:?} wants {name}, which is not embedded"
            );
        }
    }

    #[test]
    fn no_two_tools_share_a_pictogram() {
        let mut seen = std::collections::HashMap::new();
        for tool in &T::ALL {
            let name = tool_icon_name(*tool);
            if let Some(other) = seen.insert(name, tool) {
                panic!("{tool:?} and {other:?} both use {name}");
            }
        }
    }

    #[test]
    fn icons_rasterise_to_the_size_asked_for() {
        let svg = icon_data::svg("brush").expect("brush is embedded");
        let image = rasterise(svg, 32).expect("brush rasterises");
        assert_eq!(image.size, [32, 32]);
        // Something was actually drawn.
        assert!(image.pixels.iter().any(|p| p.a() > 0));
    }

    #[test]
    fn current_color_is_resolved_before_parsing() {
        let svg = icon_data::svg("brush").expect("brush is embedded");
        assert!(svg.contains("currentColor"), "lucide uses currentColor");
        let image = rasterise(svg, 24).expect("rasterises anyway");
        // White, so the draw-time tint decides the colour.
        let lit = image.pixels.iter().find(|p| p.a() > 200).expect("ink");
        assert_eq!((lit.r(), lit.g(), lit.b()), (255, 255, 255));
    }
}
