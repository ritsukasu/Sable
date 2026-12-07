//! Tools, their options, and how they group in the palette.

use sable_core::paint::{StrokeMode, ToneRange};
use sable_core::prelude::*;
use sable_core::text::{TextAlign, TextSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Tool {
    Move,
    RectSelect,
    EllipseSelect,
    Lasso,
    MagneticLasso,
    MagicWand,
    Crop,
    PerspectiveCrop,
    Warp,
    PuppetWarp,
    PerspectiveWarp,
    Transform,
    #[default]
    Brush,
    Eraser,
    HistoryBrush,
    SpotHeal,
    HealBrush,
    Patch,
    ContentMove,
    RedEye,
    MagicEraser,
    BackgroundEraser,
    PatternStamp,
    MixerBrush,
    ArtHistoryBrush,
    CloneStamp,
    Smudge,
    Liquify,
    Blur,
    Sharpen,
    Dodge,
    Burn,
    PaintBucket,
    Gradient,
    Pen,
    PathSelect,
    Shape,
    Type,
    Eyedropper,
    Hand,
    Zoom,
}

/// The sections the palette is divided into, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolGroup {
    Select,
    Paint,
    Retouch,
    Draw,
    Navigate,
}

impl ToolGroup {
    pub const ALL: [ToolGroup; 5] = [
        ToolGroup::Select,
        ToolGroup::Paint,
        ToolGroup::Retouch,
        ToolGroup::Draw,
        ToolGroup::Navigate,
    ];

    pub fn tools(self) -> Vec<Tool> {
        Tool::ALL
            .iter()
            .copied()
            .filter(|t| t.group() == self)
            .collect()
    }
}

impl Tool {
    /// Every tool, in palette order.
    pub const ALL: [Tool; 41] = [
        Tool::Move,
        Tool::RectSelect,
        Tool::EllipseSelect,
        Tool::Lasso,
        Tool::MagneticLasso,
        Tool::MagicWand,
        Tool::Crop,
        Tool::PerspectiveCrop,
        Tool::Transform,
        Tool::Warp,
        Tool::PuppetWarp,
        Tool::PerspectiveWarp,
        Tool::Brush,
        Tool::Eraser,
        Tool::PaintBucket,
        Tool::Gradient,
        Tool::HistoryBrush,
        Tool::SpotHeal,
        Tool::HealBrush,
        Tool::Patch,
        Tool::ContentMove,
        Tool::RedEye,
        Tool::BackgroundEraser,
        Tool::MagicEraser,
        Tool::PatternStamp,
        Tool::MixerBrush,
        Tool::ArtHistoryBrush,
        Tool::CloneStamp,
        Tool::Smudge,
        Tool::Liquify,
        Tool::Blur,
        Tool::Sharpen,
        Tool::Dodge,
        Tool::Burn,
        Tool::Pen,
        Tool::PathSelect,
        Tool::Shape,
        Tool::Type,
        Tool::Eyedropper,
        Tool::Hand,
        Tool::Zoom,
    ];

