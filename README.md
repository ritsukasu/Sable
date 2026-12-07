<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.png">
    <img alt="Sable" src="docs/media/logo-light.png" width="300">
  </picture>
</p>

<p align="center">
  <b>A layered image editor for the desktop. Open source, written in Rust.</b><br>
  Layers, groups, masks, adjustment layers, layer styles, type and 27 blend modes,<br>
  in a native app with no browser inside it.
</p>

<p align="center">
  <img alt="100% Rust" src="https://img.shields.io/badge/100%25-Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011-0d66d0?style=flat-square">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square">
  <a href="https://github.com/ritsukasu/sable/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ritsukasu/sable/actions/workflows/ci.yml/badge.svg?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/ritsukasu/sable/releases/latest"><img alt="Download Sable" src="https://img.shields.io/badge/Download%20Sable-0d66d0?style=for-the-badge&logo=download&logoColor=white" height="40"></a>
</p>

<p align="center">
  <a href="#what-it-does">Features</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#scripting">Scripting</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#how-it-is-put-together">Under the hood</a>
</p>

<p align="center">
  <img src="docs/media/screenshot-main.png" alt="Sable editing the Hubble eXtreme Deep Field with Contrast and Vibrance adjustment layers, the Color, Properties and Layers panels open" width="100%">
  <br>
  <sub>Live Contrast and Vibrance adjustment layers, with the Color, Properties and Layers panels.<br>
  <i>Hubble eXtreme Deep Field</i>, NASA, ESA and the HUDF09 Team, 2012 — public domain.</sub>
</p>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>Familiar by design</h3>
      The tools, panels and shortcuts sit where your hands expect them, and the interface follows Photoshop's four brightness levels.
    </td>
    <td width="25%" valign="top">
      <h3>Native and small</h3>
      One Rust binary, a few megabytes, no Electron and no web view. The engine forbids <code>unsafe</code>.
    </td>
    <td width="25%" valign="top">
      <h3>Edit without regret</h3>
      Adjustment layers, groups and masks keep every edit live. Your original pixels never change.
    </td>
    <td width="25%" valign="top">
      <h3>Scriptable</h3>
      Every action is a command, so the same engine runs from the window or from a JSON script with no window at all.
    </td>
  </tr>
</table>

## What it does

**Layers** — raster layers, groups that nest, adjustment layers that stay editable, per-layer masks, clipping, opacity, and 27 blend modes implemented against the W3C compositing spec.

**Tools** — 41 of them: move, marquee, ellipse, lasso, magnetic lasso, magic wand, crop, perspective crop, free transform, warp, puppet warp, perspective warp, brush, mixer brush, eraser, background eraser, magic eraser, history brush, art history brush, spot healing brush, healing brush, patch, content-aware move, red eye, clone stamp, pattern stamp, smudge, liquify, blur, sharpen, dodge, burn, paint bucket, gradient, pen, direct selection, shapes, type, eyedropper, hand and zoom.

**Retouching** — *Liquify* pushes, bloats, puckers and twirls pixels with a live preview; every stroke is replayed from your original pixels, so nothing degrades however much you push. The *History Brush* paints back toward any step you mark in the History panel. Liquify has a *Freeze Mask* (and a Thaw brush) that protects what you paint from later pushing, tinted red on the canvas. The *Spot Healing Brush* and *Edit > Content-Aware Fill* rebuild an area from the texture around it. The *Healing Brush* samples a source point you Alt-click and brings its texture over while keeping the colour and light of where you paint. The *Patch* tool fills a selection from clean texture you drag it onto, and *Content-Aware Move* carries a selection somewhere else and heals the hole it left. `J` cycles through the healing tools and Red Eye. The *Magic Eraser* clears the colour you click, the *Background Eraser* removes the colour under the centre of its brush and spares the rest, the *Pattern Stamp* paints a tile you define with *Edit > Define Pattern*, the *Mixer Brush* drags wet paint that picks up what it crosses, and the *Art History Brush* repaints from a history state as loose, painterly strokes. Shared letters (E, B, S, Y) take turns on repeat presses. *Select > Color Range*, *Similar*, *Grow* and *Smooth*, plus *Refine Edge*, rework a selection; the Adjustments menu gains Shadows/Highlights, Photo Filter, Black & White and Selective Color, and the Filter menu gains Median, Lens Blur, Surface Blur, Smart Sharpen and Lens Correction. and *Image > Content-Aware Scale* shrinks a picture by removing its least interesting seams so faces and edges keep their shape.

**Layering** — Layer via Copy (`Ctrl+J` with a selection) and Layer via Cut (`Ctrl+Shift+J`), Merge Visible (`Ctrl+Shift+E`), Stamp Visible (`Ctrl+Alt+Shift+E`), Delete Hidden Layers, plus the groups, masks, clipping and styles above.

