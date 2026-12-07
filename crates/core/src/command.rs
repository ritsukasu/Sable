//! The command layer.
//!
//! Every edit the application can perform is one of these values. The GUI, the
//! CLI and the JSON control channel all build a [`Command`] and hand it to
//! [`Command::apply`], so there is exactly one implementation of each edit and
//! no path that can quietly skip the lock checks or the history entry.
//!
//! Commands are `serde`-serialisable, which is what makes a script or an agent
//! able to drive the editor:
//!
//! ```
//! use sable_core::prelude::*;
//! let mut doc = Document::new(64, 64, Some(Rgba::WHITE)).unwrap();
//! let cmd: Command = serde_json::from_str(
//!     r#"{"op":"adjust","adjustment":{"kind":"invert"}}"#
//! ).unwrap();
//! cmd.apply(&mut doc).unwrap();
//! assert_eq!(doc.composite().unwrap().get(0, 0), Rgba::BLACK);
//! ```

use crate::adjust::Adjustment;
use crate::blend::BlendMode;
use crate::color::Rgba;
use crate::document::{DocError, Document};
use crate::filter::Filter;
use crate::layer::{LayerId, LayerKind};
use crate::paint::{self, Brush, GradientKind, ShapeKind, Stroke, StrokeMode, ToneRange};
use crate::pixmap::Pixmap;
use crate::selection::{Mask, Rect, SelectionOp};
use crate::style::LayerStyle;
use crate::transform::Transform;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Command {
    // --- layers ---
    AddLayer {
        name: Option<String>,
    },
    /// A non-destructive adjustment that re-colours the layers below it.
    AddAdjustmentLayer {
        adjustment: Adjustment,
    },
    /// A vector shape layer. The geometry is the content, so the layer stays
    /// sharp at any size.
    AddShapeLayer {
        name: String,
        path: crate::path::Path,
        #[serde(default)]
        fill: Option<Rgba>,
        #[serde(default)]
        stroke: Option<crate::layer::ShapeStroke>,
    },
    /// Turns a layer into a smart object, so later transforms re-render
    /// from the original pixels instead of compounding.
    ConvertToSmartObject {
        #[serde(default)]
        layer: Option<LayerId>,
    },
    /// Saves a path under the Paths panel.
    AddPath {
        path: crate::path::Path,
    },
    /// Replaces a saved path's geometry: the result of dragging its anchors
    /// or handles with the Direct Selection tool.
    SetPath {
        index: usize,
        path: crate::path::Path,
    },
    /// Removes a saved path.
    DeletePath {
        index: usize,
    },
    /// Renames a saved path.
    RenamePath {
        index: usize,
        name: String,
    },
    /// Replaces the selection with a path's interior.
    PathToSelection {
        index: usize,
    },
    /// Fills a path's interior on the active layer.
    FillPath {
        index: usize,
        color: Rgba,
    },
    /// Strokes a path on the active layer.
    StrokePath {
        index: usize,
        color: Rgba,
        width: f32,
    },
    /// Re-tunes an existing adjustment layer.
    SetLayerAdjustment {
        layer: Option<LayerId>,
        adjustment: Adjustment,
    },
    AddGroup {
        name: Option<String>,
    },
    /// Moves a layer into a group, or back to the top level with `None`.
    MoveToGroup {
        layer: LayerId,
        group: Option<LayerId>,
    },
    SetGroupCollapsed {
        layer: LayerId,
        collapsed: bool,
    },
    DuplicateLayer {
        layer: Option<LayerId>,
    },
    DeleteLayer {
        layer: Option<LayerId>,
    },
    RenameLayer {
        layer: Option<LayerId>,
        name: String,
    },
    SelectLayer {
        layer: LayerId,
    },
    /// Makes the first layer with this name the active one. Recorded
    /// actions use it to find a layer in any document by its name.
    SelectLayerNamed {
        name: String,
    },
    ReorderLayer {
        layer: Option<LayerId>,
        delta: i32,
    },
    SetLayerVisible {
        layer: Option<LayerId>,
        visible: bool,
    },
    SetLayerLocked {
        layer: Option<LayerId>,
        locked: bool,
    },
    SetLayerOpacity {
        layer: Option<LayerId>,
        opacity: f32,
    },
    SetLayerBlend {
        layer: Option<LayerId>,
        blend: BlendMode,
    },
    SetLayerClipped {
        layer: Option<LayerId>,
        clipped: bool,
    },
    AddLayerMask {
        layer: Option<LayerId>,
    },
    ApplyLayerMask {
        layer: Option<LayerId>,
    },
    /// Joins all visible layers into one; hidden layers stay.
    MergeVisible,
    /// Adds a layer holding the visible image, leaving the stack as it was.
    StampVisible,
    DeleteHiddenLayers,
    /// New layer from the selection; with `cut`, removed from the original.
    LayerViaSelection {
        #[serde(default)]
        cut: bool,
    },
    MergeDown {
        layer: Option<LayerId>,
    },
    /// Moves the active layer, or the selected pixels when there is a selection.
    MoveLayer {
        dx: i64,
        dy: i64,
    },
    /// Scale, rotate and skew the active layer.
    TransformLayer {
        transform: Transform,
    },
    /// Non-destructive effects on a layer.
    SetLayerStyle {
        layer: Option<LayerId>,
        style: LayerStyle,
    },
    /// Adds prepared pixels as a new layer.
    ///
    /// Pasting and the type tool both use this. It carries a whole image, so
    /// it is meant to be built in code rather than written out by hand in the
    /// JSON control channel.
    PlaceImage {
        pixels: Pixmap,
        at: (i64, i64),
        name: String,
    },
    Flatten,

    // --- selection ---
    SelectAll,
    Deselect,
    InvertSelection,
    SelectRect {
        rect: Rect,
        mode: SelectionOp,
    },
    SelectEllipse {
        rect: Rect,
        mode: SelectionOp,
    },
    SelectPolygon {
        points: Vec<(f32, f32)>,
        mode: SelectionOp,
    },
    SelectByColor {
        x: i64,
        y: i64,
        tolerance: u8,
        contiguous: bool,
        mode: SelectionOp,
    },
    FeatherSelection {
        radius: u32,
    },
    ExpandSelection {
        amount: i32,
    },
    /// Color Range: selects every pixel near `color`, fading out to `fuzziness`.
    SelectColorRange {
        color: Rgba,
        fuzziness: u8,
        mode: SelectionOp,
    },
    /// Replaces the selection with every pixel of a similar colour.
    SelectSimilar {
        tolerance: u8,
    },
    /// Spreads the selection into touching pixels of a similar colour.
    GrowSelection {
        tolerance: u8,
    },
    /// Rounds the selection's edge and drops specks.
    SmoothSelection {
        radius: u32,
    },
    /// Select and Mask's edge controls in one step, applied in the order
    /// smooth, shift, feather, contrast.
    RefineEdge {
        smooth: u32,
        feather: u32,
        contrast: f32,
        shift: i32,
    },

    // --- painting ---
    Fill {
        color: Rgba,
    },
    Clear,
    BucketFill {
        x: i64,
        y: i64,
        color: Rgba,
        tolerance: u8,
        contiguous: bool,
    },
    /// A complete brush stroke, as a polyline of `(x, y, pressure)`.
    ///
    /// `mode` chooses what the stroke does: paint, erase, clone, smudge,
    /// blur, sharpen, dodge or burn. It defaults to painting, so a short
    /// hand-written script does not have to name it.
    Paint {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        color: Rgba,
        #[serde(default)]
        mode: StrokeMode,
        /// Where Clone copies from, relative to each painted pixel.
        #[serde(default)]
        clone_offset: (i64, i64),
        #[serde(default)]
        tone_range: ToneRange,
        /// Seeds the brush's per-dab jitter. Stored so that replaying the
        /// command — on commit, on undo, on redo, or from a script — lays
        /// down exactly the same dabs.
        #[serde(default)]
        seed: u64,
    },
    Gradient {
        kind: GradientKind,
        from: (f32, f32),
        to: (f32, f32),
        start: Rgba,
        end: Rgba,
        opacity: f32,
    },
    Shape {
        kind: ShapeKind,
        from: (f32, f32),
        to: (f32, f32),
        fill: Option<Rgba>,
        stroke: Option<(Rgba, f32)>,
        opacity: f32,
    },

    // --- image-wide ---
    Adjust {
        adjustment: Adjustment,
    },
    ApplyFilter {
        filter: Filter,
    },
    /// Paints the active layer back toward `source` (a layer from an earlier
    /// history state), wherever the brush goes.
    HistoryBrush {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        source: Pixmap,
        #[serde(default)]
        seed: u64,
    },
    /// Fills the selection with texture borrowed from around it.
    ContentAwareFill,
    /// Runs several commands as one step, in order. Filter Gallery and
    /// recorded actions use it so a stack of effects is one undo.
    Sequence {
        label: String,
        commands: Vec<Command>,
    },
    /// Runs `then` when the condition holds for the document and
    /// `otherwise` when it does not.
    When {
        condition: Condition,
        then: Vec<Command>,
        #[serde(default)]
        otherwise: Vec<Command>,
    },
    /// A gradient through any number of colour stops.
    GradientStops {
        kind: GradientKind,
        from: (f32, f32),
        to: (f32, f32),
        stops: Vec<crate::paint::GradientStop>,
        opacity: f32,
        #[serde(default)]
        reverse: bool,
    },
    /// Field, Iris, Tilt-Shift, Spin or Path blur.
    BlurGallery {
        spec: crate::blurgallery::BlurSpec,
    },
    /// Adds a filter to a smart object without touching its pixels.
    AddSmartFilter {
        #[serde(default)]
        layer: Option<LayerId>,
        filter: crate::filter::Filter,
    },
    RemoveSmartFilter {
        #[serde(default)]
        layer: Option<LayerId>,
        index: usize,
    },
    SetSmartFilterEnabled {
        #[serde(default)]
        layer: Option<LayerId>,
        index: usize,
        enabled: bool,
    },
    /// Clips a layer to a saved path.
    SetVectorMask {
        #[serde(default)]
        layer: Option<LayerId>,
        path_index: usize,
    },
    ClearVectorMask {
        #[serde(default)]
        layer: Option<LayerId>,
    },
    /// Bakes a vector mask into the layer's raster mask.
    RasterizeVectorMask {
        #[serde(default)]
        layer: Option<LayerId>,
    },
    /// Layer Comps: save, restore, refresh and delete a layer arrangement.
    AddComp {
        name: String,
    },
    ApplyComp {
        index: usize,
    },
    UpdateComp {
        index: usize,
    },
    DeleteComp {
        index: usize,
    },
    /// Artboards and slices: named regions that export as their own images.
    RenameComp {
        index: usize,
        name: String,
    },
    RenameRegion {
        kind: crate::regions::RegionKind,
        index: usize,
        name: String,
    },
    /// Replaces an artboard or slice, for moving and resizing it.
    SetRegion {
        kind: crate::regions::RegionKind,
        index: usize,
        region: crate::regions::Region,
    },
    AddArtboard {
        region: crate::regions::Region,
    },
    RemoveArtboard {
        index: usize,
    },
    AddSlice {
        region: crate::regions::Region,
    },
    RemoveSlice {
        index: usize,
    },
    /// Straightens a four-cornered area (top-left, top-right, bottom-right,
    /// bottom-left) into a new canvas of the given size.
    PerspectiveCrop {
        quad: [(f32, f32); 4],
        width: u32,
        height: u32,
    },
    /// Photoshop's Warp: a control grid, `(cols + 1) * (rows + 1)` points
    /// long, row by row, each at its new position.
    MeshWarp {
        cols: u32,
        rows: u32,
        points: Vec<(f32, f32)>,
    },
    /// Pins as `(from, to)`; the layer follows.
    PuppetWarp {
        pins: Vec<((f32, f32), (f32, f32))>,
    },
    /// Carries the picture inside one quad onto another.
    PerspectiveWarp {
        from: [(f32, f32); 4],
        to: [(f32, f32); 4],
    },
    /// Moves the layer's colours toward another image's.
    MatchColor {
        source: Pixmap,
        intensity: f32,
        luminance: f32,
        neutralize: bool,
    },
    /// Magnetic Lasso: a selection that follows edges between the anchors.
    SelectMagnetic {
        anchors: Vec<(f32, f32)>,
        closed: bool,
        search: u32,
        mode: SelectionOp,
    },
    /// Darkens red pupils inside a circle.
    RedEye {
        x: f32,
        y: f32,
        radius: f32,
        darken: f32,
    },
    /// Turns the clicked colour transparent.
    MagicEraser {
        x: i64,
        y: i64,
        tolerance: u8,
        contiguous: bool,
    },
    /// Erases the colour under the first dab, wherever the brush goes.
    BackgroundErase {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        tolerance: u8,
    },
    /// Paints a tile of `pattern`, anchored to the document.
    PatternStamp {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        pattern: Pixmap,
        #[serde(default)]
        seed: u64,
    },
    /// Wet paint that drags and picks up colour. `wetness`, `load` and `mix`
    /// are percentages.
    MixerBrush {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        color: Rgba,
        wetness: f32,
        load: f32,
        mix: f32,
    },
    /// Repaints from an earlier state as loose painterly strokes.
    ArtHistoryBrush {
        points: Vec<(f32, f32, f32)>,
        brush: Brush,
        source: Pixmap,
        #[serde(default)]
        seed: u64,
    },
    /// Heals whatever a brush stroke covers from its surroundings.
    SpotHeal {
        points: Vec<(f32, f32)>,
        size: f32,
        #[serde(default)]
        seed: u64,
    },
    /// Shrinks the picture by removing its least interesting seams.
    ContentAwareScale {
        width: u32,
        height: u32,
    },
    AddGuide {
        vertical: bool,
        position: f32,
    },
    MoveGuide {
        index: usize,
        position: f32,
    },
    RemoveGuide {
        index: usize,
    },
    ClearGuides,
    /// Creates a live text layer, or re-sets an existing one. The pixels are
    /// the rendered text, placed at `text.origin`.
    SetText {
        /// `None` makes a new layer; `Some` edits that text layer.
        layer: Option<LayerId>,
        text: crate::text::TextLayer,
        pixels: Pixmap,
    },
    /// Liquify brush work, replayed from the original pixels.
    Liquify {
        strokes: Vec<crate::liquify::Stroke>,
        /// The Freeze Mask: canvas-sized, 255 where pixels are protected.
        /// Empty when nothing is frozen.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        frozen: Vec<u8>,
    },
    /// Clone-with-tone-matching: paints texture from `offset` away, shifted
    /// to the local colour. The Healing Brush with a sampled source.
    HealFrom {
        points: Vec<(f32, f32)>,
        size: f32,
        offset: (f32, f32),
        #[serde(default)]
        seed: u64,
    },
    /// Replaces the selection with texture from `dx, dy` away, tone-matched
    /// to its surroundings.
    Patch {
        dx: i64,
        dy: i64,
    },
    /// Moves the selected pixels by `dx, dy` and fills the gap they left from
    /// the surroundings.
    ContentAwareMove {
        dx: i64,
        dy: i64,
    },
    Resize {
        width: u32,
        height: u32,
    },
    ResizeCanvas {
        width: u32,
        height: u32,
        offset: (i64, i64),
    },
    Crop {
        rect: Rect,
    },
    CropToSelection,
    Flip {
        horizontal: bool,
    },
    Rotate {
        quarter_turns: i32,
    },
}

