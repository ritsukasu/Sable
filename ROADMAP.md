# Roadmap

What Sable has, and what it does not yet. This is a list of intent, not dates.

## In the app today

Raster layers, nested groups, adjustment layers, vector shape layers, smart
objects, per-layer masks, clipping, 27 blend modes, 41 tools, 18 adjustments,
16 filters, four layer styles, a pen tool with saved paths you can reshape with Direct Selection, a brush engine with
tip shape and per-dab variation, type with system fonts, selections with
feathering, channel views, snapshot undo, the `.sable` project format,
PSD import and export, PNG/JPEG/BMP/GIF/TIFF/WebP, and a headless CLI driven
by the same commands as the window.

Since 0.5: Liquify, the History Brush, the Spot Healing Brush, Content-Aware
Fill and Scale, rulers and guides with snapping, and live editable text.

Since 0.6: the Healing Brush with a sampled source, Patch, Content-Aware Move,
the Liquify Freeze Mask, Layer via Copy/Cut, Merge and Stamp Visible, 750
bundled font families with search, and a new logo.

Since 0.7: Magnetic Lasso, Perspective Crop, Warp, Puppet Warp, Perspective
Warp, Match Color, Color Range and Refine Edge, the Red Eye, Magic Eraser,
Background Eraser, Pattern Stamp, Mixer Brush and Art History tools, Blur
Gallery and Filter Gallery, a gradient editor with custom stops, smart
filters, vector masks, layer comps, artboards and slices, actions and batch
processing, and tabbed documents.

## Next

- **Artboards.** Artboards and slices are named regions of one canvas, not
  independent canvases. You can rename, move and resize them (Export panel >
  Edit, then drag the handles), but each still lives inside the picture.
- **Actions.** Recorded steps follow the active layer or find another layer by
  name, `{file}`, `{width}` and `{height}` fill in from the file being
  processed, and a `when` step can branch on orientation, size, a layer's
  name or a selection. Branches are written in the JSON for now; the Actions
  window cannot build them by clicking.
- **Not built.** Neural Filters, AI selection and face-aware Liquify need
  trained models Sable does not ship. Camera Raw (raw photo decoding), 3D, a
  video timeline, 16-bit and CMYK editing and colour management are not
  there: every layer is 8-bit RGBA.
- **Windows.** The code is built and tested on Linux here. The Windows build
  and installer are exercised by the GitHub Actions workflows, so the first
  green run on GitHub is the real check.
- **Adding points to a saved path.** Direct Selection moves and deletes
  anchors and reshapes handles; inserting a point on a segment is not there yet.
- **Custom brush tips.** The engine takes a shape; it cannot yet take a
  bitmap stamp.
- **Richer retouching.** Liquify is a brush tool with a live preview, not Photoshop's
  full-screen workspace: there is no face-aware warping (that needs a
  face-detection model Sable does not ship) and no mesh view. The Freeze
  Mask is a brush, not a saved channel. Patch and Content-Aware Move move
  by whole pixels and have no Structure or Adaptation settings.
  Content-Aware Scale cannot protect an area or enlarge.
- **Per-run text styling.** Live text takes one font, size and colour for the
  whole layer; mixing styles inside a line is not there yet.
- **PSD text and effects.** Both come in as pixels today.

## Later

- A dockable, rearrangeable panel layout.
- 16-bit-per-channel documents.
- Colour management, and CMYK.

## Not planned

Linux and macOS builds. Sable targets Windows; the engine crates have no
platform code, so a port would be a packaging job.


Neural and AI features (Neural Filters, Select Subject, Object Selection,
generative fill), face-aware Liquify, Camera Raw, 3D, and timeline animation:
they need trained models or a very different engine. Video and anything needing
a network connection.  Sable
is an offline raster editor.
