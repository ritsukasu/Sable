//! The right-hand dock: which panels exist, and how they are grouped.
//!
//! Photoshop's Essentials workspace stacks three tabbed groups rather than a
//! flat column of panels — Color with Swatches, Properties with the
//! Histogram, and Layers with Channels and History. Tabs matter beyond
//! tidiness: a dock of eight stacked panels leaves no room for the one you
//! are actually using.

use sable_core::prelude::Pixmap;

/// The top group: picking a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorTab {
    #[default]
    Color,
    Swatches,
}

/// The middle group: what the document and the active layer are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InfoTab {
    #[default]
    Properties,
    Brush,
    Histogram,
}

/// The bottom group, which takes the remaining height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayerTab {
    #[default]
    Layers,
    Channels,
    Paths,
    History,
    Comps,
    Export,
}

impl ColorTab {
    pub const ALL: [ColorTab; 2] = [ColorTab::Color, ColorTab::Swatches];
    pub fn label(self) -> &'static str {
        match self {
            ColorTab::Color => "Color",
            ColorTab::Swatches => "Swatches",
        }
    }
}

impl InfoTab {
    pub const ALL: [InfoTab; 3] = [InfoTab::Properties, InfoTab::Brush, InfoTab::Histogram];
    pub fn label(self) -> &'static str {
        match self {
            InfoTab::Properties => "Properties",
            InfoTab::Brush => "Brush",
            InfoTab::Histogram => "Histogram",
        }
    }
}

impl LayerTab {
    pub const ALL: [LayerTab; 6] = [
        LayerTab::Layers,
        LayerTab::Channels,
        LayerTab::Paths,
        LayerTab::History,
        LayerTab::Comps,
        LayerTab::Export,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LayerTab::Layers => "Layers",
            LayerTab::Channels => "Channels",
            LayerTab::Paths => "Paths",
            LayerTab::History => "History",
            LayerTab::Comps => "Comps",
            LayerTab::Export => "Export",
        }
    }
}

/// Which colour channels reach the screen.
///
/// Turning one off is how you check a channel for noise or banding before
/// sharpening it, so this filters the displayed composite only: the document
/// itself is untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelView {
    pub red: bool,
    pub green: bool,
    pub blue: bool,
}

impl Default for ChannelView {
    fn default() -> Self {
        Self {
            red: true,
            green: true,
            blue: true,
        }
    }
}

impl ChannelView {
    /// Whether every channel is shown, which is the ordinary case and lets the
    /// display path skip the filtering work entirely.
    pub fn is_full_rgb(self) -> bool {
        self.red && self.green && self.blue
    }

    /// Whether exactly one channel is shown.
    pub fn lone_channel(self) -> Option<Channel> {
        match (self.red, self.green, self.blue) {
            (true, false, false) => Some(Channel::Red),
            (false, true, false) => Some(Channel::Green),
            (false, false, true) => Some(Channel::Blue),
            _ => None,
        }
    }

    /// Applies the filter to a composited image, in place.
    ///
    /// A single channel is shown as grey, the way Photoshop does: a lone red
    /// channel rendered in red is far harder to judge than the same data in
    /// neutral grey.
    pub fn apply(self, pixmap: &mut Pixmap) {
        if self.is_full_rgb() {
            return;
        }
        let lone = self.lone_channel();
        pixmap.map_pixels(|mut px| {
            if let Some(c) = lone {
                let v = match c {
                    Channel::Red => px.r,
                    Channel::Green => px.g,
                    Channel::Blue => px.b,
                };
                px.r = v;
                px.g = v;
                px.b = v;
            } else {
                if !self.red {
                    px.r = 0;
                }
                if !self.green {
                    px.g = 0;
                }
                if !self.blue {
                    px.b = 0;
                }
            }
            px
        });
    }
}

/// One colour channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Channel; 3] = [Channel::Red, Channel::Green, Channel::Blue];

    pub fn label(self) -> &'static str {
        match self {
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
        }
    }

    /// The shortcut Photoshop uses: Ctrl/Cmd+3, 4, 5.
    pub fn shortcut(self) -> char {
        match self {
            Channel::Red => '3',
            Channel::Green => '4',
            Channel::Blue => '5',
        }
    }

    /// This channel's values spread across all three, for a thumbnail.
    pub fn grey_of(self, src: &Pixmap) -> Pixmap {
        let mut out = src.clone();
        out.map_pixels(|mut px| {
            let v = match self {
                Channel::Red => px.r,
                Channel::Green => px.g,
                Channel::Blue => px.b,
            };
            px.r = v;
            px.g = v;
            px.b = v;
            px.a = 255;
            px
        });
        out
    }
}