impl Command {
    /// A short name for the History panel and the CLI's log.
    pub fn label(&self) -> String {
        use Command::*;
        match self {
            AddLayer { .. } => "New Layer".into(),
            AddAdjustmentLayer { adjustment } => format!("{} Layer", adjustment.label()),
            AddShapeLayer { name, .. } => format!("Shape Layer \"{name}\""),
            ConvertToSmartObject { .. } => "Convert to Smart Object".into(),
            AddPath { .. } => "New Path".into(),
            SetPath { .. } => "Edit Path".into(),
            DeletePath { .. } => "Delete Path".into(),
            RenamePath { .. } => "Rename Path".into(),
            PathToSelection { .. } => "Path to Selection".into(),
            FillPath { .. } => "Fill Path".into(),
            StrokePath { .. } => "Stroke Path".into(),
            SetLayerAdjustment { adjustment, .. } => format!("Edit {}", adjustment.label()),
            AddGroup { .. } => "New Group".into(),
            MoveToGroup { group: Some(_), .. } => "Move Into Group".into(),
            MoveToGroup { .. } => "Move Out Of Group".into(),
            SetGroupCollapsed {
                collapsed: true, ..
            } => "Collapse Group".into(),
            SetGroupCollapsed { .. } => "Expand Group".into(),
            DuplicateLayer { .. } => "Duplicate Layer".into(),
            DeleteLayer { .. } => "Delete Layer".into(),
            RenameLayer { .. } => "Rename Layer".into(),
            SelectLayer { .. } | SelectLayerNamed { .. } => "Select Layer".into(),
            When { .. } => "Conditional".into(),
            ReorderLayer { delta, .. } => {
                if *delta >= 0 {
                    "Bring Forward".into()
                } else {
                    "Send Backward".into()
                }
            }
            SetLayerVisible { .. } => "Toggle Visibility".into(),
            SetLayerLocked { .. } => "Toggle Lock".into(),
            SetLayerOpacity { .. } => "Layer Opacity".into(),
            SetLayerBlend { blend, .. } => format!("Blend: {}", blend.label()),
            SetLayerClipped { .. } => "Clipping Mask".into(),
            AddLayerMask { .. } => "Add Layer Mask".into(),
            ApplyLayerMask { .. } => "Apply Layer Mask".into(),
            MergeDown { .. } => "Merge Down".into(),
            MergeVisible => "Merge Visible".into(),
            StampVisible => "Stamp Visible".into(),
            DeleteHiddenLayers => "Delete Hidden Layers".into(),
            LayerViaSelection { cut: false } => "Layer via Copy".into(),
            LayerViaSelection { cut: true } => "Layer via Cut".into(),
            MoveLayer { .. } => "Move".into(),
            TransformLayer { .. } => "Free Transform".into(),
            SetLayerStyle { .. } => "Layer Style".into(),
            PlaceImage { name, .. } => format!("Place {name}"),
            Flatten => "Flatten Image".into(),
            SelectAll => "Select All".into(),
            Deselect => "Deselect".into(),
            InvertSelection => "Inverse Selection".into(),
            SelectRect { .. } => "Rectangular Selection".into(),
            SelectEllipse { .. } => "Elliptical Selection".into(),
            SelectPolygon { .. } => "Lasso Selection".into(),
            SelectByColor { .. } => "Magic Wand".into(),
            FeatherSelection { .. } => "Feather Selection".into(),
            SelectColorRange { .. } => "Color Range".into(),
            Sequence { label, .. } => label.clone(),
            AddComp { .. } => "New Layer Comp".into(),
            RenameComp { .. } => "Rename Layer Comp".into(),
            RenameRegion { kind, .. } => match kind {
                crate::regions::RegionKind::Artboard => "Rename Artboard".into(),
                crate::regions::RegionKind::Slice => "Rename Slice".into(),
            },
            SetRegion { kind, .. } => match kind {
                crate::regions::RegionKind::Artboard => "Resize Artboard".into(),
                crate::regions::RegionKind::Slice => "Resize Slice".into(),
            },
            ApplyComp { .. } => "Apply Layer Comp".into(),
            UpdateComp { .. } => "Update Layer Comp".into(),
            DeleteComp { .. } => "Delete Layer Comp".into(),
            AddArtboard { .. } => "New Artboard".into(),
            RemoveArtboard { .. } => "Delete Artboard".into(),
            AddSlice { .. } => "New Slice".into(),
            RemoveSlice { .. } => "Delete Slice".into(),
            GradientStops { .. } => "Gradient".into(),
            BlurGallery { spec } => match spec {
                crate::blurgallery::BlurSpec::Field { .. } => "Field Blur".into(),
                crate::blurgallery::BlurSpec::Iris { .. } => "Iris Blur".into(),
                crate::blurgallery::BlurSpec::TiltShift { .. } => "Tilt-Shift".into(),
                crate::blurgallery::BlurSpec::Spin { .. } => "Spin Blur".into(),
                crate::blurgallery::BlurSpec::Path { .. } => "Path Blur".into(),
            },
            AddSmartFilter { filter, .. } => format!("Smart Filter: {}", filter.label()),
            RemoveSmartFilter { .. } => "Delete Smart Filter".into(),
            SetSmartFilterEnabled { enabled, .. } => if *enabled {
                "Show Smart Filter"
            } else {
                "Hide Smart Filter"
            }
            .into(),
            SetVectorMask { .. } => "Add Vector Mask".into(),
            ClearVectorMask { .. } => "Delete Vector Mask".into(),
            RasterizeVectorMask { .. } => "Rasterize Vector Mask".into(),
            PerspectiveCrop { .. } => "Perspective Crop".into(),
            MeshWarp { .. } => "Warp".into(),
            PuppetWarp { .. } => "Puppet Warp".into(),
            PerspectiveWarp { .. } => "Perspective Warp".into(),
            MatchColor { .. } => "Match Color".into(),
            SelectMagnetic { .. } => "Magnetic Lasso".into(),
            RedEye { .. } => "Red Eye".into(),
            MagicEraser { .. } => "Magic Eraser".into(),
            BackgroundErase { .. } => "Background Eraser".into(),
            PatternStamp { .. } => "Pattern Stamp".into(),
            MixerBrush { .. } => "Mixer Brush".into(),
            ArtHistoryBrush { .. } => "Art History Brush".into(),
            SelectSimilar { .. } => "Select Similar".into(),
            GrowSelection { .. } => "Grow Selection".into(),
            SmoothSelection { .. } => "Smooth Selection".into(),
            RefineEdge { .. } => "Refine Edge".into(),
            ExpandSelection { amount } => {
                if *amount >= 0 {
                    "Expand Selection".into()
                } else {
                    "Contract Selection".into()
                }
            }
            Fill { .. } => "Fill".into(),
            Clear => "Clear".into(),
            BucketFill { .. } => "Paint Bucket".into(),
            Paint { mode, .. } => mode.label().into(),
            Gradient { .. } => "Gradient".into(),
            Shape { kind, .. } => match kind {
                ShapeKind::Rectangle => "Rectangle".into(),
                ShapeKind::Ellipse => "Ellipse".into(),
                ShapeKind::Line => "Line".into(),
            },
            Adjust { adjustment } => adjustment.label().into(),
            ApplyFilter { filter } => filter.label().into(),
            Liquify { .. } => "Liquify".into(),
            HealFrom { .. } => "Healing Brush".into(),
            Patch { .. } => "Patch".into(),
            ContentAwareMove { .. } => "Content-Aware Move".into(),
            HistoryBrush { .. } => "History Brush".into(),
            ContentAwareFill => "Content-Aware Fill".into(),
            SetText { layer: None, .. } => "New Text Layer".into(),
            SetText { .. } => "Edit Text".into(),
            AddGuide { .. } => "New Guide".into(),
            MoveGuide { .. } => "Move Guide".into(),
            RemoveGuide { .. } => "Delete Guide".into(),
            ClearGuides => "Clear Guides".into(),
            ContentAwareScale { .. } => "Content-Aware Scale".into(),
            SpotHeal { .. } => "Spot Healing Brush".into(),
            Resize { .. } => "Image Size".into(),
            ResizeCanvas { .. } => "Canvas Size".into(),
            Crop { .. } | CropToSelection => "Crop".into(),
            Flip { horizontal } => {
                if *horizontal {
                    "Flip Horizontal".into()
                } else {
                    "Flip Vertical".into()
                }
            }
            Rotate { quarter_turns } => format!("Rotate {}°", quarter_turns.rem_euclid(4) * 90),
        }
    }

