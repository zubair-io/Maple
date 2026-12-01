#!/usr/bin/env python3
"""Keep the web design system free of the libraries built on it (#6327).

`src/web/projects/maple-ui` holds the Maple UI components, icons, tokens and
helpers. `maple-common` (the editor and what is left of browse) and
`maple-syrup` (the hosted app) import it by its `@maple-ui` alias. The other
direction is not allowed: a file in maple-ui that imports either of them, by
alias or by a relative path that leaves the project, fails.

TypeScript `import`/`export ... from`, dynamic `import()`, `require()` and
`new URL(..., import.meta.url)` are checked, and so are Sass `@use`,
`@forward` and `@import`. Comments are ignored. There is no baseline.

Usage: tools/check_web_layers.py [--root DIR]
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from pathlib import Path

PROJECTS = Path("src/web/projects")
DESIGN_SYSTEM = "maple-ui"
FORBIDDEN = ("maple-common", "maple-syrup")

TS_SPECIFIER = re.compile(
    r"""(?:\bfrom\s*|\bimport\s*\(?\s*|\brequire\s*\(\s*|\bnew\s+URL\s*\(\s*)(['"])([^'"\n]+)\1"""
)
SASS_SPECIFIER = re.compile(r"""@(?:use|forward|import)\s+(['"])([^'"\n]+)\1""")
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)
LINE_COMMENT = re.compile(r"(?<![:'\"])//.*$", re.MULTILINE)


def without_comments(text: str) -> str:
    return LINE_COMMENT.sub("", BLOCK_COMMENT.sub("", text))


def forbidden_project(relative_file: str, specifier: str) -> str | None:
    bare = specifier.lstrip("@")
    named = next(
        (name for name in FORBIDDEN if bare == name or bare.startswith(f"{name}/")),
        None,
    )
    if named or not specifier.startswith("."):
        return named
    target = posixpath.normpath(
        posixpath.join(posixpath.dirname(relative_file), specifier)
    )
    return next(
        (
            name
            for name in FORBIDDEN
            if target.startswith(f"{(PROJECTS / name).as_posix()}/")
            or target == (PROJECTS / name).as_posix()
        ),
        None,
    )


def violations(root: Path) -> list[str]:
    project = root / PROJECTS / DESIGN_SYSTEM
    if not project.is_dir():
        return []
    found = []
    for path in sorted(project.rglob("*")):
        if path.suffix not in (".ts", ".scss") or "node_modules" in path.parts:
            continue
        relative = path.relative_to(root).as_posix()
        pattern = TS_SPECIFIER if path.suffix == ".ts" else SASS_SPECIFIER
        text = without_comments(path.read_text(encoding="utf-8"))
        found += [
            f"{relative}: imports {name} ({specifier})"
            for specifier in sorted({match[1] for match in pattern.findall(text)})
            for name in [forbidden_project(relative, specifier)]
            if name
        ]
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    arguments = parser.parse_args()
    found = violations(arguments.root)
    for line in found:
        print(f"FAIL: {line}", file=sys.stderr)
    if found:
        print(
            f"{len(found)} import(s) from maple-ui into a library built on it. "
            "Move the shared piece down into maple-ui or pass it in.",
            file=sys.stderr,
        )
        return 1
    print("OK: maple-ui imports nothing from maple-common or maple-syrup")
    return 0


if __name__ == "__main__":
    sys.exit(main())
