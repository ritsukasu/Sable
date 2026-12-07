# Attribution

Sable bundles the work below. Each entry says what it is, who made it, where it
came from and the licence it arrives under. The licence texts live beside the
files they cover.

| What | Where it is used | Author | Source | Licence |
| --- | --- | --- | --- | --- |
| Lucide icons (52 SVGs, listed in [`scripts/icon-list.txt`](scripts/icon-list.txt)) | Toolbar and panel pictograms, embedded into the binary by [`apps/sable/src/icon_data.rs`](apps/sable/src/icon_data.rs) | Lucide Contributors | <https://github.com/lucide-icons/lucide> (`icons/<name>.svg`), via the `lucide-static` package, unmodified | ISC, [`assets/icons/LICENSE-lucide.txt`](assets/icons/LICENSE-lucide.txt) |
| Lucide icons derived from Feather | The subset of the row above that Lucide inherited from Feather | Cole Bemis (Feather), Lucide Contributors | <https://github.com/feathericons/feather> via Lucide | MIT (Feather) and ISC (Lucide) |
| DejaVu Sans | The bundled fallback typeface, so type works on a machine with no fonts installed | DejaVu fonts team, from Bitstream Vera | <https://dejavu-fonts.github.io/> | Bitstream Vera and Public Domain terms, [`apps/sable/assets/LICENSE-DejaVu.txt`](apps/sable/assets/LICENSE-DejaVu.txt) |
| *Hubble eXtreme Deep Field* ([`docs/media/screenshot-main.png`](docs/media/screenshot-main.png), [`screenshot-channels.png`](docs/media/screenshot-channels.png)) | The image being edited in the README screenshots | NASA, ESA and the HUDF09 Team | HubbleSite, 2012, via the `scikit-image` sample data | Public domain (NASA media) |
| Paint brush glyph (`paint-brush-fill`) | The Sable logo and application icon, drawn by [`scripts/gen-logo.py`](scripts/gen-logo.py) into [`docs/media/`](docs/media) and [`packaging/windows/sable.ico`](packaging/windows/sable.ico) | Helena Zhang and Tobias Fried (Phosphor Icons) | <https://phosphoricons.com>, via the `@phosphor-icons/core` package; the glyph is placed on a gradient square | MIT, [`assets/logo/LICENSE-phosphor.txt`](assets/logo/LICENSE-phosphor.txt) |
| Poppins Bold | The "Sable" wordmark in the logo files, converted to outlines | Indian Type Foundry | <https://fonts.google.com/specimen/Poppins> | SIL Open Font License 1.1 |
| 750 font families (Latin subsets, converted to TTF; list in [`assets/fonts/README.md`](assets/fonts/README.md)) | The Type tool's font list, loaded from a `fonts` folder next to the program | Their respective designers, via Google Fonts | <https://fontsource.org> (`@fontsource/*` packages) | 718 SIL OFL 1.1, 29 Apache 2.0, 3 Ubuntu Font Licence 1.0; each family's own licence text is in [`assets/fonts/licenses/`](assets/fonts/licenses) |
| Tool pictogram choices | The mapping from each tool to its Lucide glyph, in `apps/sable/src/icons.rs` | Sable contributors | Original work | MIT |

Sable's own code and assets are MIT licensed; see [LICENSE](LICENSE).

## On the interface

Sable's palettes follow Photoshop's four interface brightness levels, and its
panel and dialog spacing follows the same grammar. Those are conventions of the
kind of application this is, implemented here from scratch: no Adobe code,
artwork or resources are used, and Sable is not affiliated with or endorsed by
Adobe. Photoshop is a trademark of Adobe Inc.