    /// Whether this command changes pixels or structure, and so deserves a
    /// history entry. Selecting a layer or changing the selection does not.
    pub fn is_undoable(&self) -> bool {
        !matches!(
            self,
            Command::SelectLayer { .. } | Command::SelectLayerNamed { .. }
        )
    }

    /// A copy with `{name}` placeholders in every text field replaced by the
    /// matching value, so one action can name layers or text after the file
    /// it is running on.
    pub fn with_variables(&self, vars: &[(&str, String)]) -> Command {
        fn walk(v: &mut serde_json::Value, vars: &[(&str, String)]) {
            match v {
                serde_json::Value::String(text) => {
                    for (k, val) in vars {
                        *text = text.replace(&format!("{{{k}}}"), val);
                    }
                }
                serde_json::Value::Object(m) => m.values_mut().for_each(|x| walk(x, vars)),
                serde_json::Value::Array(a) => a.iter_mut().for_each(|x| walk(x, vars)),
                _ => {}
            }
        }
        let Ok(mut value) = serde_json::to_value(self) else {
            return self.clone();
        };
        walk(&mut value, vars);
        serde_json::from_value(value).unwrap_or_else(|_| self.clone())
    }

    /// Runs the command against a document.
    ///
    /// The document is only mutated on success for the operations that can
    /// fail their validation up front; a command that fails half way (which
    /// only `Flatten` and `MergeDown` can) is still safe, because the caller
    /// restores the previous snapshot from history.
    pub fn apply(&self, doc: &mut Document) -> Result<(), DocError> {
        use Command::*;
        let target = |doc: &Document, id: &Option<LayerId>| id.unwrap_or(doc.active);
        match self {
            // --- layers ---
            AddLayer { name } => {
                doc.add_empty_layer(name.clone().unwrap_or_else(|| "Layer".into()))?;
            }
            AddAdjustmentLayer { adjustment } => {
                doc.add_adjustment_layer(adjustment.clone())?;
            }
            AddShapeLayer {
                name,
                path,
                fill,
                stroke,
            } => {
                doc.add_shape_layer(name.clone(), path.clone(), *fill, *stroke)?;
            }
            ConvertToSmartObject { layer } => {
                let id = target(doc, layer);
                doc.convert_to_smart(id)?;
            }
            AddPath { path } => {
                doc.add_path(path.clone());
            }
            SetPath { index, path } => {
                let slot = doc
                    .paths
                    .get_mut(*index)
                    .ok_or(DocError::NoSuchPath(*index))?;
                *slot = path.clone();
                doc.active_path = Some(*index);
            }
            DeletePath { index } => {
                doc.remove_path(*index)?;
            }
            RenamePath { index, name } => {
                let p = doc
                    .paths
                    .get_mut(*index)
                    .ok_or(DocError::NoSuchPath(*index))?;
                p.name = name.clone();
            }
            PathToSelection { index } => doc.path_to_selection(*index)?,
            FillPath { index, color } => doc.fill_path(*index, *color)?,
            StrokePath {
                index,
                color,
                width,
            } => doc.stroke_path(*index, *color, *width)?,
            SetLayerAdjustment { layer, adjustment } => {
                let id = target(doc, layer);
                let l = doc.layer_mut(id)?;
                match &mut l.kind {
                    LayerKind::Adjustment { adjustment: slot } => *slot = adjustment.clone(),
                    _ => return Err(DocError::NotRaster(id)),
                }
                l.name = adjustment.label().to_string();
            }
            AddGroup { name } => {
                doc.add_group(name.clone().unwrap_or_else(|| "Group".into()))?;
            }
            MoveToGroup { layer, group } => doc.move_to_group(*layer, *group)?,
            SetGroupCollapsed { layer, collapsed } => {
                let l = doc.layer_mut(*layer)?;
                match &mut l.kind {
                    LayerKind::Group {
                        collapsed: slot, ..
                    } => *slot = *collapsed,
                    _ => return Err(DocError::NoSuchLayer(*layer)),
                }
            }
            DuplicateLayer { layer } => {
                let id = target(doc, layer);
                doc.duplicate_layer(id)?;
            }
            DeleteLayer { layer } => {
                let id = target(doc, layer);
                doc.remove_layer(id)?;
            }
            RenameLayer { layer, name } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.name = name.clone();
            }
            SelectLayer { layer } => {
                // Validate before assigning: an unknown id must not leave the
                // document pointing at a layer that does not exist.
                doc.layer(*layer)?;
                doc.active = *layer;
            }
            SelectLayerNamed { name } => {
                let id = doc
                    .layers
                    .iter()
                    .find(|l| &l.name == name)
                    .map(|l| l.id)
                    .ok_or_else(|| {
                        DocError::Invalid(format!("there is no layer named {name:?}"))
                    })?;
                doc.active = id;
            }
            When {
                condition,
                then,
                otherwise,
            } => {
                let branch = if condition.holds(doc) {
                    then
                } else {
                    otherwise
                };
                for c in branch {
                    c.apply(doc)?;
                }
            }
            ReorderLayer { layer, delta } => {
                let id = target(doc, layer);
                doc.reorder_layer(id, *delta)?;
            }
            SetLayerVisible { layer, visible } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.visible = *visible;
            }
            SetLayerLocked { layer, locked } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.locked = *locked;
            }
            SetLayerOpacity { layer, opacity } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.opacity = opacity.clamp(0.0, 1.0);
            }
            SetLayerBlend { layer, blend } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.blend = *blend;
            }
            SetLayerClipped { layer, clipped } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.clipped = *clipped;
            }
            AddLayerMask { layer } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.add_mask()?;
            }
            ApplyLayerMask { layer } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.apply_mask();
            }
            MergeDown { layer } => {
                let id = target(doc, layer);
                doc.merge_down(id)?;
            }
            MoveLayer { dx, dy } => doc.translate_active(*dx, *dy)?,
            TransformLayer { transform } => doc.transform_active(transform)?,
            SetLayerStyle { layer, style } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.style = *style;
            }
            PlaceImage { pixels, at, name } => {
                doc.place_image(pixels, *at, name.clone())?;
            }
            Flatten => doc.flatten(None)?,
            MergeVisible => doc.merge_visible()?,
            StampVisible => {
                doc.stamp_visible()?;
            }
            DeleteHiddenLayers => doc.delete_hidden_layers()?,
            LayerViaSelection { cut } => {
                doc.layer_via_selection(*cut)?;
            }

            // --- selection ---
            SelectAll => doc.select_all()?,
            Deselect => doc.deselect(),
            InvertSelection => doc.invert_selection()?,
            SelectRect { rect, mode } => {
                let m = Mask::rect(doc.width, doc.height, *rect)?;
                doc.set_selection(m, *mode);
            }
            SelectEllipse { rect, mode } => {
                let m = Mask::ellipse(doc.width, doc.height, *rect)?;
                doc.set_selection(m, *mode);
            }
            SelectPolygon { points, mode } => {
                let m = Mask::polygon(doc.width, doc.height, points)?;
                doc.set_selection(m, *mode);
            }
            SelectByColor {
                x,
                y,
                tolerance,
                contiguous,
                mode,
            } => {
                let m = {
                    let l = doc.active_layer()?;
                    Mask::magic_wand(&l.pixels, *x, *y, *tolerance, *contiguous)?
                };
                doc.set_selection(m, *mode);
            }
            FeatherSelection { radius } => {
                if let Some(m) = &mut doc.selection {
                    m.feather(*radius);
                } else {
                    return Err(DocError::EmptySelection);
                }
            }
            ExpandSelection { amount } => {
                if let Some(m) = &mut doc.selection {
                    m.expand(*amount);
                    if m.is_empty() {
                        doc.selection = None;
                    }
                } else {
                    return Err(DocError::EmptySelection);
                }
            }
            SelectColorRange {
                color,
                fuzziness,
                mode,
            } => {
                let m = Mask::color_range(&doc.active_layer()?.pixels, *color, *fuzziness)?;
                if m.is_empty() && *mode == SelectionOp::Replace {
                    doc.selection = None;
                } else {
                    doc.set_selection(m, *mode);
                }
            }
            SelectSimilar { tolerance } => {
                let sel = doc.selection.clone().ok_or(DocError::EmptySelection)?;
                let m = Mask::similar(&doc.active_layer()?.pixels, &sel, *tolerance)?;
                doc.selection = if m.is_empty() { None } else { Some(m) };
            }
            GrowSelection { tolerance } => {
                let mut sel = doc.selection.clone().ok_or(DocError::EmptySelection)?;
                sel.grow(&doc.active_layer()?.pixels, *tolerance);
                doc.selection = Some(sel);
            }
            SmoothSelection { radius } => {
                let m = doc.selection.as_mut().ok_or(DocError::EmptySelection)?;
                m.smooth((*radius).min(250));
                if m.is_empty() {
                    doc.selection = None;
                }
            }
            RefineEdge {
                smooth,
                feather,
                contrast,
                shift,
            } => {
                let m = doc.selection.as_mut().ok_or(DocError::EmptySelection)?;
                m.smooth((*smooth).min(250));
                m.expand((*shift).clamp(-250, 250));
                m.feather((*feather).min(250));
                m.contrast(*contrast);
                if m.is_empty() {
                    doc.selection = None;
                }
            }

            // --- painting ---
            Fill { color } => doc.fill(*color)?,
            Clear => doc.clear()?,
            BucketFill {
                x,
                y,
                color,
                tolerance,
                contiguous,
            } => {
                paint::bucket_fill(doc, *x, *y, *color, *tolerance, *contiguous)?;
            }
            Paint {
                points,
                brush,
                color,
                mode,
                clone_offset,
                tone_range,
                seed,
            } => {
                let mut s = Stroke::with_mode(doc.width, doc.height, *brush, *color, *mode);
                s.set_seed(*seed);
                s.clone_offset = *clone_offset;
                s.tone_range = *tone_range;
                for &(x, y, p) in points {
                    s.add_point(x, y, p);
                }
                s.commit(doc)?;
            }
            Gradient {
                kind,
                from,
                to,
                start,
                end,
                opacity,
            } => {
                paint::gradient(doc, *kind, *from, *to, *start, *end, *opacity)?;
            }
            Shape {
                kind,
                from,
                to,
                fill,
                stroke,
                opacity,
            } => {
                paint::draw_shape(doc, *kind, *from, *to, *fill, *stroke, *opacity)?;
            }

            // --- image-wide ---
            Adjust { adjustment } => {
                // Snapshot the coverage first: the closure cannot borrow the
                // document while the layer is mutably borrowed.
                let cov = coverage_table(doc);
                let w = doc.width;
                let layer = doc.active_layer_mut()?;
                match &cov {
                    None => adjustment.apply(&mut layer.pixels),
                    Some(c) => adjustment.apply_masked(&mut layer.pixels, |x, y| {
                        c[y as usize * w as usize + x as usize]
                    }),
                }
            }
            // On a smart object a filter stays editable: it joins the layer's
            // smart filters instead of rewriting pixels.
            ApplyFilter { filter } if doc.active_layer()?.kind.is_smart() => {
                AddSmartFilter {
                    layer: None,
                    filter: *filter,
                }
                .apply(doc)?;
            }
            ApplyFilter { filter } => {
                let cov = coverage_table(doc);
                let (w, seed) = (doc.width, doc.dither_seed);
                let layer = doc.active_layer_mut()?;
                layer.pixels = match &cov {
                    None => filter.apply(&layer.pixels, seed),
                    Some(c) => filter.apply_masked(&layer.pixels, seed, |x, y| {
                        c[y as usize * w as usize + x as usize]
                    }),
                };
            }
            HistoryBrush {
                points,
                brush,
                source,
                seed,
            } => {
                let mut st = Stroke::new(doc.width, doc.height, *brush, Rgba::BLACK, false);
                st.set_seed(*seed);
                for &(x, y, p) in points {
                    st.add_point(x, y, p);
                }
                let cov = st.coverage().to_vec();
                let sel = coverage_table(doc);
                let w = doc.width;
                let layer = doc.active_layer_mut()?;
                if source.width() != layer.pixels.width()
                    || source.height() != layer.pixels.height()
                {
                    return Err(DocError::SourceMismatch);
                }
                layer.pixels = layer.pixels.mixed_toward(source, |x, y| {
                    let i = y as usize * w as usize + x as usize;
                    let c = cov.get(i).copied().unwrap_or(0) as f32 / 255.0;
                    match &sel {
                        Some(s) => c * s[i],
                        None => c,
                    }
                });
            }
            AddComp { name } => {
                if name.trim().is_empty() {
                    return Err(DocError::Invalid("a layer comp needs a name".into()));
                }
                if doc.comps.len() >= 64 {
                    return Err(DocError::Invalid(
                        "a document holds at most 64 comps".into(),
                    ));
                }
                let comp = doc.capture_comp(name);
                doc.comps.push(comp);
            }
            RenameComp { index, name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(DocError::Invalid("a layer comp needs a name".into()));
                }
                let comp = doc
                    .comps
                    .get_mut(*index)
                    .ok_or_else(|| DocError::Invalid(format!("there is no layer comp {index}")))?;
                comp.name = name.to_string();
            }
            RenameRegion { kind, index, name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(DocError::Invalid("a region needs a name".into()));
                }
                let list = match kind {
                    crate::regions::RegionKind::Artboard => &mut doc.artboards,
                    crate::regions::RegionKind::Slice => &mut doc.slices,
                };
                let region = list
                    .get_mut(*index)
                    .ok_or_else(|| DocError::Invalid(format!("there is no region {index}")))?;
                region.name = name.to_string();
            }
            SetRegion {
                kind,
                index,
                region,
            } => {
                region.validate(doc)?;
                let list = match kind {
                    crate::regions::RegionKind::Artboard => &mut doc.artboards,
                    crate::regions::RegionKind::Slice => &mut doc.slices,
                };
                *list
                    .get_mut(*index)
                    .ok_or_else(|| DocError::Invalid(format!("there is no region {index}")))? =
                    region.clone();
            }
            ApplyComp { index } => doc.restore_comp(*index)?,
            UpdateComp { index } => {
                let name = doc
                    .comps
                    .get(*index)
                    .map(|c| c.name.clone())
                    .ok_or_else(|| DocError::Invalid(format!("there is no layer comp {index}")))?;
                doc.comps[*index] = doc.capture_comp(&name);
            }
            DeleteComp { index } => {
                if *index >= doc.comps.len() {
                    return Err(DocError::Invalid(format!("there is no layer comp {index}")));
                }
                doc.comps.remove(*index);
            }
            AddArtboard { region } => {
                region.validate(doc)?;
                if doc.artboards.len() >= 64 {
                    return Err(DocError::Invalid(
                        "a document holds at most 64 artboards".into(),
                    ));
                }
                doc.artboards.push(region.clone());
            }
            RemoveArtboard { index } => {
                if *index >= doc.artboards.len() {
                    return Err(DocError::Invalid(format!("there is no artboard {index}")));
                }
                doc.artboards.remove(*index);
            }
            AddSlice { region } => {
                region.validate(doc)?;
                if doc.slices.len() >= 256 {
                    return Err(DocError::Invalid(
                        "a document holds at most 256 slices".into(),
                    ));
                }
                doc.slices.push(region.clone());
            }
            RemoveSlice { index } => {
                if *index >= doc.slices.len() {
                    return Err(DocError::Invalid(format!("there is no slice {index}")));
                }
                doc.slices.remove(*index);
            }
            Sequence { commands, .. } => {
                for c in commands {
                    c.apply(doc)?;
                }
            }
            GradientStops {
                kind,
                from,
                to,
                stops,
                opacity,
                reverse,
            } => paint::gradient_stops(doc, *kind, *from, *to, stops, *opacity, *reverse)?,
            BlurGallery { spec } => {
                let original = doc.active_layer()?.pixels.clone();
                let blurred = crate::blurgallery::render(&original, spec)?;
                let result = crate::warp::coverage_blend(doc, &original, blurred);
                doc.active_layer_mut()?.pixels = result;
            }
            AddSmartFilter { layer, filter } => {
                let id = target(doc, layer);
                let l = doc.layer_mut(id)?;
                let crate::layer::LayerKind::Smart { filters, .. } = &mut l.kind else {
                    return Err(DocError::Invalid(
                        "smart filters need a smart object; use Convert to Smart Object first"
                            .into(),
                    ));
                };
                if filters.len() >= 32 {
                    return Err(DocError::Invalid(
                        "a smart object holds at most 32 filters".into(),
                    ));
                }
                filters.push(crate::layer::SmartFilter {
                    filter: *filter,
                    enabled: true,
                });
                l.rebuild_smart();
            }
            RemoveSmartFilter { layer, index } => {
                let id = target(doc, layer);
                let l = doc.layer_mut(id)?;
                match &mut l.kind {
                    crate::layer::LayerKind::Smart { filters, .. } if *index < filters.len() => {
                        filters.remove(*index);
                    }
                    _ => {
                        return Err(DocError::Invalid(format!(
                            "there is no smart filter {index}"
                        )))
                    }
                }
                l.rebuild_smart();
            }
            SetSmartFilterEnabled {
                layer,
                index,
                enabled,
            } => {
                let id = target(doc, layer);
                let l = doc.layer_mut(id)?;
                match &mut l.kind {
                    crate::layer::LayerKind::Smart { filters, .. } if *index < filters.len() => {
                        filters[*index].enabled = *enabled;
                    }
                    _ => {
                        return Err(DocError::Invalid(format!(
                            "there is no smart filter {index}"
                        )))
                    }
                }
                l.rebuild_smart();
            }
            SetVectorMask { layer, path_index } => {
                let id = target(doc, layer);
                let path = doc
                    .paths
                    .get(*path_index)
                    .cloned()
                    .ok_or(DocError::NoSuchPath(*path_index))?;
                doc.layer_mut(id)?.vector_mask = Some(path);
            }
            ClearVectorMask { layer } => {
                let id = target(doc, layer);
                doc.layer_mut(id)?.vector_mask = None;
            }
            RasterizeVectorMask { layer } => {
                let id = target(doc, layer);
                let (w, h) = (doc.width, doc.height);
                let l = doc.layer_mut(id)?;
                let Some(path) = l.vector_mask.take() else {
                    return Err(DocError::Invalid("this layer has no vector mask".into()));
                };
                let mut baked = path.fill_mask(w, h)?;
                if let Some(m) = &l.mask {
                    for y in 0..h.min(m.height()) as i64 {
                        for x in 0..w.min(m.width()) as i64 {
                            baked.set(
                                x,
                                y,
                                ((baked.get(x, y) as u16 * m.get(x, y) as u16) / 255) as u8,
                            );
                        }
                    }
                }
                l.mask = Some(baked);
            }
            PerspectiveCrop {
                quad,
                width,
                height,
            } => crate::warp::perspective_crop(doc, *quad, *width, *height)?,
            MeshWarp { cols, rows, points } => crate::warp::mesh_warp(doc, *cols, *rows, points)?,
            PuppetWarp { pins } => crate::warp::puppet_warp(doc, pins)?,
            PerspectiveWarp { from, to } => crate::warp::perspective_warp(doc, *from, *to)?,
            MatchColor {
                source,
                intensity,
                luminance,
                neutralize,
            } => crate::warp::match_color(doc, source, *intensity, *luminance, *neutralize)?,
            SelectMagnetic {
                anchors,
                closed,
                search,
                mode,
            } => {
                let pts: Vec<(f32, f32)> = anchors
                    .iter()
                    .copied()
                    .filter(|p| p.0.is_finite() && p.1.is_finite())
                    .take(2000)
                    .collect();
                if pts.len() < 2 {
                    return Err(DocError::Invalid(
                        "a magnetic lasso needs at least two anchors".into(),
                    ));
                }
                let flat = doc.composite()?;
                let mut poly = Vec::new();
                let legs = if *closed { pts.len() } else { pts.len() - 1 };
                for i in 0..legs {
                    let leg =
                        crate::magnetic::trace(&flat, pts[i], pts[(i + 1) % pts.len()], *search);
                    poly.extend(leg);
                }
                let m = Mask::polygon(doc.width, doc.height, &poly)?;
                doc.set_selection(m, *mode);
            }
            RedEye {
                x,
                y,
                radius,
                darken,
            } => crate::retouch::red_eye(doc, *x, *y, *radius, *darken)?,
            MagicEraser {
                x,
                y,
                tolerance,
                contiguous,
            } => crate::retouch::magic_erase(doc, *x, *y, *tolerance, *contiguous)?,
            BackgroundErase {
                points,
                brush,
                tolerance,
            } => crate::retouch::background_erase(doc, points, *brush, *tolerance)?,
            PatternStamp {
                points,
                brush,
                pattern,
                seed,
            } => crate::retouch::pattern_stamp(doc, points, *brush, pattern, *seed)?,
            MixerBrush {
                points,
                brush,
                color,
                wetness,
                load,
                mix,
            } => crate::retouch::mixer_brush(doc, points, *brush, *color, *wetness, *load, *mix)?,
            ArtHistoryBrush {
                points,
                brush,
                source,
                seed,
            } => crate::retouch::art_history(doc, points, *brush, source, *seed)?,
            ContentAwareFill => {
                let sel = doc.selection.clone().ok_or(DocError::EmptySelection)?;
                let (w, h) = (doc.width as usize, doc.height as usize);
                let mut hole = vec![false; w * h];
                for y in 0..h {
                    for x in 0..w {
                        hole[y * w + x] = sel.get(x as i64, y as i64) >= 128;
                    }
                }
                if !hole.iter().any(|b| *b) {
                    return Err(DocError::EmptySelection);
                }
                let layer = doc.active_layer_mut()?;
                layer.pixels = crate::inpaint::inpaint(&layer.pixels, &hole, 4, 1)?;
            }
            SpotHeal { points, size, seed } => {
                let brush = Brush {
                    size: if size.is_finite() {
                        size.clamp(1.0, 500.0)
                    } else {
                        10.0
                    },
                    hardness: 1.0,
                    ..Brush::default()
                };
                let mut st = Stroke::new(doc.width, doc.height, brush, Rgba::BLACK, false);
                for &(x, y) in points {
                    st.add_point(x, y, 1.0);
                }
                let hole: Vec<bool> = st.coverage().iter().map(|c| *c >= 128).collect();
                if hole.iter().any(|b| *b) && !hole.iter().all(|b| *b) {
                    let layer = doc.active_layer_mut()?;
                    layer.pixels = crate::inpaint::inpaint(&layer.pixels, &hole, 3, *seed)?;
                } else {
                    // Still an error for a locked layer, even when there is
                    // nothing under the brush to heal.
                    doc.active_layer_mut()?;
                }
            }
            ContentAwareScale { width, height } => doc.content_aware_scale(*width, *height)?,
            AddGuide { vertical, position } => {
                if !position.is_finite() {
                    return Err(DocError::BadGuide);
                }
                doc.guides.push(crate::document::Guide {
                    vertical: *vertical,
                    position: *position,
                });
            }
            MoveGuide { index, position } => {
                if !position.is_finite() {
                    return Err(DocError::BadGuide);
                }
                doc.guides
                    .get_mut(*index)
                    .ok_or(DocError::NoSuchGuide(*index))?
                    .position = *position;
            }
            RemoveGuide { index } => {
                if *index >= doc.guides.len() {
                    return Err(DocError::NoSuchGuide(*index));
                }
                doc.guides.remove(*index);
            }
            ClearGuides => doc.guides.clear(),
            SetText {
                layer,
                text,
                pixels,
            } => {
                let name: String = {
                    let first = text.spec.text.lines().next().unwrap_or("Text");
                    let short: String = first.chars().take(24).collect();
                    if short.trim().is_empty() {
                        "Text".into()
                    } else {
                        short
                    }
                };
                let mut canvas = Pixmap::new(doc.width, doc.height)?;
                canvas.draw_over(pixels, text.origin.0, text.origin.1, 1.0);
                match layer {
                    None => {
                        let id = doc.place_image(pixels, text.origin, name)?;
                        doc.layer_mut(id)?.text = Some(text.clone());
                    }
                    Some(id) => {
                        let l = doc.layer_mut(*id)?;
                        if l.locked {
                            return Err(DocError::Locked(*id));
                        }
                        if l.text.is_none() {
                            return Err(DocError::NotText(*id));
                        }
                        l.pixels = canvas;
                        l.name = name;
                        l.text = Some(text.clone());
                    }
                }
            }
            HealFrom {
                points,
                size,
                offset,
                seed: _,
            } => {
                let brush = Brush {
                    size: if size.is_finite() {
                        size.clamp(1.0, 500.0)
                    } else {
                        10.0
                    },
                    hardness: 0.8,
                    ..Brush::default()
                };
                let mut st = Stroke::new(doc.width, doc.height, brush, Rgba::BLACK, false);
                for &(x, y) in points {
                    st.add_point(x, y, 1.0);
                }
                let sel = coverage_table(doc);
                let cov: Vec<f32> = st
                    .coverage()
                    .iter()
                    .enumerate()
                    .map(|(i, c)| *c as f32 / 255.0 * sel.as_ref().map_or(1.0, |s| s[i]))
                    .collect();
                let off = (clamp_offset(offset.0), clamp_offset(offset.1));
                let layer = doc.active_layer_mut()?;
                layer.pixels = heal_with_offset(&layer.pixels, &cov, off);
            }
            Patch { dx, dy } => {
                let cov = coverage_table(doc).ok_or(DocError::EmptySelection)?;
                let layer = doc.active_layer_mut()?;
                layer.pixels = heal_with_offset(&layer.pixels, &cov, (*dx, *dy));
            }
            ContentAwareMove { dx, dy } => {
                let sel = doc.selection.clone().ok_or(DocError::EmptySelection)?;
                let (w, h) = (doc.width as i64, doc.height as i64);
                let hole: Vec<bool> = (0..h * w).map(|i| sel.get(i % w, i / w) >= 128).collect();
                if !hole.iter().any(|b| *b) {
                    return Err(DocError::EmptySelection);
                }
                let layer = doc.active_layer_mut()?;
                let original = layer.pixels.clone();
                let mut out = crate::inpaint::inpaint(&original, &hole, 4, 1)?;
                for y in 0..h {
                    for x in 0..w {
                        let c = sel.get(x, y);
                        if c == 0 {
                            continue;
                        }
                        let (tx, ty) = (x.saturating_add(*dx), y.saturating_add(*dy));
                        if tx < 0 || ty < 0 || tx >= w || ty >= h {
                            continue;
                        }
                        let t = c as f32 / 255.0;
                        let cur = out.get(tx, ty);
                        out.set(tx, ty, lerp_px(cur, original.get(x, y), t));
                    }
                }
                layer.pixels = out;
                let mut moved = crate::selection::Mask::new(doc.width, doc.height, 0)?;
                for y in 0..h {
                    for x in 0..w {
                        let c = sel.get(x, y);
                        let (tx, ty) = (x.saturating_add(*dx), y.saturating_add(*dy));
                        if c > 0 && tx >= 0 && ty >= 0 && tx < w && ty < h {
                            moved.set(tx, ty, c);
                        }
                    }
                }
                doc.selection = Some(moved);
            }
            Liquify { strokes, frozen } => {
                let cov = coverage_table(doc);
                let w = doc.width;
                let layer = doc.active_layer_mut()?;
                let mut warp =
                    crate::liquify::Warp::new(layer.pixels.width(), layer.pixels.height());
                warp.freeze(frozen);
                for s in strokes {
                    warp.stroke(s);
                }
                let warped = warp.apply(&layer.pixels);
                layer.pixels = match &cov {
                    None => warped,
                    Some(c) => layer
                        .pixels
                        .mixed_toward(&warped, |x, y| c[y as usize * w as usize + x as usize]),
                };
            }
            Resize { width, height } => {
                let (ow, oh) = (doc.width as f32, doc.height as f32);
                doc.resize(*width, *height)?;
                let (sx, sy) = (doc.width as f32 / ow, doc.height as f32 / oh);
                for g in &mut doc.guides {
                    g.position *= if g.vertical { sx } else { sy };
                }
            }
            ResizeCanvas {
                width,
                height,
                offset,
            } => {
                doc.resize_canvas(*width, *height, *offset)?;
                shift_guides(doc, *offset);
            }
            Crop { rect } => {
                let r = rect.intersect(&doc.bounds());
                doc.crop(*rect)?;
                shift_guides(doc, (-r.x, -r.y));
            }
            CropToSelection => {
                let r = doc
                    .selection
                    .as_ref()
                    .and_then(|m| m.bounds())
                    .map(|b| b.intersect(&doc.bounds()));
                doc.crop_to_selection()?;
                if let Some(r) = r {
                    shift_guides(doc, (-r.x, -r.y));
                }
            }
            Flip { horizontal } => {
                let (w, h) = (doc.width as f32, doc.height as f32);
                doc.flip(*horizontal);
                for g in &mut doc.guides {
                    if g.vertical == *horizontal {
                        g.position = if g.vertical { w } else { h } - g.position;
                    }
                }
            }
            Rotate { quarter_turns } => {
                for _ in 0..quarter_turns.rem_euclid(4) {
                    let h = doc.height as f32;
                    for g in &mut doc.guides {
                        // Clockwise: x becomes y, and y becomes (height - x).
                        if g.vertical {
                            g.vertical = false;
                        } else {
                            g.vertical = true;
                            g.position = h - g.position;
                        }
                    }
                    doc.rotate_quarter(1);
                }
            }
        }
        Ok(())
    }
}