    pub fn group(self) -> ToolGroup {
        match self {
            Tool::Move
            | Tool::RectSelect
            | Tool::EllipseSelect
            | Tool::Lasso
            | Tool::MagneticLasso
            | Tool::PerspectiveCrop
            | Tool::Warp
            | Tool::PuppetWarp
            | Tool::PerspectiveWarp
            | Tool::MagicWand
            | Tool::Crop
            | Tool::Transform => ToolGroup::Select,
            Tool::Brush
            | Tool::Eraser
            | Tool::PaintBucket
            | Tool::Gradient
            | Tool::HistoryBrush
            | Tool::ArtHistoryBrush
            | Tool::BackgroundEraser
            | Tool::MagicEraser
            | Tool::PatternStamp
            | Tool::MixerBrush => ToolGroup::Paint,
            Tool::CloneStamp
            | Tool::RedEye
            | Tool::SpotHeal
            | Tool::HealBrush
            | Tool::Patch
            | Tool::ContentMove
            | Tool::Liquify
            | Tool::Smudge
            | Tool::Blur
            | Tool::Sharpen
            | Tool::Dodge
            | Tool::Burn => ToolGroup::Retouch,
            Tool::Pen | Tool::PathSelect | Tool::Shape | Tool::Type => ToolGroup::Draw,
            Tool::Eyedropper | Tool::Hand | Tool::Zoom => ToolGroup::Navigate,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Move => "Move",
            Tool::RectSelect => "Rectangular Marquee",
            Tool::EllipseSelect => "Elliptical Marquee",
            Tool::Lasso => "Lasso",
            Tool::MagneticLasso => "Magnetic Lasso",
            Tool::PerspectiveCrop => "Perspective Crop",
            Tool::Warp => "Warp",
            Tool::PuppetWarp => "Puppet Warp",
            Tool::PerspectiveWarp => "Perspective Warp",
            Tool::MagicWand => "Magic Wand",
            Tool::Crop => "Crop",
            Tool::Transform => "Free Transform",
            Tool::Brush => "Brush",
            Tool::Eraser => "Eraser",
            Tool::HistoryBrush => "History Brush",
            Tool::SpotHeal => "Spot Healing Brush",
            Tool::HealBrush => "Healing Brush",
            Tool::Patch => "Patch",
            Tool::ContentMove => "Content-Aware Move",
            Tool::RedEye => "Red Eye Tool",
            Tool::MagicEraser => "Magic Eraser",
            Tool::BackgroundEraser => "Background Eraser",
            Tool::PatternStamp => "Pattern Stamp",
            Tool::MixerBrush => "Mixer Brush",
            Tool::ArtHistoryBrush => "Art History Brush",
            Tool::Liquify => "Liquify",
            Tool::CloneStamp => "Clone Stamp",
            Tool::Smudge => "Smudge",
            Tool::Blur => "Blur",
            Tool::Sharpen => "Sharpen",
            Tool::Dodge => "Dodge",
            Tool::Burn => "Burn",
            Tool::PaintBucket => "Paint Bucket",
            Tool::Gradient => "Gradient",
            Tool::Pen => "Pen",
            Tool::PathSelect => "Direct Selection",
            Tool::Shape => "Shape",
            Tool::Type => "Type",
            Tool::Eyedropper => "Eyedropper",
            Tool::Hand => "Hand",
            Tool::Zoom => "Zoom",
        }
    }

