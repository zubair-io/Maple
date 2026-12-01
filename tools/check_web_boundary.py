#!/usr/bin/env python3
"""Keep the web editor from growing new ties to the Self Hosted server code (#6329).

`src/web/projects/maple-common/src/lib` holds the editor and, in the folders
named in SERVER_FOLDERS, the HTTP services and browse features that only a
server-backed app uses. A file outside those folders that imports a file
inside one of them is a tie across the boundary.

Each tie is `importer|imported server file`. The ones that exist today are
listed in tools/web-boundary-baseline.txt: they are the injected HTTP services
a later ticket replaces with tokens. The baseline may only shrink: a tie that
is not listed fails; a listed one that is gone is reported so the line can be
deleted.

Relative TypeScript `import`/`export ... from`, dynamic `import()` and
`new URL(..., import.meta.url)` are checked, in spec files too. Comments are
ignored.

Usage: tools/check_web_boundary.py [--root DIR] [--update-baseline]
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from pathlib import Path

LIBRARY = Path("src/web/projects/maple-common/src/lib")
BASELINE = Path("tools/web-boundary-baseline.txt")
SERVER_FOLDERS = frozenset(
    {
        "api",
        "auth",
        "batch-rename",
        "data",
        "drag-move",
        "library",
        "map",
        "network",
        "observability",
        "pano",
        "rename",
        "search",
        "stack",
        "trash",
    }
)

SPECIFIER = re.compile(
    r"""(?:\bfrom\s*|\bimport\s*\(?\s*|\bnew\s+URL\s*\(\s*)(['"])(\.{1,2}/[^'"\n]+)\1"""
)
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)
LINE_COMMENT = re.compile(r"(?<![:'\"])//.*$", re.MULTILINE)


def folder_of(relative_to_library: str) -> str:
    parts = relative_to_library.split("/")
    return parts[0] if len(parts) > 1 else ""


def ties(root: Path) -> set[str]:
    library = root / LIBRARY
    if not library.is_dir():
        return set()
    found = set()
    for path in sorted(library.rglob("*.ts")):
        relative = path.relative_to(library).as_posix()
        if folder_of(relative) in SERVER_FOLDERS:
            continue
        text = LINE_COMMENT.sub("", BLOCK_COMMENT.sub("", path.read_text(encoding="utf-8")))
        for _, specifier in SPECIFIER.findall(text):
            target = posixpath.normpath(posixpath.join(posixpath.dirname(relative), specifier))
            if not target.startswith("..") and folder_of(target) in SERVER_FOLDERS:
                found.add(f"{(LIBRARY / relative).as_posix()}|{target}")
    return found


def read_baseline(path: Path) -> set[str]:
    if not path.is_file():
        return set()
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return {line for line in lines if line and not line.startswith("#")}


def write_baseline(path: Path, found: set[str]) -> None:
    header = (
        "# Imports from the web editor into the Self Hosted server folders "
        "(tools/check_web_boundary.py).\n"
        "# importer|imported server file. This list may only shrink.\n"
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(header + "".join(f"{line}\n" for line in sorted(found)), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--update-baseline", action="store_true")
    arguments = parser.parse_args()
    found = ties(arguments.root)
    baseline_path = arguments.root / BASELINE
    if arguments.update_baseline:
        write_baseline(baseline_path, found)
        print(f"OK: wrote {len(found)} known tie(s) to {BASELINE.as_posix()}")
        return 0
    known = read_baseline(baseline_path)
    new, gone = sorted(found - known), sorted(known - found)
    for line in gone:
        print(f"NOTE: no longer a tie, delete the baseline line: {line}")
    for line in new:
        importer, imported = line.split("|")
        print(f"FAIL: {importer} imports server code: {imported}", file=sys.stderr)
    if new:
        print(
            f"{len(new)} new import(s) from the editor into the server folders. "
            "Move what the editor needs to an editor-side folder, or take it through a token.",
            file=sys.stderr,
        )
        return 1
    print(f"OK: no new editor-to-server imports ({len(found & known)} known, {len(gone)} gone)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
