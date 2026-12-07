#!/usr/bin/env python3
"""Builds the Sable logo files in docs/media from the Phosphor "paint-brush"
glyph (MIT, https://phosphoricons.com) and Poppins Bold (OFL) for the wordmark.

Needs: fonttools, ImageMagick (convert), and the Phosphor glyph at
assets/logo/paint-brush-fill.svg. Run from the repository root.
"""
import re, subprocess, pathlib
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen

root = pathlib.Path(__file__).resolve().parent.parent
media = root / "docs/media"
glyph = (root / "assets/logo/paint-brush-fill.svg").read_text()
brush_d = re.search(r'<path d="([^"]+)"', glyph).group(1)

BLUE_A, BLUE_B = "#2fcf6b", "#0b7a3a"

def mark(size_attr=""):
    # Rounded square with a diagonal blue gradient and the white brush on it.
    return f'''<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="{BLUE_A}"/><stop offset="1" stop-color="{BLUE_B}"/></linearGradient></defs>
<rect width="256" height="256" rx="58" fill="url(#g)"/>
<g transform="translate(40 40) scale(0.69)"><path fill="#fff" d="{brush_d}"/></g>'''

def svg(w, h, body, label="Sable"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-label="{label}">{body}</svg>\n'

(media / "icon.svg").write_text(svg(256, 256, mark()))
(media / "mark.svg").write_text(svg(256, 256, mark()))
(media / "mark-dark.svg").write_text(svg(256, 256, mark()))

# Wordmark as outlines so it renders the same everywhere.
font = TTFont("/usr/share/fonts/truetype/google-fonts/Poppins-Bold.ttf")
gs, cmap, upm = font.getGlyphSet(), font.getBestCmap(), font["head"].unitsPerEm
def word(text, size, x0, y0, fill):
    scale, x, out = size / upm, 0, []
    for ch in text:
        name = cmap[ord(ch)]
        pen = SVGPathPen(gs)
        gs[name].draw(pen)
        out.append(f'<path transform="translate({x0 + x * scale:.2f} {y0}) scale({scale:.5f} {-scale:.5f})" d="{pen.getCommands()}" fill="{fill}"/>')
        x += gs[name].width
    return "".join(out), x * scale

for name, ink in (("light", "#16181d"), ("dark", "#f4f6fa")):
    w, _ = word("Sable", 150, 300, 190, ink)
    body = f'<g transform="translate(20 20) scale(0.9)">{mark()}</g>{w}'
    (media / f"logo-{name}.svg").write_text(svg(840, 280, body))
    subprocess.run(["convert", "-background", "none", "-density", "288",
                    str(media / f"logo-{name}.svg"), "-resize", "1260x", str(media / f"logo-{name}.png")], check=True)

for px in (16, 32, 48, 64, 128, 256, 512):
    subprocess.run(["convert", "-background", "none", "-density", str(max(96, px * 3)),
                    str(media / "icon.svg"), "-resize", f"{px}x{px}", str(media / f"icon-{px}.png")], check=True)
subprocess.run(["cp", str(media / "icon-256.png"), str(root / "apps/sable/assets/icon-256.png")], check=True)
subprocess.run(["convert"] + [str(media / f"icon-{p}.png") for p in (16, 32, 48, 64, 128, 256)]
               + [str(root / "packaging/windows/sable.ico")], check=True)
print("logo written")