**Rulers and guides** — rulers in document pixels that follow the zoom, guides dragged out of either ruler, moved with the Move tool and thrown away by dropping them back on a ruler. Selections, crops, shapes and gradients snap to guides. Guides are saved in `.sable` files and follow the picture when you flip, rotate, crop or resize it.

**Paths and shapes** — a pen tool with Bézier handles, saved paths, and vector shape layers. A shape keeps its geometry, so scaling re-draws the curve instead of resampling pixels and the edge stays sharp at any size. Any path can become a selection, a fill, a stroke or a layer.

**Smart objects** — a layer that keeps its original pixels. Scale it down and back up and the detail comes back, because every transform re-renders from the source rather than from the last result.

**Brushes** — tip roundness and angle for flat nibs, jitter for size, scatter, angle and flow, and eight presets. The jitter is seeded, so an undone and redone stroke lays down exactly the same dabs.

**Adjustments** — curves, levels, brightness/contrast, exposure, hue/saturation, vibrance, colour balance, channel mixer, gradient map, posterize, threshold, invert, desaturate and sepia, each applied directly or dropped in as a live adjustment layer.

**Filters** — Gaussian, motion, lens and surface blur, unsharp mask and smart sharpen, noise, median, pixelate (mosaic), oil paint, crystallize, pinch/bulge, lens correction, vignette, emboss and find edges. The *Blur Gallery* (Field, Iris, Tilt-Shift, Spin and Path blur) and the *Filter Gallery* (a stack of filters you reorder and tune, applied as one undo step) preview live. On a smart object a filter becomes a *smart filter*: it stays editable, can be switched off or deleted from *Layer > Smart Filters*, and survives later transforms.

**Gradients** — any number of colour stops with per-stop transparency, edited in a gradient editor with presets; linear, radial, angle, reflected and diamond shapes.

**Smarter actions** — an action replays on any document: steps follow the active layer or find another layer by name. `{file}`, `{width}` and `{height}` in any text are replaced with the file being processed, and a `{"op":"when","condition":{"if":"landscape"},"then":[...],"otherwise":[...]}` step branches on `landscape`, `portrait`, `wider-than`, `taller-than`, `layer-exists`, `has-selection` or `not`. Artboards and slices can be moved and resized by their handles (Export panel > Edit).

**More filters** — *Twirl, Ripple, Wave, High Pass, Halftone, Solarize* and *Clouds* join the Filter menu (and `sable-cli apply`). The slow ones (blurs, Median, Lens Blur, Surface Blur, Oil Paint) and layer compositing use every CPU core and give identical results to a single core. `cargo run --release -p sable-core --example perf` times them on a 12-megapixel picture. See `SECURITY.md` for how files from other people are handled.

**Sample pictures** — *File > Open Sample* opens one of five layered pictures (Sunset Lake, Mountain Range, City at Night, Bokeh Lights, Still Life) to try the tools on. They are drawn by Sable's own code, so they are free to use; previews are in `docs/samples`, and `sable-cli sample "Still Life" -o out.png` writes any of them to a file.

**Warps and perspective** — *Warp* bends the picture over a 3 x 3 grid, *Puppet Warp* pins points and drags them, *Perspective Warp* moves a quad's corners, *Perspective Crop* straightens a four-cornered area, and *Image > Adjustments > Match Color* borrows the colour and brightness of another image or open document. The *Magnetic Lasso* snaps its line to the edges it crosses.

**Masks, comps, artboards and slices** — a layer can be clipped to a saved path (*Layer > Vector Mask*), which multiplies with its raster mask and can be baked into it. *Comps* saves which layers are visible, how opaque, how blended and with which effects, and restores them in one click. Artboards and slices are named regions of the canvas that export as separate images from the *Export* tab, *File > Automate* or `sable-cli export-regions`. Layers are canvas-sized in Sable, so an artboard is a region of one canvas rather than a separate canvas.

**Actions, batch and tabs** — *File > Automate > Actions* records what you do and replays it as one undo step. An action is a plain JSON array of commands, so `sable-cli batch --script action.json` runs the same thing over a folder without a window, and *Batch…* does it from the app with a progress bar. Several documents open as tabs, each with its own undo history.

**Channels** — view any colour channel on its own, as grey, or hide one to judge it. `Ctrl+2` restores the composite, `Ctrl+3/4/5` isolate red, green and blue. The document is never touched.

**Panels** — a tabbed dock in Photoshop's Essentials order: Color with Swatches, Properties with the Brush settings and Histogram, then Layers, Channels, Paths and History taking the height that is left.

**Layer styles** — drop shadow, outer glow, stroke and colour overlay, re-rendered as the layer changes.

