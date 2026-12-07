<p align="center"> <picture> <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.png"> <img alt="Sable" src="docs/media/logo-light.png" width="300"> </picture> </p> <p align="center"> <b>A free, open-source Photoshop-style image editor for Windows, written in Rust.</b> </p> <p align="center"> <img alt="100% Rust" src="https://img.shields.io/badge/100%25-Rust-b7410e?style=flat-square&logo=rust"> <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011-0b7a3a?style=flat-square"> <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square"> <a href="https://github.com/ritsukasu/sable/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ritsukasu/sable/actions/workflows/ci.yml/badge.svg?style=flat-square"></a> </p> <p align="center"> <a href="https://github.com/ritsukasu/sable/releases/latest"><img alt="Download Sable" src="https://img.shields.io/badge/Download%20Sable-0b7a3a?style=for-the-badge&logo=download&logoColor=white" height="40"></a> </p> <p align="center"> <img src="docs/media/screenshot-main.png" alt="Sable editing a photo with adjustment layers, with the Color, Properties and Layers panels open" width="100%"> </p>
Features
Layers: groups, masks, vector masks, clipping, adjustment layers, smart objects and filters, layer styles, 27 blend modes, layer comps.
Selections: rectangle, ellipse, lasso, magnetic lasso, magic wand, color range, quick mask.
Tools: brushes, clone stamp, healing, patch, liquify, gradient editor, pen and shapes, live text, crop, perspective crop, warps.
Adjustments and filters: curves, levels, hue/saturation, match color, blur gallery, filter gallery and 20+ filters.
Workflow: tabbed documents, undo history, actions and batch processing, artboards and slices, PSD import.
Native and small: one Rust program with no web view. The engine forbids unsafe code and uses all CPU cores.
Download

Get the installer or the portable zip from the latest release. Needs Windows 10 or 11, 64-bit. Sable is not code-signed, so SmartScreen may ask you to choose "More info", then "Run anyway".

Command line

sable-cli runs the same engine with no window, using JSON scripts:

sh
sable-cli run photo.jpg -o photo.png --script retouch.json
json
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
Build from source

Needs Rust 1.85 or newer.

sh
git clone https://github.com/ritsukasu/sable
cd sable
cargo run --release
cargo test --workspace

The code is split into crates/core (the engine), crates/io (files), apps/sable (the app) and apps/sable-cli (the command line). See SECURITY.md and ROADMAP.md.

License

MIT, see LICENSE. Third-party work is listed in ATTRIBUTION.md. Sable is not affiliated with or endorsed by Adobe.