    /// The single-key shortcut. Matches Photoshop's where the letter is free.
    /// The key that selects this tool.
    ///
    /// Photoshop's own letters where it has one — V, M, L, W, C, B, E, S, G,
    /// U, T, I, H, Z, P for the pen and A for path selection. Photoshop hides
    /// Blur, Sharpen and Smudge behind one slot with no key of their own;
    /// Sable shows every tool at once, so each gets a spare letter instead.
    /// D and X are left to the colour controls, as in Photoshop.
    pub fn shortcut(self) -> Option<char> {
        Some(match self {
            Tool::Move => 'V',
            Tool::RectSelect => 'M',
            Tool::EllipseSelect => 'N',
            Tool::Lasso | Tool::MagneticLasso => 'L',
            Tool::MagicWand => 'W',
            Tool::Crop | Tool::PerspectiveCrop => 'C',
            Tool::Transform
            | Tool::Liquify
            | Tool::Warp
            | Tool::PuppetWarp
            | Tool::PerspectiveWarp => return None,
            Tool::HistoryBrush | Tool::ArtHistoryBrush => 'Y',
            Tool::Brush | Tool::MixerBrush => 'B',
            Tool::Eraser | Tool::BackgroundEraser | Tool::MagicEraser => 'E',
            Tool::CloneStamp | Tool::PatternStamp => 'S',
            Tool::Smudge => 'R',
            Tool::Blur => 'Q',
            Tool::Sharpen => 'F',
            Tool::Dodge => 'O',
            Tool::SpotHeal | Tool::HealBrush | Tool::Patch | Tool::ContentMove | Tool::RedEye => {
                'J'
            }
            Tool::Burn => 'O',
            Tool::PaintBucket => 'K',
            Tool::Gradient => 'G',
            Tool::Pen => 'P',
            Tool::PathSelect => 'A',
            Tool::Shape => 'U',
            Tool::Type => 'T',
            Tool::Eyedropper => 'I',
            Tool::Hand => 'H',
            Tool::Zoom => 'Z',
        })
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Move => "Drag to move the active layer, or the selected pixels.",
            Tool::RectSelect | Tool::EllipseSelect => {
                "Drag to select. Shift constrains to a square or circle; Shift adds, Alt subtracts."
            }
            Tool::Lasso => "Drag to draw a freehand selection.",
            Tool::MagneticLasso => {
                "Click along an edge; the line clings to it. Double-click or Enter closes, Backspace removes a point."
            }
            Tool::PerspectiveCrop => {
                "Drag the four corners onto a slanted rectangle, then press Enter to straighten it."
            }
            Tool::Warp => "Drag the grid's points to bend the layer. Enter applies.",
            Tool::PuppetWarp => {
                "Click to pin points, drag a pin to bend the layer around it. Enter applies."
            }
            Tool::PerspectiveWarp => "Drag the corners to change the layer's perspective. Enter applies.",
            Tool::MagicWand => "Click to select a region of similar colour.",
            Tool::Crop => "Drag the area to keep, then press Enter.",
            Tool::Transform => {
                "Drag a handle to scale, or outside a corner to rotate. Enter applies."
            }
            Tool::Brush => "Drag to paint with the foreground colour.",
            Tool::Eraser => "Drag to erase to transparency.",
            Tool::HistoryBrush => "Paint back to the history state marked in the History panel.",
            Tool::SpotHeal => "Paint over a blemish; it is filled from the pixels around it.",
            Tool::RedEye => "Click a red pupil to darken it.",
            Tool::MagicEraser => "Click a colour to erase it to transparency.",
            Tool::BackgroundEraser => {
                "Drag to erase the colour under the centre of the brush and keep the rest."
            }
            Tool::PatternStamp => {
                "Paint with a repeating pattern. Define one with Edit > Define Pattern."
            }
            Tool::MixerBrush => "Drag wet paint that picks up and carries the colours it crosses.",
            Tool::ArtHistoryBrush => {
                "Paint the History Brush's source back as loose, painterly strokes."
            }
            Tool::HealBrush => {
                "Alt-click to sample a source, then paint: texture comes from the source, \
                 colour and light from where you paint."
            }
            Tool::Patch => {
                "Select the flaw first, then drag the selection onto clean texture. \
                 It is filled from there and blended in."
            }
            Tool::ContentMove => {
                "Select an object, then drag it. The hole it leaves is filled from around it."
            }
            Tool::Liquify => "Drag to push pixels. Pick a mode for bloat, pucker or twirl.",
            Tool::CloneStamp => "Alt-click to set the source, then drag to paint it in.",
            Tool::Smudge => "Drag to pull colour along the stroke.",
            Tool::Blur => "Drag to soften detail.",
            Tool::Sharpen => "Drag to crisp up detail.",
            Tool::Dodge => "Drag to lighten. Choose which tones it affects.",
            Tool::Burn => "Drag to darken. Choose which tones it affects.",
            Tool::PaintBucket => "Click to flood-fill from that colour.",
            Tool::Gradient => "Drag to set the gradient's direction and length.",
            Tool::Pen => {
                "Click to add a corner, drag to curve. Click the first point to close, \
                 Enter to finish, Esc to discard."
            }
            Tool::PathSelect => "Drag an anchor to move it, or a handle to reshape the curve.",
            Tool::Shape => "Drag to draw. Shift keeps the proportions.",
            Tool::Type => "Click where the text should start.",
            Tool::Eyedropper => "Click to pick a colour. Alt-click sets the background.",
            Tool::Hand => "Drag to pan. Hold Space with any tool.",
            Tool::Zoom => "Click to zoom in, Alt-click to zoom out.",
        }
    }

    /// The stroke mode this tool paints with, if it is a brush-like tool.
    /// Whether other tools share this tool's family.
    ///
    /// Photoshop hides siblings behind one slot and marks the slot with a
    /// corner triangle; Sable shows them all, and keeps the triangle as the
    /// hint that these tools belong together.
    pub fn group_has_siblings(self) -> bool {
        Tool::ALL
            .iter()
            .filter(|t| t.group() == self.group())
            .count()
            > 1
    }

    pub fn stroke_mode(self) -> Option<StrokeMode> {
        Some(match self {
            Tool::Brush => StrokeMode::Paint,
            Tool::Eraser => StrokeMode::Erase,
            Tool::CloneStamp => StrokeMode::Clone,
            Tool::Smudge => StrokeMode::Smudge,
            Tool::Blur => StrokeMode::Blur,
            Tool::Sharpen => StrokeMode::Sharpen,
            Tool::Dodge => StrokeMode::Dodge,
            Tool::Burn => StrokeMode::Burn,
            _ => return None,
        })
    }

    /// Tools that modify pixels, and so need an unlocked, visible layer.
    pub fn paints(self) -> bool {
        self.stroke_mode().is_some()
            || matches!(
                self,
                Tool::PaintBucket
                    | Tool::Gradient
                    | Tool::Shape
                    | Tool::Type
                    | Tool::HistoryBrush
                    | Tool::SpotHeal
                    | Tool::HealBrush
                    | Tool::Patch
                    | Tool::ContentMove
                    | Tool::RedEye
                    | Tool::MagicEraser
                    | Tool::BackgroundEraser
                    | Tool::PatternStamp
                    | Tool::MixerBrush
                    | Tool::ArtHistoryBrush
                    | Tool::Liquify
                    | Tool::Warp
                    | Tool::PuppetWarp
                    | Tool::PerspectiveWarp
            )
    }

    /// Tools that show a round brush cursor on the canvas.
    pub fn has_brush_cursor(self) -> bool {
        self.stroke_mode().is_some()
            || matches!(
                self,
                Tool::HistoryBrush
                    | Tool::SpotHeal
                    | Tool::HealBrush
                    | Tool::Liquify
                    | Tool::RedEye
                    | Tool::BackgroundEraser
                    | Tool::PatternStamp
                    | Tool::MixerBrush
                    | Tool::ArtHistoryBrush
            )
    }

    /// Tools whose drags pull onto guides.
    pub fn snaps_to_guides(self) -> bool {
        matches!(
            self,
            Tool::RectSelect | Tool::EllipseSelect | Tool::Crop | Tool::Shape | Tool::Gradient
        )
    }

    /// Tools that work on a set of draggable points kept in
    /// `App::point_session`, and apply on Enter.
    pub fn uses_points(self) -> bool {
        matches!(
            self,
            Tool::PerspectiveCrop | Tool::Warp | Tool::PuppetWarp | Tool::PerspectiveWarp
        )
    }

    pub fn is_selection(self) -> bool {
        matches!(
            self,
            Tool::RectSelect | Tool::EllipseSelect | Tool::Lasso | Tool::MagicWand
        )
    }
}