/// Flattens the selection into a row-major coverage table, or `None` when
/// everything is editable (the common case, which then skips the lookup).
/// Moves every guide by the offset the picture just moved by, dropping any
/// that now lie outside it.
fn shift_guides(doc: &mut Document, offset: (i64, i64)) {
    let (w, h) = (doc.width as f32, doc.height as f32);
    for g in &mut doc.guides {
        g.position += if g.vertical { offset.0 } else { offset.1 } as f32;
    }
    doc.guides
        .retain(|g| g.position >= 0.0 && g.position <= if g.vertical { w } else { h });
}

/// Straight-alpha blend of two pixels, `t` of the way from `a` to `b`.
fn lerp_px(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let m = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * t).round() as u8;
    Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

/// Keeps a user-supplied offset sane: finite and within a few canvases.
fn clamp_offset(v: f32) -> i64 {
    if v.is_finite() {
        v.round().clamp(-200_000.0, 200_000.0) as i64
    } else {
        0
    }
}

/// Copies the texture found `off` away into the pixels `cov` covers, shifted
/// to the colour of what surrounds them: the source's mean is replaced by the
/// mean of the untouched ring around the area. That is the whole trick of
/// healing against cloning, which carries the source's tone along with it.
fn heal_with_offset(dest: &Pixmap, cov: &[f32], off: (i64, i64)) -> Pixmap {
    let (w, h) = (dest.width() as i64, dest.height() as i64);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1i64, -1i64);
    for (i, c) in cov.iter().enumerate() {
        if *c > 0.0 {
            let (x, y) = (i as i64 % w, i as i64 / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x1 < 0 {
        return dest.clone();
    }
    let mut src_sum = [0.0f64; 3];
    let mut src_n = 0.0f64;
    let mut ring_sum = [0.0f64; 3];
    let mut ring_n = 0.0f64;
    for y in (y0 - 6).max(0)..=(y1 + 6).min(h - 1) {
        for x in (x0 - 6).max(0)..=(x1 + 6).min(w - 1) {
            let c = cov[(y * w + x) as usize];
            if c >= 0.5 {
                let s = dest.get_clamped(x.saturating_add(off.0), y.saturating_add(off.1));
                src_sum[0] += s.r as f64;
                src_sum[1] += s.g as f64;
                src_sum[2] += s.b as f64;
                src_n += 1.0;
            } else if c == 0.0 {
                let d = dest.get(x, y);
                ring_sum[0] += d.r as f64;
                ring_sum[1] += d.g as f64;
                ring_sum[2] += d.b as f64;
                ring_n += 1.0;
            }
        }
    }
    // Nothing around it to match: copy the texture as it is.
    let delta: [f64; 3] = if src_n > 0.0 && ring_n > 0.0 {
        [
            ring_sum[0] / ring_n - src_sum[0] / src_n,
            ring_sum[1] / ring_n - src_sum[1] / src_n,
            ring_sum[2] / ring_n - src_sum[2] / src_n,
        ]
    } else {
        [0.0; 3]
    };
    let mut out = dest.clone();
    let shift = |v: u8, d: f64| (v as f64 + d).round().clamp(0.0, 255.0) as u8;
    for y in y0.max(0)..=y1.min(h - 1) {
        for x in x0.max(0)..=x1.min(w - 1) {
            let c = cov[(y * w + x) as usize];
            if c <= 0.0 {
                continue;
            }
            let s = dest.get_clamped(x.saturating_add(off.0), y.saturating_add(off.1));
            let healed = Rgba {
                r: shift(s.r, delta[0]),
                g: shift(s.g, delta[1]),
                b: shift(s.b, delta[2]),
                a: s.a,
            };
            out.set(x, y, lerp_px(dest.get(x, y), healed, c));
        }
    }
    out
}

fn coverage_table(doc: &Document) -> Option<Vec<f32>> {
    let sel = doc.selection.as_ref()?;
    let mut v = Vec::with_capacity(doc.width as usize * doc.height as usize);
    for y in 0..doc.height as i64 {
        for x in 0..doc.width as i64 {
            v.push(sel.get(x, y) as f32 / 255.0);
        }
    }
    Some(v)
}

/// A test a recorded action can branch on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "if", rename_all = "kebab-case")]
pub enum Condition {
    Landscape,
    Portrait,
    WiderThan { px: u32 },
    TallerThan { px: u32 },
    LayerExists { name: String },
    HasSelection,
    Not { condition: Box<Condition> },
}

impl Condition {
    pub fn holds(&self, doc: &Document) -> bool {
        match self {
            Condition::Landscape => doc.width > doc.height,
            Condition::Portrait => doc.height > doc.width,
            Condition::WiderThan { px } => doc.width > *px,
            Condition::TallerThan { px } => doc.height > *px,
            Condition::LayerExists { name } => doc.layers.iter().any(|l| &l.name == name),
            Condition::HasSelection => doc.selection.is_some(),
            Condition::Not { condition } => !condition.holds(doc),
        }
    }
}

#[cfg(test)]
mod tests {
    fn text_px(color: Rgba) -> Pixmap {
        Pixmap::filled(6, 4, color).unwrap()
    }

    fn text_layer(txt: &str) -> crate::text::TextLayer {
        crate::text::TextLayer {
            spec: crate::text::TextSpec {
                text: txt.into(),
                ..Default::default()
            },
            font: "Test Sans".into(),
            anchor: (3.0, 5.0),
            origin: (3, 5),
        }
    }

    #[test]
    fn set_text_makes_a_text_layer_that_remembers_what_it_says() {
        let mut d = Document::new(30, 20, Some(Rgba::WHITE)).unwrap();
        Command::SetText {
            layer: None,
            text: text_layer("Hello"),
            pixels: text_px(Rgba::BLACK),
        }
        .apply(&mut d)
        .unwrap();
        let l = d.active_layer().unwrap();
        assert_eq!(l.text.as_ref().unwrap().spec.text, "Hello");
        assert_eq!(l.name, "Hello");
        assert_eq!(l.pixels.get(3, 5), Rgba::BLACK, "drawn at the origin");
        assert_eq!(l.pixels.get(0, 0).a, 0);
    }

    #[test]
    fn editing_a_text_layer_replaces_its_pixels_and_keeps_its_identity() {
        let mut d = Document::new(30, 20, Some(Rgba::WHITE)).unwrap();
        Command::SetText {
            layer: None,
            text: text_layer("One"),
            pixels: text_px(Rgba::BLACK),
        }
        .apply(&mut d)
        .unwrap();
        let id = d.active;
        let mut moved = text_layer("Two");
        moved.origin = (15, 10);
        Command::SetText {
            layer: Some(id),
            text: moved,
            pixels: text_px(Rgba::rgb(9, 9, 200)),
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.layers.len(), 2, "no new layer");
        let l = d.layer(id).unwrap();
        assert_eq!(l.text.as_ref().unwrap().spec.text, "Two");
        assert_eq!(l.pixels.get(3, 5).a, 0, "the old text is gone");
        assert_eq!(l.pixels.get(15, 10), Rgba::rgb(9, 9, 200));
    }

    #[test]
    fn a_locked_text_layer_refuses_edits() {
        let mut d = Document::new(30, 20, Some(Rgba::WHITE)).unwrap();
        Command::SetText {
            layer: None,
            text: text_layer("x"),
            pixels: text_px(Rgba::BLACK),
        }
        .apply(&mut d)
        .unwrap();
        let id = d.active;
        Command::SetLayerLocked {
            layer: Some(id),
            locked: true,
        }
        .apply(&mut d)
        .unwrap();
        let r = Command::SetText {
            layer: Some(id),
            text: text_layer("y"),
            pixels: text_px(Rgba::BLACK),
        }
        .apply(&mut d);
        assert!(matches!(r, Err(DocError::Locked(_))));
    }

    #[test]
    fn set_text_refuses_to_overwrite_a_layer_that_is_not_text() {
        let mut d = Document::new(30, 20, Some(Rgba::WHITE)).unwrap();
        let id = d.active;
        let before = d.clone();
        let r = Command::SetText {
            layer: Some(id),
            text: text_layer("Hi"),
            pixels: text_px(Rgba::BLACK),
        }
        .apply(&mut d);
        assert!(matches!(r, Err(DocError::NotText(_))));
        assert_eq!(d, before, "the background must be left alone");
    }

    #[test]
    fn guides_follow_the_picture_through_geometry_changes() {
        let mk = || {
            let mut d = Document::new(100, 50, Some(Rgba::WHITE)).unwrap();
            Command::AddGuide {
                vertical: true,
                position: 20.0,
            }
            .apply(&mut d)
            .unwrap();
            Command::AddGuide {
                vertical: false,
                position: 10.0,
            }
            .apply(&mut d)
            .unwrap();
            d
        };
        let mut d = mk();
        Command::Flip { horizontal: true }.apply(&mut d).unwrap();
        assert_eq!(d.guides[0].position, 80.0, "mirrored across the width");
        assert_eq!(
            d.guides[1].position, 10.0,
            "a horizontal guide does not move"
        );

        let mut d = mk();
        Command::Flip { horizontal: false }.apply(&mut d).unwrap();
        assert_eq!(d.guides[1].position, 40.0);

        let mut d = mk();
        Command::Resize {
            width: 200,
            height: 100,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!((d.guides[0].position, d.guides[1].position), (40.0, 20.0));

        let mut d = mk();
        Command::Crop {
            rect: Rect::new(5, 4, 60, 40),
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!((d.guides[0].position, d.guides[1].position), (15.0, 6.0));

        let mut d = mk();
        Command::Rotate { quarter_turns: 1 }.apply(&mut d).unwrap();
        // Clockwise: the vertical guide at x=20 becomes a horizontal one at y=20,
        // and the horizontal guide at y=10 becomes a vertical one at x=50-10.
        let v: Vec<_> = d.guides.iter().map(|g| (g.vertical, g.position)).collect();
        assert!(v.contains(&(false, 20.0)), "{v:?}");
        assert!(v.contains(&(true, 40.0)), "{v:?}");
    }

    #[test]
    fn guides_can_be_added_moved_removed_and_cleared() {
        let mut d = Document::new(100, 80, Some(Rgba::WHITE)).unwrap();
        Command::AddGuide {
            vertical: true,
            position: 30.0,
        }
        .apply(&mut d)
        .unwrap();
        Command::AddGuide {
            vertical: false,
            position: 10.5,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.guides.len(), 2);
        Command::MoveGuide {
            index: 0,
            position: 45.0,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.guides[0].position, 45.0);
        Command::RemoveGuide { index: 1 }.apply(&mut d).unwrap();
        assert_eq!(d.guides.len(), 1);
        assert!(Command::RemoveGuide { index: 5 }.apply(&mut d).is_err());
        assert!(Command::MoveGuide {
            index: 5,
            position: 1.0
        }
        .apply(&mut d)
        .is_err());
        Command::ClearGuides.apply(&mut d).unwrap();
        assert!(d.guides.is_empty());
    }

    #[test]
    fn a_nonfinite_guide_position_is_refused() {
        let mut d = Document::new(10, 10, Some(Rgba::WHITE)).unwrap();
        assert!(Command::AddGuide {
            vertical: true,
            position: f32::NAN
        }
        .apply(&mut d)
        .is_err());
        assert!(d.guides.is_empty());
    }

    #[test]
    fn snapping_picks_the_nearest_guide_within_tolerance() {
        let mut d = Document::new(100, 80, Some(Rgba::WHITE)).unwrap();
        Command::AddGuide {
            vertical: true,
            position: 30.0,
        }
        .apply(&mut d)
        .unwrap();
        Command::AddGuide {
            vertical: true,
            position: 34.0,
        }
        .apply(&mut d)
        .unwrap();
        Command::AddGuide {
            vertical: false,
            position: 50.0,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.snap_point((33.0, 49.0), 2.5), (34.0, 50.0));
        // Out of range on x, within range on y.
        assert_eq!(d.snap_point((20.0, 51.0), 2.5), (20.0, 50.0));
        assert_eq!(d.snap_point((20.0, 70.0), 2.5), (20.0, 70.0));
    }

    #[test]
    fn content_aware_scale_shrinks_every_layer_and_keeps_the_subject() {
        let mut d = Document::new(60, 30, Some(Rgba::WHITE)).unwrap();
        Command::AddLayer {
            name: Some("Subject".into()),
        }
        .apply(&mut d)
        .unwrap();
        for y in 10..20 {
            for x in 25..35 {
                d.active_layer_mut().unwrap().pixels.set(x, y, Rgba::BLACK);
            }
        }
        Command::ContentAwareScale {
            width: 44,
            height: 30,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!((d.width, d.height), (44, 30));
        for l in &d.layers {
            assert_eq!(
                (l.pixels.width(), l.pixels.height()),
                (44, 30),
                "{}",
                l.name
            );
        }
        let black = d
            .composite()
            .unwrap()
            .data()
            .chunks_exact(4)
            .filter(|c| c[0] < 64)
            .count();
        assert_eq!(black, 100);
    }

    #[test]
    fn content_aware_scale_refuses_to_enlarge() {
        let mut d = Document::new(20, 20, Some(Rgba::WHITE)).unwrap();
        assert!(matches!(
            Command::ContentAwareScale {
                width: 30,
                height: 20
            }
            .apply(&mut d),
            Err(DocError::Seam(_))
        ));
        assert_eq!((d.width, d.height), (20, 20));
    }

    fn stripe_doc(w: u32, h: u32) -> Document {
        let mut d = Document::new(w, h, Some(Rgba::WHITE)).unwrap();
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let c = match (x / 4) % 3 {
                    0 => Rgba::rgb(220, 30, 30),
                    1 => Rgba::rgb(30, 200, 60),
                    _ => Rgba::rgb(30, 60, 220),
                };
                d.layers[0].pixels.set(x, y, c);
            }
        }
        d
    }

    #[test]
    fn history_brush_restores_only_under_the_stroke() {
        let mut d = Document::new(40, 20, Some(Rgba::WHITE)).unwrap();
        let source = d.layers[0].pixels.clone();
        Command::Fill { color: Rgba::BLACK }.apply(&mut d).unwrap();
        let brush = Brush {
            size: 6.0,
            hardness: 1.0,
            ..Brush::default()
        };
        Command::HistoryBrush {
            points: vec![(10.0, 10.0, 1.0), (20.0, 10.0, 1.0)],
            brush,
            source: source.clone(),
            seed: 1,
        }
        .apply(&mut d)
        .unwrap();
        let px = &d.layers[0].pixels;
        assert_eq!(
            px.get(15, 10),
            Rgba::WHITE,
            "under the stroke it is restored"
        );
        assert_eq!(px.get(35, 10), Rgba::BLACK, "away from it nothing changes");
        assert_eq!(px.get(15, 18), Rgba::BLACK);
    }

    #[test]
    fn history_brush_refuses_a_source_of_another_size() {
        let mut d = Document::new(40, 20, Some(Rgba::WHITE)).unwrap();
        let wrong = Pixmap::filled(10, 10, Rgba::BLACK).unwrap();
        let r = Command::HistoryBrush {
            points: vec![(5.0, 5.0, 1.0)],
            brush: Brush::default(),
            source: wrong,
            seed: 0,
        }
        .apply(&mut d);
        assert!(matches!(r, Err(DocError::SourceMismatch)));
    }

    #[test]
    fn content_aware_fill_fills_the_selection_from_its_surroundings() {
        let mut d = stripe_doc(72, 48);
        let want = d.layers[0].pixels.clone();
        for y in 14..34 {
            for x in 28..44 {
                d.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        Command::SelectRect {
            rect: Rect::new(28, 14, 16, 20),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::ContentAwareFill.apply(&mut d).unwrap();
        assert_eq!(d.layers[0].pixels, want);
    }

    #[test]
    fn content_aware_fill_needs_a_selection() {
        let mut d = stripe_doc(16, 16);
        assert!(matches!(
            Command::ContentAwareFill.apply(&mut d),
            Err(DocError::EmptySelection)
        ));
    }

    #[test]
    fn spot_heal_removes_a_blemish_from_a_pattern() {
        let mut d = stripe_doc(72, 48);
        let want = d.layers[0].pixels.clone();
        for y in 20..23 {
            for x in 30..33 {
                d.layers[0].pixels.set(x, y, Rgba::BLACK);
            }
        }
        Command::SpotHeal {
            points: vec![(31.0, 21.0)],
            size: 10.0,
            seed: 1,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.layers[0].pixels, want);
    }

    #[test]
    fn spot_heal_ignores_a_stroke_that_misses_the_canvas() {
        let mut d = stripe_doc(16, 16);
        let before = d.layers[0].pixels.clone();
        Command::SpotHeal {
            points: vec![(-500.0, -500.0)],
            size: 10.0,
            seed: 1,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.layers[0].pixels, before);
    }

    #[test]
    fn liquify_changes_only_the_selected_part_of_the_active_layer() {
        use crate::liquify::{Mode, Stroke as Lq};
        let mut d = Document::new(40, 40, Some(Rgba::WHITE)).unwrap();
        for y in 0..40 {
            for x in 0..40 {
                if (x / 4) % 2 == 0 {
                    d.layers[0].pixels.set(x, y, Rgba::BLACK);
                }
            }
        }
        let before = d.layers[0].pixels.clone();
        let strokes = vec![Lq::push(&[(8.0, 20.0), (32.0, 20.0)], 10.0, 1.0)];
        Command::SelectRect {
            rect: Rect::new(0, 0, 40, 10),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::Liquify {
            strokes: strokes.clone(),
            frozen: Vec::new(),
        }
        .apply(&mut d)
        .unwrap();
        // The stroke ran through y=20, outside the selection: nothing moves.
        assert_eq!(d.layers[0].pixels, before);
        Command::Deselect.apply(&mut d).unwrap();
        Command::Liquify {
            strokes,
            frozen: Vec::new(),
        }
        .apply(&mut d)
        .unwrap();
        assert_ne!(d.layers[0].pixels, before);
        let _ = Mode::Push;
    }

    #[test]
    fn liquify_is_replayable_json() {
        let json = r#"{"op":"liquify","strokes":[{"mode":"bloat","points":[[5.0,5.0]],"radius":8.0,"strength":0.5,"steps":3}]}"#;
        let c: Command = serde_json::from_str(json).unwrap();
        let mut d = Document::new(16, 16, Some(Rgba::WHITE)).unwrap();
        c.apply(&mut d).unwrap();
        assert_eq!(c.label(), "Liquify");
    }

    #[test]
    fn set_path_replaces_geometry_and_rejects_a_bad_index() {
        use crate::path::{Anchor, Path, SubPath};
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        let mut p = Path::new("a");
        p.subpaths
            .push(SubPath::new(vec![Anchor::corner(1.0, 1.0)], false));
        Command::AddPath { path: p.clone() }.apply(&mut d).unwrap();
        p.subpaths[0].anchors[0] = Anchor::corner(4.0, 4.0);
        Command::SetPath { index: 0, path: p }
            .apply(&mut d)
            .unwrap();
        assert_eq!(d.paths[0].subpaths[0].anchors[0].point, (4.0, 4.0));
        let err = Command::SetPath {
            index: 3,
            path: Path::new("x"),
        }
        .apply(&mut d);
        assert!(matches!(err, Err(DocError::NoSuchPath(3))));
    }

    use super::*;

    fn doc() -> Document {
        Document::new(16, 16, Some(Rgba::WHITE)).unwrap()
    }

    #[test]
    fn commands_round_trip_through_json() {
        let cmds = vec![
            Command::AddLayer {
                name: Some("Sky".into()),
            },
            Command::Fill {
                color: Rgba::new(1, 2, 3, 4),
            },
            Command::Adjust {
                adjustment: Adjustment::Levels {
                    black: 5,
                    white: 250,
                    gamma: 1.2,
                },
            },
            Command::ApplyFilter {
                filter: Filter::GaussianBlur { radius: 3.5 },
            },
            Command::SelectRect {
                rect: Rect::new(1, 2, 3, 4),
                mode: SelectionOp::Add,
            },
            Command::Rotate { quarter_turns: 3 },
            Command::Paint {
                points: vec![(1.0, 2.0, 1.0)],
                brush: Brush::default(),
                color: Rgba::BLACK,
                mode: StrokeMode::Paint,
                clone_offset: (0, 0),
                tone_range: ToneRange::Midtones,
                seed: 0,
            },
        ];
        for c in cmds {
            let json = serde_json::to_string(&c).unwrap();
            let back: Command = serde_json::from_str(&json).unwrap();
            assert_eq!(c, back, "{json}");
            assert!(!c.label().is_empty());
        }
    }

    #[test]
    fn a_command_from_plain_json_runs() {
        let mut d = doc();
        let c: Command =
            serde_json::from_str(r#"{"op":"adjust","adjustment":{"kind":"invert"}}"#).unwrap();
        c.apply(&mut d).unwrap();
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::BLACK);
    }

    #[test]
    fn layer_commands_default_to_the_active_layer() {
        let mut d = doc();
        Command::AddLayer {
            name: Some("Top".into()),
        }
        .apply(&mut d)
        .unwrap();
        Command::SetLayerOpacity {
            layer: None,
            opacity: 0.25,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.active_layer().unwrap().opacity, 0.25);
        assert_eq!(d.layers[0].opacity, 1.0, "the other layer is untouched");
    }

    #[test]
    fn opacity_is_clamped_rather_than_trusted() {
        let mut d = doc();
        Command::SetLayerOpacity {
            layer: None,
            opacity: 9.0,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.active_layer().unwrap().opacity, 1.0);
        Command::SetLayerOpacity {
            layer: None,
            opacity: -4.0,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.active_layer().unwrap().opacity, 0.0);
    }

    #[test]
    fn selecting_a_missing_layer_fails_without_corrupting_state() {
        let mut d = doc();
        let before = d.active;
        let err = Command::SelectLayer {
            layer: LayerId(999),
        }
        .apply(&mut d)
        .unwrap_err();
        assert_eq!(err, DocError::NoSuchLayer(LayerId(999)));
        assert_eq!(d.active, before);
    }

    #[test]
    fn edits_to_a_locked_layer_are_refused() {
        let mut d = doc();
        Command::SetLayerLocked {
            layer: None,
            locked: true,
        }
        .apply(&mut d)
        .unwrap();
        for c in [
            Command::Fill { color: Rgba::BLACK },
            Command::Clear,
            Command::Adjust {
                adjustment: Adjustment::Invert,
            },
            Command::ApplyFilter {
                filter: Filter::Emboss,
            },
        ] {
            assert!(
                matches!(c.apply(&mut d), Err(DocError::Locked(_))),
                "{} was allowed",
                c.label()
            );
        }
        assert_eq!(d.composite().unwrap().get(0, 0), Rgba::WHITE);
    }

    #[test]
    fn adjustments_honour_the_selection() {
        let mut d = doc();
        Command::SelectRect {
            rect: Rect::new(0, 0, 8, 16),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::Adjust {
            adjustment: Adjustment::Invert,
        }
        .apply(&mut d)
        .unwrap();
        let flat = d.composite().unwrap();
        assert_eq!(flat.get(0, 0), Rgba::BLACK);
        assert_eq!(flat.get(12, 0), Rgba::WHITE);
    }

    #[test]
    fn filters_honour_the_selection() {
        let mut d = doc();
        Command::Fill {
            color: Rgba::rgb(200, 200, 200),
        }
        .apply(&mut d)
        .unwrap();
        Command::SelectRect {
            rect: Rect::new(0, 0, 8, 16),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::ApplyFilter {
            filter: Filter::Vignette { amount: 100.0 },
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.composite().unwrap().get(12, 0), Rgba::rgb(200, 200, 200));
    }

    #[test]
    fn feather_and_expand_need_a_selection() {
        let mut d = doc();
        assert_eq!(
            Command::FeatherSelection { radius: 2 }.apply(&mut d),
            Err(DocError::EmptySelection)
        );
        assert_eq!(
            Command::ExpandSelection { amount: 2 }.apply(&mut d),
            Err(DocError::EmptySelection)
        );
    }

    #[test]
    fn a_paint_command_reproduces_an_interactive_stroke() {
        let mut a = doc();
        Command::Paint {
            points: vec![(2.0, 8.0, 1.0), (14.0, 8.0, 1.0)],
            brush: Brush {
                size: 4.0,
                ..Brush::default()
            },
            color: Rgba::BLACK,
            mode: StrokeMode::Paint,
            clone_offset: (0, 0),
            tone_range: ToneRange::default(),
            seed: 0,
        }
        .apply(&mut a)
        .unwrap();

        let mut b = doc();
        let mut s = Stroke::new(
            16,
            16,
            Brush {
                size: 4.0,
                ..Brush::default()
            },
            Rgba::BLACK,
            false,
        );
        s.add_point(2.0, 8.0, 1.0);
        s.add_point(14.0, 8.0, 1.0);
        s.commit(&mut b).unwrap();

        assert_eq!(a.composite().unwrap(), b.composite().unwrap());
    }

    #[test]
    fn the_transform_command_matches_the_document_method() {
        let t = Transform {
            pivot: (8.0, 8.0),
            rotation: 25.0,
            ..Default::default()
        };
        let mut a = doc();
        Command::TransformLayer { transform: t }
            .apply(&mut a)
            .unwrap();
        let mut b = doc();
        b.transform_active(&t).unwrap();
        assert_eq!(a.composite().unwrap(), b.composite().unwrap());
    }

    #[test]
    fn a_layer_style_command_is_non_destructive() {
        use crate::style::DropShadow;
        let mut d = doc();
        let before = d.active_layer().unwrap().pixels.clone();
        let style = LayerStyle {
            drop_shadow: Some(DropShadow::default()),
            ..Default::default()
        };
        Command::SetLayerStyle { layer: None, style }
            .apply(&mut d)
            .unwrap();
        assert_eq!(d.active_layer().unwrap().pixels, before);
        assert!(!d.active_layer().unwrap().style.is_empty());
    }

    #[test]
    fn place_image_adds_a_named_layer() {
        let mut d = doc();
        let patch = Pixmap::filled(4, 4, Rgba::BLACK).unwrap();
        let before = d.layers.len();
        Command::PlaceImage {
            pixels: patch,
            at: (2, 2),
            name: "Type".into(),
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(d.layers.len(), before + 1);
        assert_eq!(d.active_layer().unwrap().name, "Type");
    }

    #[test]
    fn the_move_command_matches_the_document_method() {
        let mut a = doc();
        Command::MoveLayer { dx: 2, dy: 3 }.apply(&mut a).unwrap();
        let mut b = doc();
        b.translate_active(2, 3).unwrap();
        assert_eq!(a.composite().unwrap(), b.composite().unwrap());
    }

    #[test]
    fn a_paint_command_carries_its_mode_into_the_label() {
        let c = Command::Paint {
            points: vec![],
            brush: Brush::default(),
            color: Rgba::BLACK,
            mode: StrokeMode::Dodge,
            clone_offset: (0, 0),
            tone_range: ToneRange::Highlights,
            seed: 0,
        };
        assert_eq!(c.label(), "Dodge");
    }

    #[test]
    fn a_paint_command_without_a_mode_defaults_to_the_brush() {
        // Keeps short hand-written control-channel scripts working.
        let json = r#"{"op":"paint","points":[[2.0,2.0,1.0]],
            "brush":{"size":8.0,"hardness":1.0,"opacity":1.0,"flow":1.0,"spacing":0.1},
            "color":{"r":0,"g":0,"b":0,"a":255}}"#;
        let c: Command = serde_json::from_str(json).unwrap();
        assert_eq!(c.label(), "Brush");
        let mut d = doc();
        c.apply(&mut d).unwrap();
        assert!(d.composite().unwrap().get(2, 2).r < 100);
    }

    #[test]
    fn only_structural_commands_are_undoable() {
        assert!(!Command::SelectLayer { layer: LayerId(1) }.is_undoable());
        assert!(Command::Fill { color: Rgba::BLACK }.is_undoable());
    }

    #[test]
    fn a_full_session_of_commands_runs_clean() {
        let mut d = doc();
        let script = vec![
            Command::AddLayer {
                name: Some("Paint".into()),
            },
            Command::SelectEllipse {
                rect: Rect::new(2, 2, 12, 12),
                mode: SelectionOp::Replace,
            },
            Command::Fill {
                color: Rgba::rgb(220, 40, 10),
            },
            Command::FeatherSelection { radius: 1 },
            Command::Deselect,
            Command::ApplyFilter {
                filter: Filter::GaussianBlur { radius: 1.5 },
            },
            Command::Adjust {
                adjustment: Adjustment::BrightnessContrast {
                    brightness: 10.0,
                    contrast: 5.0,
                },
            },
            Command::SetLayerBlend {
                layer: None,
                blend: BlendMode::Multiply,
            },
            Command::SetLayerOpacity {
                layer: None,
                opacity: 0.8,
            },
            Command::MergeDown { layer: None },
            Command::Rotate { quarter_turns: 1 },
            Command::Flip { horizontal: true },
            Command::Crop {
                rect: Rect::new(2, 2, 10, 10),
            },
            Command::Flatten,
        ];
        for c in script {
            c.apply(&mut d)
                .unwrap_or_else(|e| panic!("{} failed: {e}", c.label()));
        }
        assert_eq!((d.width, d.height), (10, 10));
        assert_eq!(d.layers.len(), 1);
    }

    /// A doc whose left half is a bright stripe texture and right half a dark
    /// one, so healing has texture to copy and a tone to match.
    fn striped() -> Document {
        let mut d = Document::new(60, 20, Some(Rgba::WHITE)).unwrap();
        for y in 0..20 {
            for x in 0..60 {
                let tex = if (x / 2) % 2 == 0 { 0 } else { 30 };
                let base = if x < 30 { 170 } else { 100 };
                let v = base + tex;
                d.layers[0].pixels.set(x, y, Rgba::rgb(v, v, v));
            }
        }
        d
    }

    #[test]
    fn healing_from_a_source_point_brings_texture_but_keeps_the_local_tone() {
        let mut d = striped();
        Command::HealFrom {
            points: vec![(45.0, 10.0)],
            size: 12.0,
            offset: (-30.0, 0.0),
            seed: 0,
        }
        .apply(&mut d)
        .unwrap();
        let p = |x| d.layers[0].pixels.get(x, 10).r as i32;
        // Neighbouring stripes still differ (the texture came across)...
        assert!((p(44) - p(46)).abs() >= 20, "{} vs {}", p(44), p(46));
        // ...but the tone is the dark side's, not the bright source's.
        for x in 43..48 {
            assert!(p(x) < 150, "x={x} is {} - tone was not matched", p(x));
        }
        assert_eq!(
            d.layers[0].pixels.get(10, 10).r,
            200,
            "far from the brush: untouched"
        );
    }

    #[test]
    fn a_patch_fills_the_selection_from_an_offset_and_needs_a_selection() {
        let mut d = striped();
        assert!(Command::Patch { dx: -30, dy: 0 }.apply(&mut d).is_err());
        Command::SelectRect {
            rect: Rect::new(40, 4, 10, 10),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::Patch { dx: -30, dy: 0 }.apply(&mut d).unwrap();
        let p = |x, y| d.layers[0].pixels.get(x, y).r as i32;
        assert!((p(42, 8) - p(44, 8)).abs() >= 20, "texture copied in");
        assert!(p(45, 8) < 150, "tone matched to the right-hand side");
        assert_eq!(
            p(55, 8),
            if (55 / 2) % 2 == 0 { 100 } else { 130 },
            "outside untouched"
        );
    }

    #[test]
    fn content_aware_move_carries_the_selection_and_heals_where_it_was() {
        let mut d = Document::new(48, 48, Some(Rgba::rgb(40, 160, 60))).unwrap();
        for y in 5..11 {
            for x in 5..11 {
                d.layers[0].pixels.set(x, y, Rgba::rgb(220, 20, 20));
            }
        }
        Command::SelectRect {
            rect: Rect::new(4, 4, 8, 8),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::ContentAwareMove { dx: 24, dy: 20 }
            .apply(&mut d)
            .unwrap();
        let px = |x, y| d.layers[0].pixels.get(x, y);
        assert_eq!(px(30, 28), Rgba::rgb(220, 20, 20), "the red square arrived");
        let old = px(7, 7);
        assert!(
            old.g > 120 && old.r < 100,
            "the hole was filled with green, got {old:?}"
        );
        let b = d.selection.as_ref().unwrap().bounds().unwrap();
        assert_eq!((b.x, b.y), (28, 24), "the selection travelled with it");
    }

    fn three_layer_doc() -> Document {
        // Bottom: red. Middle: a blue patch. Top: a hidden green layer.
        let mut d = Document::new(8, 8, Some(Rgba::rgb(200, 0, 0))).unwrap();
        Command::AddLayer {
            name: Some("Blue".into()),
        }
        .apply(&mut d)
        .unwrap();
        d.active_layer_mut()
            .unwrap()
            .pixels
            .set(2, 2, Rgba::rgb(0, 0, 200));
        Command::AddLayer {
            name: Some("Green".into()),
        }
        .apply(&mut d)
        .unwrap();
        d.active_layer_mut()
            .unwrap()
            .pixels
            .set(5, 5, Rgba::rgb(0, 200, 0));
        let green = d.active;
        Command::SetLayerVisible {
            layer: Some(green),
            visible: false,
        }
        .apply(&mut d)
        .unwrap();
        d
    }

    #[test]
    fn stamp_visible_adds_a_layer_of_what_you_see_and_keeps_the_rest() {
        let mut d = three_layer_doc();
        Command::StampVisible.apply(&mut d).unwrap();
        assert_eq!(d.layers.len(), 4);
        let top = d.layers.last().unwrap();
        assert_eq!(top.pixels.get(2, 2), Rgba::rgb(0, 0, 200));
        assert_eq!(top.pixels.get(0, 0), Rgba::rgb(200, 0, 0));
        assert_eq!(
            top.pixels.get(5, 5),
            Rgba::rgb(200, 0, 0),
            "hidden layers are not stamped"
        );
    }

    #[test]
    fn merge_visible_joins_the_visible_layers_and_leaves_hidden_ones() {
        let mut d = three_layer_doc();
        Command::MergeVisible.apply(&mut d).unwrap();
        assert_eq!(d.layers.len(), 2, "one merged layer plus the hidden one");
        let merged = d.layers.iter().find(|l| l.visible).unwrap();
        assert_eq!(merged.pixels.get(2, 2), Rgba::rgb(0, 0, 200));
        assert_eq!(merged.pixels.get(0, 0), Rgba::rgb(200, 0, 0));
        assert!(
            d.layers.iter().any(|l| !l.visible),
            "the hidden layer survived"
        );
    }

    #[test]
    fn merge_visible_needs_two_visible_layers() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        assert!(Command::MergeVisible.apply(&mut d).is_err());
    }

    #[test]
    fn delete_hidden_layers_removes_only_the_hidden_ones() {
        let mut d = three_layer_doc();
        Command::DeleteHiddenLayers.apply(&mut d).unwrap();
        assert_eq!(d.layers.len(), 2);
        assert!(d.layers.iter().all(|l| l.visible));
        // Nothing hidden now, so a second go has nothing to do.
        assert!(Command::DeleteHiddenLayers.apply(&mut d).is_err());
    }

    #[test]
    fn layer_via_copy_lifts_the_selection_onto_a_new_layer() {
        let mut d = Document::new(8, 8, Some(Rgba::rgb(10, 200, 10))).unwrap();
        Command::SelectRect {
            rect: Rect::new(2, 2, 3, 3),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::LayerViaSelection { cut: false }
            .apply(&mut d)
            .unwrap();
        assert_eq!(d.layers.len(), 2);
        let top = d.layers.last().unwrap();
        assert_eq!(top.pixels.get(3, 3), Rgba::rgb(10, 200, 10));
        assert_eq!(top.pixels.get(0, 0).a, 0, "outside the selection is empty");
        assert_eq!(
            d.layers[0].pixels.get(3, 3),
            Rgba::rgb(10, 200, 10),
            "a copy leaves the original"
        );
        assert_eq!(d.active, top.id, "the new layer is the active one");
    }

    #[test]
    fn layer_via_cut_takes_the_pixels_out_of_the_original() {
        let mut d = Document::new(8, 8, Some(Rgba::rgb(10, 200, 10))).unwrap();
        Command::SelectRect {
            rect: Rect::new(2, 2, 3, 3),
            mode: SelectionOp::Replace,
        }
        .apply(&mut d)
        .unwrap();
        Command::LayerViaSelection { cut: true }
            .apply(&mut d)
            .unwrap();
        assert_eq!(d.layers[0].pixels.get(3, 3).a, 0, "the hole");
        assert_eq!(d.layers[0].pixels.get(0, 0).a, 255);
        assert_eq!(d.layers.last().unwrap().pixels.get(3, 3).a, 255);
    }

    #[test]
    fn layer_via_selection_needs_a_selection() {
        let mut d = Document::new(8, 8, Some(Rgba::WHITE)).unwrap();
        assert!(Command::LayerViaSelection { cut: false }
            .apply(&mut d)
            .is_err());
        assert_eq!(d.layers.len(), 1);
    }

    #[test]
    fn frozen_pixels_do_not_liquify() {
        let mut d = Document::new(40, 20, Some(Rgba::WHITE)).unwrap();
        for y in 0..20 {
            d.layers[0].pixels.set(20, y, Rgba::BLACK);
        }
        let mut frozen = vec![0u8; 40 * 20];
        for y in 0..20 {
            for x in 14..26 {
                frozen[y * 40 + x] = 255;
            }
        }
        Command::Liquify {
            strokes: vec![crate::liquify::Stroke::push(
                &[(8.0, 10.0), (32.0, 10.0)],
                12.0,
                1.0,
            )],
            frozen,
        }
        .apply(&mut d)
        .unwrap();
        assert_eq!(
            d.layers[0].pixels.get(20, 10),
            Rgba::BLACK,
            "the frozen line stayed put"
        );
    }
}
