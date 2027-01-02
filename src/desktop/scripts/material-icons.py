#!/usr/bin/env python3
"""Writes the Material Symbols Rounded glyphs the desktop shell draws as 24x24 SVGs,
from the same font and glyph map the Apple app's MuiIcon reads, so both shells draw
identical outlines. Run from the repo root after changing ICONS:
    python3 src/desktop/scripts/material-icons.py
"""
import json
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

SYMBOLS = Path("src/apple/Packages/MapleUI/Sources/MapleUIAtoms/Resources/MaterialSymbols")
OUT = Path("src/desktop/assets/icons")
ICONS = {
    "Rounded": [
        "expand_more", "chevron_right", "folder", "add", "collapse_all", "expand_all",
        "check_box", "check", "side_navigation", "dock_to_left", "warning", "close", "chevron_left", "info", "list", "movie", "star", "photo", "radio_button_unchecked",
        "photo_library", "minimize", "crop_square", "filter_none", "edit", "light_mode", "palette",
        "auto_awesome", "camera", "rotate_left", "undo", "redo", "auto_fix_high", "crop", "straighten", "delete", "contrast", "ios_share", "colorize", "search", "style", "photo_camera", "gradient", "healing", "grid_view", "more_horiz", "flag", "block", "tune", "check_circle", "panorama_horizontal",
    ],
    "RoundedFilled": ["star", "check_circle", "flag"],
}


def main():
    glyphs = json.loads((SYMBOLS / "glyphs.json").read_text())
    OUT.mkdir(parents=True, exist_ok=True)
    for style, names in ICONS.items():
        font = TTFont(SYMBOLS / f"{style}.ttf")
        order = font.getGlyphOrder()
        glyph_set = font.getGlyphSet()
        scale = 24 / font["head"].unitsPerEm
        for name in names:
            if name not in glyphs:
                raise SystemExit(f"no Material Symbol named {name}")
            pen = SVGPathPen(glyph_set)
            flip = TransformPen(pen, (scale, 0, 0, -scale, 0, 24))
            glyph_set[order[glyphs[name]]].draw(flip)
            suffix = "_filled" if style == "RoundedFilled" else ""
            (OUT / f"{name}{suffix}.svg").write_text(
                '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">'
                f'<path fill="#000" d="{pen.getCommands()}"/></svg>\n'
            )


if __name__ == "__main__":
    main()