/// What the Liquify brush does to the Freeze Mask rather than to the pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FreezeBrush {
    /// The brush warps, as usual.
    #[default]
    Off,
    /// The brush protects what it paints over from later warping.
    Freeze,
    /// The brush lifts that protection again.
    Thaw,
}

impl FreezeBrush {
    pub const ALL: [FreezeBrush; 3] = [FreezeBrush::Off, FreezeBrush::Freeze, FreezeBrush::Thaw];

    pub fn label(self) -> &'static str {
        match self {
            FreezeBrush::Off => "Warp",
            FreezeBrush::Freeze => "Freeze Mask",
            FreezeBrush::Thaw => "Thaw Mask",
        }
    }
}

/// Live settings for the options bar.
#[derive(Debug, Clone)]
pub struct ToolOptions {
    pub brush: Brush,
    /// What a finished pen gesture becomes: a saved path, or a shape layer.
    pub pen_output: crate::pen::PenOutput,
    pub foreground: Rgba,
    pub background: Rgba,
    pub tolerance: u8,
    pub contiguous: bool,
    pub selection_op: SelectionOp,
    pub feather: u32,
    pub gradient: GradientKind,
    /// Custom colour stops from the gradient editor. `None` means the
    /// foreground-to-background gradient.
    pub gradient_stops: Option<Vec<sable_core::paint::GradientStop>>,
    pub gradient_reverse: bool,
    pub shape: ShapeKind,
    pub shape_fill: bool,
    pub shape_stroke: bool,
    pub stroke_width: f32,
    pub opacity: f32,
    /// Which tones Dodge and Burn act on.
    pub tone_range: ToneRange,
    /// Clone stamp source, set by alt-clicking.
    pub clone_source: Option<(f32, f32)>,
    /// Keeps the clone source a fixed distance from the brush between strokes.
    pub clone_aligned: bool,
    pub text: TextSpec,
    /// Family name of the chosen font, resolved through the font list.
    pub font_family: String,
    /// JPEG quality used by Export As.
    pub jpeg_quality: u8,
    /// Colour transparency is composited onto when a format has no alpha.
    pub matte: Rgba,
    /// What the Liquify tool does while the pointer is down.
    pub liquify_mode: sable_core::liquify::Mode,
    /// Whether the Liquify brush warps or paints the Freeze Mask.
    pub liquify_freeze: FreezeBrush,
    /// How hard Liquify pushes, 0 to 1.
    pub liquify_pressure: f32,
    /// Mixer Brush: how much canvas colour it picks up, how much paint it
    /// starts with, and how much of the carried colour it lays down. 0..=100.
    pub mixer_wetness: f32,
    pub mixer_load: f32,
    pub mixer_mix: f32,
    /// Red Eye: how far to darken, 0..=100.
    pub red_eye_darken: f32,
    /// Magnetic Lasso: how far, in pixels, the line may stray looking for an edge.
    pub magnetic_width: u32,
    /// Liquify's brush diameter. It has its own size because a useful
    /// Liquify brush is several times wider than a paint brush.
    pub liquify_size: f32,
}

