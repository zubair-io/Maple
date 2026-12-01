#!/usr/bin/env python3
"""Keep the web editor free of server client code (#6329, #6331).

`src/web/projects/maple-editor/src/lib` is the editor. It reaches a server
only through ports (injection tokens a server-backed host provides), so two
things fail here:

- an import into one of SERVER_FOLDERS, the folders that held the Self Hosted
  HTTP services and browse features before they left this repository;
- an import of Angular's HTTP client in a source file. `HttpErrorResponse` is
  allowed: a port implementation may fail with one and the editor reads its
  status. Spec files may use the HTTP testing tools to stand in for a server.

Relative TypeScript `import`/`export ... from`, dynamic `import()` and
`new URL(..., import.meta.url)` are checked, in spec files too. Comments are
ignored. There is no baseline.

Usage: tools/check_web_boundary.py [--root DIR]
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from pathlib import Path

LIBRARY = Path("src/web/projects/maple-editor/src/lib")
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
HTTP_IMPORT = re.compile(
    r"""import\s+(type\s+)?\{([^}]*)\}\s*from\s*['"]@angular/common/http['"]""", re.DOTALL
)
ALLOWED_HTTP_NAMES = frozenset({"HttpErrorResponse"})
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
        if not relative.endswith(".spec.ts"):
            for type_only, names in HTTP_IMPORT.findall(text):
                imported = {
                    re.sub(r"^type\s+", "", name.strip()).split(" as ")[0].strip()
                    for name in names.split(",")
                    if name.strip()
                }
                found |= {
                    f"{(LIBRARY / relative).as_posix()}|@angular/common/http {name}"
                    for name in imported - ALLOWED_HTTP_NAMES
                    if not type_only
                }
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    arguments = parser.parse_args()
    found = sorted(ties(arguments.root))
    for line in found:
        importer, imported = line.split("|")
        print(f"FAIL: {importer} imports server client code: {imported}", file=sys.stderr)
    if found:
        print(
            f"{len(found)} import(s) of server client code in the editor library. "
            "Take what the editor needs through a port a server-backed host provides.",
            file=sys.stderr,
        )
        return 1
    print("OK: the editor library imports no server folder and no HTTP client")
    return 0


if __name__ == "__main__":
    sys.exit(main())
