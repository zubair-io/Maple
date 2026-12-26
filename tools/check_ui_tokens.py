#!/usr/bin/env python3
"""Ratchet hard-coded colours in the shared Apple UI modules (#6317).

A view in a shared module should read its colours from the generated tokens
(`MuiTokens`, `MapleTokens`) or from MapleTheme, so one change of palette
reaches every screen. This counts, per Swift file, the colours a view states
itself:

  literal   `Color(red:`, `Color(hue:` or `Color(white:` with a number,
            `Color(.sRGB` / `Color(.displayP3`, `Color(hex:`, `Color(proHex:`,
            a `0xRRGGBB` number and a `"#RRGGBB"` string
  named     `Color.white`, `Color.red` and the other named colours, and the
            shorthand `.white` and `.black`
  system    `Color.primary`, `Color.secondary`, `Color.accentColor`,
            `Color(nsColor:`, `Color(uiColor:` and `NSColor.x` / `UIColor.x`

`Color.clear` is not a colour choice and is not counted. Comments are ignored,
and so is everything from a file's first `#Preview` to its end.

Scanned: the MapleUI tier modules, MapleCanvasUI, MapleDroneUI, MapleEditorUI
and MapleLibraryUI. Not scanned: the token definitions (`DesignTokens.swift`,
everything under a `Generated` folder, the MapleTheme module), the gallery,
and `+Previews.swift` files.

tools/ui-token-baseline.txt holds today's count for every file that has one. A
file whose count grows fails, and so does a file that is not listed and has
any. A count that falls is reported so the baseline can follow it down.
`--shrinks-from OLD` also compares the baseline with an earlier copy of itself
and fails if any count in it rose or a file was added, which is how CI keeps
the baseline itself from growing.

Usage: tools/check_ui_tokens.py [--root DIR] [--update-baseline]
                                [--shrinks-from OLD_BASELINE] [--totals]
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from pathlib import Path

DESIGN_SYSTEM = Path("src/apple/Packages/MapleUI/Sources")
VIEW_MODULES = Path("src/apple/Packages/MapleEditorUI/Sources")
BASELINE = Path("tools/ui-token-baseline.txt")
SCANNED = {
    DESIGN_SYSTEM: (
        "MapleUIAtoms",
        "MapleUIMolecules",
        "MapleUITemplates",
        "MapleUIOrganisms",
        "MapleUIPages",
    ),
    VIEW_MODULES: ("MapleCanvasUI", "MapleDroneUI", "MapleEditorUI", "MapleLibraryUI"),
}
TOKEN_DEFINITIONS = frozenset({"DesignTokens.swift"})
GENERATED_FOLDER = "Generated"

NAMED = "white|black|gray|red|green|blue|orange|yellow|pink|purple|cyan|mint|teal|indigo|brown"
HARD_CODED_COLOUR = re.compile(
    r"\bColor\(\s*(?:red|hue|white):\s*[0-9.]"
    r"|\bColor\(\s*\.(?:sRGB|displayP3)\b"
    r"|\bColor\(\s*(?:hex|proHex):"
    r"|\b0x[0-9A-Fa-f]{6}\b"
    r'|"#[0-9A-Fa-f]{6}"'
    rf"|\bColor\.(?:{NAMED})\b"
    r"|(?<![\w.)\]])\.(?:white|black)\b"
    r"|\bColor\.(?:primary|secondary|accentColor)\b"
    r"|\bColor\(\s*(?:nsColor|uiColor):"
    r"|\b(?:NSColor|UIColor)\.(?!clear\b)[a-z]\w*"
)
COMMENT = re.compile(r"//.*$", re.MULTILINE)
PREVIEWS = re.compile(r"^\s*#Preview\b.*", re.MULTILINE | re.DOTALL)


def count_in(text: str) -> int:
    code = PREVIEWS.sub("", COMMENT.sub("", text))
    return len(HARD_CODED_COLOUR.findall(code))


def scanned_files(root: Path) -> list[Path]:
    return [
        path
        for package, modules in SCANNED.items()
        for module in modules
        for path in sorted((root / package / module).rglob("*.swift"))
        if path.name not in TOKEN_DEFINITIONS
        and GENERATED_FOLDER not in path.parts
        and not path.name.endswith("+Previews.swift")
    ]


def counts(root: Path) -> dict[str, int]:
    found = {
        path.relative_to(root).as_posix(): count_in(path.read_text(encoding="utf-8"))
        for path in scanned_files(root)
    }
    return {name: count for name, count in found.items() if count}


def read_baseline(path: Path) -> dict[str, int]:
    if not path.is_file():
        return {}
    rows = (
        line.split(maxsplit=1) for line in path.read_text(encoding="utf-8").splitlines()
    )
    return {
        row[1].strip(): int(row[0])
        for row in rows
        if len(row) == 2 and row[0].isdigit()
    }


def write_baseline(path: Path, found: dict[str, int]) -> None:
    header = (
        "# Hard-coded colours per file in the shared Apple UI modules "
        "(tools/check_ui_tokens.py).\n"
        "# Counts may only fall. Format: count path.\n"
    )
    rows = "".join(f"{count} {name}\n" for name, count in sorted(found.items()))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(header + rows, encoding="utf-8")


def module_of(name: str) -> str:
    return name.split("/Sources/")[1].split("/")[0]


def totals(found: dict[str, int]) -> list[str]:
    by_module = Counter()
    files = Counter()
    for name, count in found.items():
        by_module[module_of(name)] += count
        files[module_of(name)] += 1
    rows = [
        f"{module}: {by_module[module]} in {files[module]} file(s)"
        for module in sorted(by_module)
    ]
    return rows + [f"total: {sum(by_module.values())} in {sum(files.values())} file(s)"]


def growth(known: dict[str, int], found: dict[str, int]) -> list[str]:
    return sorted(
        f"{name}: {count} (was {known.get(name, 0)})"
        for name, count in found.items()
        if count > known.get(name, 0)
    )


def run(
    root: Path, update_baseline: bool = False, shrinks_from: Path | None = None
) -> tuple[int, list[str]]:
    found = counts(root)
    baseline_path = root / BASELINE
    if update_baseline:
        write_baseline(baseline_path, found)
        return 0, [f"OK: wrote {len(found)} file(s) to {BASELINE.as_posix()}"]
    known = read_baseline(baseline_path)
    grown = growth(known, found)
    raised = growth(read_baseline(shrinks_from), known) if shrinks_from else []
    fallen = sorted(
        f"{name}: {found.get(name, 0)} (baseline {count})"
        for name, count in known.items()
        if found.get(name, 0) < count
    )
    messages = [f"FAIL: hard-coded colours grew in {row}" for row in grown]
    messages += [f"FAIL: the baseline grew for {row}" for row in raised]
    messages += [f"NOTE: fewer hard-coded colours in {row}" for row in fallen]
    if grown or raised:
        messages.append(
            f"FAIL: {len(grown) + len(raised)} file(s) gained a hard-coded colour. "
            "Read colours from the generated tokens or MapleTheme; a value with no "
            "token goes in docs/design/transit-token-gaps.md, not in a view."
        )
        return 1, messages
    messages.append(
        f"OK: no new hard-coded colours ({sum(found.values())} in {len(found)} file(s), "
        f"{len(fallen)} below the baseline)"
    )
    return 0, messages


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parents[1]
    )
    parser.add_argument("--update-baseline", action="store_true")
    parser.add_argument("--shrinks-from", type=Path)
    parser.add_argument("--totals", action="store_true")
    arguments = parser.parse_args()
    if arguments.totals:
        print("\n".join(totals(counts(arguments.root))))
        return 0
    code, messages = run(
        arguments.root, arguments.update_baseline, arguments.shrinks_from
    )
    for message in messages:
        print(message, file=sys.stderr if message.startswith("FAIL") else sys.stdout)
    return code


if __name__ == "__main__":
    sys.exit(main())