impl Default for ToolOptions {
    fn default() -> Self {
        Self {
            brush: Brush::default(),
            pen_output: crate::pen::PenOutput::default(),
            foreground: Rgba::BLACK,
            background: Rgba::WHITE,
            tolerance: 32,
            contiguous: true,
            selection_op: SelectionOp::Replace,
            feather: 0,
            gradient: GradientKind::Linear,
            gradient_stops: None,
            gradient_reverse: false,
            shape: ShapeKind::Rectangle,
            shape_fill: true,
            shape_stroke: false,
            stroke_width: 3.0,
            opacity: 1.0,
            tone_range: ToneRange::default(),
            clone_source: None,
            clone_aligned: true,
            text: TextSpec {
                text: "Your text".into(),
                ..TextSpec::default()
            },
            font_family: String::new(),
            jpeg_quality: 90,
            matte: Rgba::WHITE,
            liquify_mode: sable_core::liquify::Mode::Push,
            liquify_freeze: FreezeBrush::Off,
            liquify_pressure: 0.6,
            liquify_size: 120.0,
            mixer_wetness: 60.0,
            mixer_load: 80.0,
            mixer_mix: 70.0,
            red_eye_darken: 70.0,
            magnetic_width: 30,
        }
    }
}

impl ToolOptions {
    /// The diameter the cursor outline and the stroke use for `tool`.
    pub fn size_for(&self, tool: Tool) -> f32 {
        if tool == Tool::Liquify {
            self.liquify_size
        } else {
            self.brush.size
        }
    }

    pub fn swap_colors(&mut self) {
        std::mem::swap(&mut self.foreground, &mut self.background);
    }