/// The swatches the Swatches tab offers: a neutral ramp, then the hues.
///
/// Small and fixed on purpose. A huge default palette is the thing people
/// scroll past; these are the colours a retoucher actually reaches for.
pub const SWATCHES: [(&str, [u8; 3]); 24] = [
    ("Black", [0, 0, 0]),
    ("20% Gray", [51, 51, 51]),
    ("40% Gray", [102, 102, 102]),
    ("60% Gray", [153, 153, 153]),
    ("80% Gray", [204, 204, 204]),
    ("White", [255, 255, 255]),
    ("Red", [237, 28, 36]),
    ("Orange", [242, 101, 34]),
    ("Yellow", [255, 222, 23]),
    ("Green", [57, 181, 74]),
    ("Cyan", [0, 174, 239]),
    ("Blue", [46, 49, 146]),
    ("Violet", [102, 45, 145]),
    ("Magenta", [236, 0, 140]),
    ("Pale Red", [247, 150, 151]),
    ("Pale Orange", [249, 178, 139]),
    ("Pale Yellow", [255, 242, 153]),
    ("Pale Green", [167, 217, 173]),
    ("Pale Cyan", [153, 217, 245]),
    ("Pale Blue", [150, 152, 199]),
    ("Dark Red", [122, 15, 19]),
    ("Dark Green", [29, 93, 38]),
    ("Dark Blue", [24, 26, 76]),
    ("Dark Brown", [78, 52, 30]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::prelude::Rgba;

    fn image(c: Rgba) -> Pixmap {
        Pixmap::filled(2, 2, c).unwrap()
    }

    #[test]
    fn showing_every_channel_changes_nothing() {
        let before = image(Rgba::new(10, 90, 200, 255));
        let mut after = before.clone();
        ChannelView::default().apply(&mut after);
        assert_eq!(before.data(), after.data());
    }

    #[test]
    fn hiding_a_channel_zeroes_only_that_one() {
        let mut p = image(Rgba::new(10, 90, 200, 255));
        ChannelView {
            red: true,
            green: false,
            blue: true,
        }
        .apply(&mut p);
        let px = p.get(0, 0);
        assert_eq!((px.r, px.g, px.b), (10, 0, 200));
    }

    #[test]
    fn a_lone_channel_is_shown_as_grey() {
        // Rendering a single channel in its own colour is much harder to
        // judge than the same values in neutral grey, so Photoshop greys it
        // and so do we.
        let mut p = image(Rgba::new(10, 90, 200, 255));
        ChannelView {
            red: false,
            green: true,
            blue: false,
        }
        .apply(&mut p);
        let px = p.get(0, 0);
        assert_eq!((px.r, px.g, px.b), (90, 90, 90));
    }

    #[test]
    fn alpha_survives_channel_filtering() {
        let mut p = image(Rgba::new(10, 90, 200, 128));
        ChannelView {
            red: false,
            green: false,
            blue: true,
        }
        .apply(&mut p);
        assert_eq!(p.get(0, 0).a, 128);
    }

    #[test]
    fn a_channel_thumbnail_is_opaque_grey() {
        let src = image(Rgba::new(10, 90, 200, 0));
        let grey = Channel::Blue.grey_of(&src);
        let px = grey.get(0, 0);
        assert_eq!((px.r, px.g, px.b, px.a), (200, 200, 200, 255));
    }

    #[test]
    fn every_tab_and_channel_has_a_label() {
        for t in ColorTab::ALL {
            assert!(!t.label().is_empty());
        }
        for t in InfoTab::ALL {
            assert!(!t.label().is_empty());
        }
        for t in LayerTab::ALL {
            assert!(!t.label().is_empty());
        }
        for c in Channel::ALL {
            assert!(!c.label().is_empty());
        }
    }

    #[test]
    fn the_channel_shortcuts_are_distinct() {
        let mut keys: Vec<char> = Channel::ALL.iter().map(|c| c.shortcut()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Channel::ALL.len());
    }

    #[test]
    fn the_swatches_are_named_and_unique() {
        let mut seen = Vec::new();
        for (name, rgb) in SWATCHES {
            assert!(!name.is_empty());
            assert!(!seen.contains(&rgb), "{name} repeats a colour");
            seen.push(rgb);
        }
    }
}
