//! # Sable engine
//!
//! The editing engine: a pure-data document model, a compositor, a painting
//! engine, adjustments and filters, a command layer and undo history. It does
//! no file access and draws no interface, so the desktop app, the command-line
//! tool and the test-suite all drive one implementation.
//!
//! ```
//! use sable_core::prelude::*;
//!
//! let mut doc = Document::new(256, 256, Some(Rgba::WHITE)).unwrap();
//! Command::AddLayer { name: Some("Paint".into()) }.apply(&mut doc).unwrap();
//! Command::Fill { color: Rgba::rgb(220, 60, 20) }.apply(&mut doc).unwrap();
//! Command::ApplyFilter { filter: Filter::GaussianBlur { radius: 4.0 } }
//!     .apply(&mut doc)
//!     .unwrap();
//!
//! let flat = doc.composite().unwrap();
//! assert_eq!((flat.width(), flat.height()), (256, 256));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_debug_implementations)]

pub mod adjust;
pub mod blend;
pub mod blurgallery;
pub mod color;
pub mod command;
pub mod curves;
pub mod distort;
pub mod document;
pub mod filter;
pub mod history;
pub mod inpaint;
pub mod layer;
pub mod liquify;
pub mod magnetic;
pub mod paint;
pub mod parallel;
pub mod path;
pub mod pixmap;
pub mod regions;
pub mod retouch;
pub mod samples;
pub mod seam;
pub mod selection;
pub mod style;
pub mod text;
pub mod transform;
pub mod warp;

/// Everything a caller normally needs, in one `use`.
pub mod prelude {
    pub use crate::adjust::{Adjustment, Histogram};
    pub use crate::blend::BlendMode;
    pub use crate::color::Rgba;
    pub use crate::command::Command;
    pub use crate::curves::{Channel, Curve, Curves};
    pub use crate::document::{DocError, Document};
    pub use crate::filter::Filter;
    pub use crate::history::History;
    pub use crate::layer::{Layer, LayerId};
    pub use crate::paint::{Brush, GradientKind, ShapeKind, Stroke};
    pub use crate::pixmap::Pixmap;
    pub use crate::selection::{Mask, Rect, SelectionOp};
    pub use crate::style::{ColorOverlay, DropShadow, Glow, LayerStyle, StrokeStyle};
    pub use crate::text::{TextAlign, TextSpec};
    pub use crate::transform::Transform;
}

/// The crate version, shown in the About box and by `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