    pub fn reset_colors(&mut self) {
        self.foreground = Rgba::BLACK;
        self.background = Rgba::WHITE;
    }

    /// The text spec with the current foreground colour folded in.
    pub fn text_spec(&self) -> TextSpec {
        TextSpec {
            color: self.foreground,
            ..self.text.clone()
        }
    }
}

/// Alignment choices, re-exported so the panels do not reach into the engine.
pub const TEXT_ALIGNS: [TextAlign; 3] = TextAlign::ALL;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_unique_shortcut_and_a_label() {
        // Dodge and Burn share O, and the four healing tools share J, as in
        // Photoshop; pressing the key again cycles through them.
        let mut keys: Vec<char> = Tool::ALL
            .iter()
            .filter(|t| {
                !matches!(
                    t,
                    Tool::Burn
                        | Tool::HealBrush
                        | Tool::Patch
                        | Tool::ContentMove
                        | Tool::RedEye
                        | Tool::ArtHistoryBrush
                        | Tool::MixerBrush
                        | Tool::BackgroundEraser
                        | Tool::MagicEraser
                        | Tool::PatternStamp
                        | Tool::MagneticLasso
                        | Tool::PerspectiveCrop
                )
            })
            .filter_map(|t| t.shortcut())
            .collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "two tools share a shortcut key");
        for t in Tool::ALL {
            assert!(!t.label().is_empty());
            assert!(!t.hint().is_empty());
        }
    }

    #[test]
    fn every_tool_belongs_to_exactly_one_group() {
        let mut seen = Vec::new();
        for g in ToolGroup::ALL {
            for t in g.tools() {
                assert!(!seen.contains(&t), "{} is in two groups", t.label());
                seen.push(t);
            }
        }
        assert_eq!(
            seen.len(),
            Tool::ALL.len(),
            "a tool is missing from the palette"
        );
    }

    #[test]
    fn brush_like_tools_map_to_stroke_modes() {
        assert_eq!(Tool::Brush.stroke_mode(), Some(StrokeMode::Paint));
        assert_eq!(Tool::Eraser.stroke_mode(), Some(StrokeMode::Erase));
        assert_eq!(Tool::CloneStamp.stroke_mode(), Some(StrokeMode::Clone));
        assert_eq!(Tool::Smudge.stroke_mode(), Some(StrokeMode::Smudge));
        assert_eq!(Tool::Dodge.stroke_mode(), Some(StrokeMode::Dodge));
        assert_eq!(Tool::Hand.stroke_mode(), None);
        // Every engine stroke mode should be reachable from some tool.
        for m in StrokeMode::ALL {
            assert!(
                Tool::ALL.iter().any(|t| t.stroke_mode() == Some(m)),
                "{} has no tool",
                m.label()
            );
        }
    }

    #[test]
    fn painting_tools_are_classified_correctly() {
        assert!(Tool::Brush.paints());
        assert!(Tool::Type.paints());
        assert!(Tool::Smudge.paints());
        assert!(!Tool::Hand.paints());
        assert!(!Tool::Transform.paints());
        assert!(Tool::Lasso.is_selection());
        assert!(!Tool::Crop.is_selection());
        assert!(Tool::Dodge.has_brush_cursor());
        assert!(!Tool::Gradient.has_brush_cursor());
    }

    #[test]
    fn swapping_colours_twice_restores_them() {
        let mut o = ToolOptions::default();
        let (f, b) = (o.foreground, o.background);
        o.swap_colors();
        assert_eq!((o.foreground, o.background), (b, f));
        o.swap_colors();
        assert_eq!((o.foreground, o.background), (f, b));
    }

    #[test]
    fn the_text_spec_takes_the_foreground_colour() {
        let o = ToolOptions {
            foreground: Rgba::rgb(10, 20, 30),
            ..ToolOptions::default()
        };
        assert_eq!(o.text_spec().color, Rgba::rgb(10, 20, 30));
        assert_eq!(TEXT_ALIGNS.len(), 3);
    }
}
