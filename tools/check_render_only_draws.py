#!/usr/bin/env python3
"""Ratchet O(n) collection work on SwiftUI's render path (#6469).

"Render only draws" (docs/best-practices.md): a view's `body` lays out what
the view model already computed. It runs on every state change and scroll
tick, so filtering, sorting or building a set there costs O(n) per frame
(perf audit A20-A29). In every Swift file that declares a View, this counts
these calls inside computed properties (`body` and the getters it reads)
and `-> some View` builder functions:

  .filter  .sorted  .reduce  .firstIndex  .lastIndex  .first(where:
  .last(where:  .contains(where:  .count(where:  .compactMap  .flatMap
  .reversed()  Set(  Dictionary(

Closures inside them (`.task`, `.onChange`, button actions) are counted
too: event work belongs in the view model, which the view calls. `.map` is
not counted because `ForEach(items.map(...))`-style projections of small
fixed lists are common and cheap. Comments and everything from a file's
first `#Preview` are ignored.

Scanned: MapleLibraryUI, MapleEditorUI, MapleCanvasUI and MapleDroneUI. Today's counts
are in tools/render-only-draws-baseline.txt; a file whose count grows fails,
and so does an unlisted file with any. `--shrinks-from OLD` fails when the
baseline itself grew.

Usage: tools/check_render_only_draws.py [--root DIR] [--update-baseline]
                                         [--shrinks-from OLD_BASELINE]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

VIEW_MODULES = Path("src/apple/Packages/MapleEditorUI/Sources")
SCANNED = ("MapleLibraryUI", "MapleEditorUI", "MapleCanvasUI", "MapleDroneUI")
BASELINE = Path("tools/render-only-draws-baseline.txt")

DECLARES_VIEW = re.compile(r"\b(?:struct|extension)\s+\w+[^{\n]*:\s*[^{\n]*\bView\b")
RENDER_PATH = re.compile(
    r"\bvar\s+\w+\s*:\s*[^={\n]+\{"
    r"|\bfunc\s+\w+\s*(?:<[^>\n]*>)?\([^)]*\)\s*->\s*some\s+View\s*\{"
)
COLLECTION_WORK = re.compile(
    r"\.(?:filter|sorted|reduce|firstIndex|lastIndex|compactMap|flatMap)\b"
    r"|\.(?:first|last|contains|count)\(\s*where\s*:"
    r"|\.reversed\(\)"
    r"|(?<![\w.])(?:Set|Dictionary)\("
)
COMMENT = re.compile(r"//.*$", re.MULTILINE)
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)
STRING = re.compile(r'"(?:\\.|[^"\\\n])*"')
PREVIEWS = re.compile(r"^\s*#Preview\b.*", re.MULTILINE | re.DOTALL)


def code_of(text: str) -> str:
    stripped = BLOCK_COMMENT.sub("", COMMENT.sub("", text))
    return STRING.sub('""', PREVIEWS.sub("", stripped))


def render_spans(code: str) -> list[str]:
    found: list[str] = []
    for match in RENDER_PATH.finditer(code):
        depth = 1
        index = match.end()
        while index < len(code) and depth:
            depth += {"{": 1, "}": -1}.get(code[index], 0)
            index += 1
        found.append(code[match.end() : index - 1])
    return found


def count_in(text: str) -> int:
    code = code_of(text)
    if not DECLARES_VIEW.search(code):
        return 0
    return sum(len(COLLECTION_WORK.findall(span)) for span in render_spans(code))


def counts(root: Path) -> dict[str, int]:
    found = {
        path.relative_to(root).as_posix(): count_in(path.read_text(encoding="utf-8"))
        for module in SCANNED
        for path in sorted((root / VIEW_MODULES / module).rglob("*.swift"))
        if not path.name.endswith("+Previews.swift")
    }
    return {name: count for name, count in found.items() if count}


def read_baseline(path: Path) -> dict[str, int]:
    if not path.is_file():
        return {}
    rows = (line.split(maxsplit=1) for line in path.read_text(encoding="utf-8").splitlines())
    return {row[1].strip(): int(row[0]) for row in rows if len(row) == 2 and row[0].isdigit()}


def write_baseline(path: Path, found: dict[str, int]) -> None:
    header = (
        "# O(n) collection calls on SwiftUI's render path "
        "(tools/check_render_only_draws.py).\n"
        "# Counts may only fall. Format: count path.\n"
    )
    rows = "".join(f"{count} {name}\n" for name, count in sorted(found.items()))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(header + rows, encoding="utf-8")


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
    if update_baseline:
        write_baseline(root / BASELINE, found)
        return 0, [f"OK: wrote {len(found)} file(s) to {BASELINE.as_posix()}"]
    known = read_baseline(root / BASELINE)
    grown = growth(known, found)
    raised = growth(read_baseline(shrinks_from), known) if shrinks_from else []
    fallen = sorted(
        f"{name}: {found.get(name, 0)} (baseline {count})"
        for name, count in known.items()
        if found.get(name, 0) < count
    )
    messages = [f"FAIL: collection work in body grew in {row}" for row in grown]
    messages += [f"FAIL: the baseline grew for {row}" for row in raised]
    messages += [f"NOTE: less collection work in body in {row}" for row in fallen]
    if grown or raised:
        messages.append(
            "FAIL: compute derived collections once per input change in the view "
            "model and pass the result in; body only draws (docs/best-practices.md "
            "§ Render only draws)."
        )
        return 1, messages
    messages.append(
        f"OK: no new collection work in body ({sum(found.values())} call(s) in "
        f"{len(found)} file(s), {len(fallen)} below the baseline)"
    )
    return 0, messages


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--update-baseline", action="store_true")
    parser.add_argument("--shrinks-from", type=Path)
    arguments = parser.parse_args()
    code, messages = run(arguments.root, arguments.update_baseline, arguments.shrinks_from)
    for message in messages:
        print(message, file=sys.stderr if message.startswith("FAIL") else sys.stdout)
    return code


if __name__ == "__main__":
    sys.exit(main())
