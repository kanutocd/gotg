#!/usr/bin/env python3
"""Regenerate the board-sized piece art. Needs fonttools and DejaVu Sans Bold.

Labels are converted to paths so renderers need no fonts.
"""
import math
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont

OUT = Path(__file__).resolve().parent.parent / "crates/gotg-assets/assets/board"
FONT = TTFont("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf")


def label(text, size=62, baseline=184):
    glyphs, cmap = FONT.getGlyphSet(), FONT.getBestCmap()
    scale = size / FONT["head"].unitsPerEm
    names = [cmap[ord(c)] for c in text]
    x = 150 - sum(glyphs[n].width for n in names) * scale / 2
    out = []
    for name in names:
        pen = SVGPathPen(glyphs)
        glyphs[name].draw(pen)
        out.append(f'<path transform="translate({x:.2f} {baseline}) scale({scale:.5f} {-scale:.5f})" d="{pen.getCommands()}"/>')
        x += glyphs[name].width * scale
    return "".join(out)


def polygon(points):
    return '<path d="M' + "L".join(f"{x:.1f} {y:.1f}" for x, y in points) + 'Z"/>'


def radial(cx, cy, outer, inner, tips):
    return polygon(
        (cx + (outer if i % 2 == 0 else inner) * math.sin(math.pi * i / tips),
         cy - (outer if i % 2 == 0 else inner) * math.cos(math.pi * i / tips))
        for i in range(tips * 2))


def star(x, y, r):
    return radial(x, y, r, r * 0.45, 5)


def sun(x, y, r, bg):
    return radial(x, y, r, r * 0.66, 8) + f'<circle cx="{x}" cy="{y}" r="{r * 0.25:.1f}" fill="{bg}"/>'


def triangle(x, y, r):
    return polygon([(x, y - r), (x + r, y + r * 0.8), (x - r, y + r * 0.8)])


def chevron(y, fg, width):
    return f'<path d="M80 {y + 42}L150 {y}L220 {y + 42}" fill="none" stroke="{fg}" stroke-width="{width}"/>'


def art(kind, fg, bg):
    if kind == "001":
        return "".join(star(x, 36, 34) for x in (72, 150, 228)) + "".join(star(x, 92, 34) for x in (111, 189))
    if kind == "002":
        return "".join(star(x, y, 34) for y in (36, 92) for x in (112, 188))
    if kind in ("003", "004", "005"):
        xs = {"003": (66, 150, 234), "004": (102, 198), "005": (150,)}[kind]
        return "".join(star(x, 66, 44) for x in xs)
    if kind in ("006", "007", "008"):
        xs = {"006": (64, 150, 236), "007": (100, 200), "008": (150,)}[kind]
        return "".join(sun(x, 64, 42, bg) for x in xs)
    if kind in ("009", "010", "011"):
        xs = {"009": (68, 150, 232), "010": (105, 195), "011": (150,)}[kind]
        return "".join(triangle(x, 68, 40) for x in xs)
    if kind == "012":
        return "".join(chevron(y, fg, 17) for y in (10, 39, 68))
    if kind == "014":
        return chevron(42, fg, 26)
    if kind == "spy":
        eyes = "".join(
            f'<path d="M{x - 38} 80Q{x} 40 {x + 38} 80Q{x} 112 {x - 38} 80Z"/>'
            f'<circle cx="{x}" cy="78" r="13" fill="{bg}"/>' for x in (100, 200))
        return f'<path d="M45 22Q150 76 255 22" fill="none" stroke="{fg}" stroke-width="16"/>' + eyes
    # Flag: pole, waving cloth, and the hoist triangle with its sun.
    return (f'<path d="M62 8V122" stroke="{fg}" stroke-width="12"/>'
            '<path d="M68 12C120 -6 170 46 252 20V62C170 88 120 36 68 62Z"/>'
            f'<path d="M68 62C120 36 170 88 252 62V104C170 130 120 78 68 104Z" fill="none" stroke="{fg}" stroke-width="7"/>'
            f'<path d="M68 12L150 60L68 104Z" fill="{bg}" stroke="{fg}" stroke-width="7"/>'
            + radial(96, 60, 19, 9, 8))


CODES = {"001": "5★", "002": "4★", "003": "3★", "004": "2★", "005": "1★",
         "006": "COL", "007": "LTC", "008": "MAJ", "009": "CPT", "010": "1LT",
         "011": "2LT", "012": "SGT", "014": "PVT", "spy": "SPY", "flag": "FLAG"}

OUT.mkdir(parents=True, exist_ok=True)
for kind, code in CODES.items():
    for side, fg, bg in (("W", "#000", "#fff"), ("B", "#fff", "#000")):
        (OUT / f"GotG-{kind}{side}.svg").write_text(
            '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200">'
            f'<rect width="300" height="200" fill="{bg}"/><g fill="{fg}">{art(kind, fg, bg)}{label(code)}</g></svg>\n',
            encoding="utf-8")
