#!/usr/bin/env python3
"""Keep SwiftUI views out of the Apple app target (#6311).

The app target holds the app entry, the app shell, navigation, deep links, the
settings screen and platform glue. Screens' parts live in the view modules
(MapleCanvasUI, MapleDroneUI, MapleEditorUI, MapleLibraryUI), so another app
can present them by importing a module.

A Swift file in the app target that declares a SwiftUI view, or a view
modifier or a platform view wrapper, must be under one of SHELL_FOLDERS or be
listed in tools/app-target-views-baseline.txt. The baseline is what the app
target holds today and may only shrink: a view file that is not listed fails;
a listed one that is gone is reported so the line can be deleted.

Usage: tools/check_app_target_views.py [--root DIR] [--update-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

APP_TARGET = Path("src/apple/Maple")
BASELINE = Path("tools/app-target-views-baseline.txt")
SHELL_FOLDERS = ("Shell", "Navigation", "Settings")

VIEW_DECLARATION = re.compile(
    r"^\s*(?:[a-z@(]\S*\s+)*(?:struct|final\s+class|class)\s+\w+\s*(?:<[^>]*>)?\s*:"
    r"\s*[^{]*\b(?:View|ViewModifier|NSViewRepresentable|UIViewRepresentable|"
    r"NSViewControllerRepresentable|UIViewControllerRepresentable)\b",
    re.MULTILINE,
)
COMMENT = re.compile(r"//.*$", re.MULTILINE)


def view_files(root: Path) -> set[str]:
    target = root / APP_TARGET
    if not target.is_dir():
        return set()
    return {
        path.relative_to(root).as_posix()
        for path in sorted(target.rglob("*.swift"))
        if not set(path.relative_to(target).parts[:-1]) & set(SHELL_FOLDERS)
        and VIEW_DECLARATION.search(COMMENT.sub("", path.read_text(encoding="utf-8")))
    }


def read_baseline(path: Path) -> set[str]:
    if not path.is_file():
        return set()
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return {line for line in lines if line and not line.startswith("#")}


def write_baseline(path: Path, files: set[str]) -> None:
    header = (
        "# SwiftUI view files still in the Apple app target "
        "(tools/check_app_target_views.py).\n"
        "# This list may only shrink.\n"
    )
    path.write_text(header + "".join(f"{name}\n" for name in sorted(files)), "utf-8")


def run(root: Path, update_baseline: bool = False) -> tuple[int, list[str]]:
    found = view_files(root)
    baseline_path = root / BASELINE
    if update_baseline:
        write_baseline(baseline_path, found)
        return 0, [f"OK: wrote {len(found)} view file(s) to {BASELINE.as_posix()}"]
    known = read_baseline(baseline_path)
    added = sorted(found - known)
    gone = sorted(known - found)
    messages = [f"FAIL: view in the app target: {name}" for name in added]
    messages += [f"NOTE: no longer a view in the app target: {name}" for name in gone]
    if added:
        messages.append(
            f"FAIL: {len(added)} new view file(s) in the app target. Put a screen's "
            "parts in a view module (MapleCanvasUI, MapleDroneUI, MapleEditorUI, "
            "MapleLibraryUI); "
            f"the app shell and navigation go under {', '.join(SHELL_FOLDERS)}. "
            "See docs/apple.md."
        )
        return 1, messages
    messages.append(
        f"OK: no new views in the app target ({len(found & known)} known, {len(gone)} gone)"
    )
    return 0, messages


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parents[1]
    )
    parser.add_argument("--update-baseline", action="store_true")
    arguments = parser.parse_args()
    code, messages = run(arguments.root, arguments.update_baseline)
    for message in messages:
        print(message, file=sys.stderr if message.startswith("FAIL") else sys.stdout)
    return code


if __name__ == "__main__":
    sys.exit(main())