**Text** — live, editable type. Click a text layer with the Type tool (or double-click it in the Layers panel) to change its words, font, size or colour; the text is re-set in place rather than retyped. 750 open-source font families ship with Sable (see [`assets/fonts`](assets/fonts)), alongside whatever is installed on the machine, with a search box in the font picker and a bundled fallback so type works on a bare machine, and the text stays editable after saving as `.sable`.

**Files** — opens and saves PNG, JPEG, BMP, GIF, TIFF and WebP. `.sable` keeps the whole layer tree, masks, styles and blend modes.

**Photoshop** — reads and writes PSD, carrying the layer stack, nesting, opacity, visibility, clipping and all 27 blend modes. Anything that cannot come across — live text, layer effects — arrives as pixels, and Sable says so rather than letting you find out later.

<p align="center">
  <img src="docs/media/screenshot-pen.png" alt="The pen tool drawing a closed path over the image, with anchor points and the close-path target highlighted" width="100%">
  <br>
  <sub>The pen tool. Click for a corner, drag to curve, click the first point to close.</sub>
</p>

<p align="center">
  <img src="docs/media/screenshot-retouch.png" alt="The Liquify tool after a stroke that bent the house, a guide dragged from each ruler, and the History panel listing every step" width="100%">
  <br>
  <sub>Liquify with its options bar, rulers with two guides, and the History panel. Every step stays in the list, and the square beside a step marks the History Brush source.</sub>
</p>

<p align="center">
  <img src="docs/media/screenshot-channels.png" alt="The Channels panel with red and green turned off, showing the blue channel alone as grey" width="100%">
  <br>
  <sub>The blue channel on its own, shown as grey the way Photoshop does. Filtering channels is a view, not an edit.</sub>
</p>

## Downloads

Every build is on the [latest release](https://github.com/ritsukasu/sable/releases/latest), with a
`SHA256SUMS` file listing a checksum for each. `<ver>` below is the version number.

| Build | File | Notes |
|---|---|---|
| Installer | `sable-<ver>-x86_64-windows-setup.exe` | Start menu entry, optional desktop shortcut, optional `.sable` file association, optional `sable-cli` on `PATH`. Installs per user, no admin rights needed. |
| Portable | `sable-<ver>-x86_64-windows-portable.zip` | Unzip anywhere and run `sable.exe`. Nothing is written outside the folder. |

Windows 10 or 11, 64-bit. Sable is not code-signed, so SmartScreen may ask you to choose
"More info", then "Run anyway", the first time. Check the download against `SHA256SUMS.txt` if you
want to be sure it is the file the release built.

## Scripting

`sable-cli` drives the same engine as the app, with no window. It reads the same commands the
interface issues, as JSON:

```sh
sable-cli run photo.jpg -o photo.sable --script retouch.json   # keep the layers
sable-cli run photo.jpg -o photo.png   --script retouch.json   # flatten on the way out
sable-cli info photo.sable
```

```json
[
  {
    "op": "add-adjustment-layer",
    "adjustment": {
      "kind": "curves",
      "curves": { "rgb": { "points": [[0, 0], [128, 150], [255, 255]] } }
    }
  },
  { "op": "apply-filter", "filter": { "kind": "sharpen", "amount": 0.6, "radius": 1.8 } }
]
```

Because the window and the CLI share one command enum, anything you can do by hand you can do in a
batch. A test parses the script above straight out of this README, so it cannot go stale.

## Build from source

Rust 1.85 or newer.

```sh
git clone https://github.com/ritsukasu/sable
cd sable
cargo run --release
```

The installer is built with [Inno Setup](https://jrsoftware.org/isinfo.php); see
`packaging/windows/sable.iss` and `.github/workflows/release.yml`.

## How it is put together

| Crate | What lives there |
| --- | --- |
| `crates/core` | Pixels, layers, blending, adjustments, filters, selections, history. No I/O, no interface, `#![forbid(unsafe_code)]`. |
| `crates/io` | Reading and writing images and the `.sable` project format. |
| `apps/sable` | The application: canvas, panels, dialogs, theming, icons. |
| `apps/sable-cli` | The headless front end. |

The engine knows nothing about the interface. Both front ends act on the document through one
serde-tagged `Command` enum, which is also what the undo history records and what the CLI reads from
a script file, so a feature cannot exist in only one of them.

```sh
cargo test --workspace     # 589 tests
cargo clippy --workspace --all-targets
```

## Contributing

Issues and pull requests are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).

Bundled third-party work, including the Lucide icon set and the DejaVu Sans fallback typeface, is
listed with its licences in [ATTRIBUTION.md](ATTRIBUTION.md). Sable is not affiliated with or
endorsed by Adobe.
