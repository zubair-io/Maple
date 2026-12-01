#!/usr/bin/env python3
"""Fail when one job has two components (#6299).

A SwiftUI view in the app target or the editor UI package (the app's own views,
src/apple/Packages/MapleEditorUI) duplicates a MapleUI component when the two
names are equal once the `Mui` prefix and a trailing View, Section or Panel are
dropped (`ToneCurveSection` beside `MuiToneCurvePanel`). One of the two has to
go: the app adopts the design-system component, or the design-system copy is
deleted.

Two views that share a name but not a job are listed in NOT_DUPLICATES with the
reason. Known pairs live in tools/duplicate-components-baseline.txt and may only
shrink: a pair that is not listed fails; a listed one that is gone is reported
so the line can be deleted.

Usage: tools/check_duplicate_components.py [--root DIR] [--update-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

DESIGN_SYSTEM = Path("src/apple/Packages/MapleUI/Sources")
APP_TARGET = Path("src/apple/Maple")
EDITOR_UI = Path("src/apple/Packages/MapleEditorUI/Sources")
BASELINE = Path("tools/duplicate-components-baseline.txt")
GALLERY = frozenset({"Gallery", "MapleUIGallery"})

VIEW_DECLARATION = re.compile(
    r"^\s*(?:[a-z@(]\S*\s+)*struct\s+(\w+)\s*(?:<[^>]*>)?\s*:\s*[^{]*\bView\b",
    re.MULTILINE,
)
ROLE_SUFFIX = re.compile(r"(?:View|Section|Panel)$")
NOT_DUPLICATES = {
    ("AppShell", "MuiAppShell"): "the app's whole shell beside a layout template",
    (
        "SettingsView",
        "MuiSettingsSection",
    ): "the settings screen beside one of its sections",
}


def job_name(component: str) -> str:
    return ROLE_SUFFIX.sub("", component.removeprefix("Mui")).lower()


def views_by_job(
    directory: Path, root: Path, skip_folders: frozenset[str] = frozenset()
) -> dict[str, set[str]]:
    views: dict[str, set[str]] = {}
    if not directory.is_dir():
        return views
    for path in sorted(directory.rglob("*.swift")):
        if skip_folders & set(path.relative_to(directory).parts):
            continue
        relative = path.relative_to(root).as_posix()
        for name in VIEW_DECLARATION.findall(path.read_text(encoding="utf-8")):
            views.setdefault(job_name(name), set()).add(f"{name}@{relative}")
    return views


def merged(*jobs: dict[str, set[str]]) -> dict[str, set[str]]:
    return {
        job: set().union(*(views.get(job, set()) for views in jobs))
        for job in set().union(*jobs)
    }


def collect(root: Path) -> set[str]:
    design_system = views_by_job(root / DESIGN_SYSTEM, root, skip_folders=GALLERY)
    app = merged(
        views_by_job(root / APP_TARGET, root), views_by_job(root / EDITOR_UI, root)
    )
    return {
        f"{app_view}|{design_view}"
        for job in design_system.keys() & app.keys()
        for app_view in app[job]
        for design_view in design_system[job]
        if (app_view.split("@")[0], design_view.split("@")[0]) not in NOT_DUPLICATES
    }


def read_baseline(path: Path) -> set[str]:
    if not path.is_file():
        return set()
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return {line for line in lines if line and not line.startswith("#")}


def write_baseline(path: Path, pairs: set[str]) -> None:
    header = (
        "# Known duplicate components (tools/check_duplicate_components.py).\n"
        "# This list may only shrink. Format: AppView@file|MuiView@file.\n"
    )
    path.write_text(
        header + "".join(f"{line}\n" for line in sorted(pairs)), encoding="utf-8"
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parent.parent
    )
    parser.add_argument("--update-baseline", action="store_true")
    arguments = parser.parse_args(argv)

    root = arguments.root.resolve()
    baseline_path = root / BASELINE
    pairs = collect(root)

    if arguments.update_baseline:
        write_baseline(baseline_path, pairs)
        print(f"OK: wrote {len(pairs)} known pair(s) to {BASELINE}")
        return 0

    baseline = read_baseline(baseline_path)
    new = sorted(pairs - baseline)
    fixed = sorted(baseline - pairs)
    for line in fixed:
        print(f"NOTE: no longer duplicated, delete from {BASELINE}: {line}")
    for line in new:
        print(f"FAIL: {line}", file=sys.stderr)
    if new:
        print(
            f"FAIL: {len(new)} new duplicate component(s). Use the MapleUI component, or delete "
            "it and keep the app's.",
            file=sys.stderr,
        )
        return 1
    print(f"OK: no new duplicates ({len(pairs)} known, {len(fixed)} fixed)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
