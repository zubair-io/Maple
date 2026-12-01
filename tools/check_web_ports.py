#!/usr/bin/env python3
"""Keep the web editor's host ports importable (#6331).

docs/web.md lists, under "Ports a server-backed host provides", the injection
tokens a server-backed app supplies to the editor library and the file each
is defined in. A host can only provide a token it can import, so for every
row this checks that:

- the file exists in the library and declares the token as an exported
  `InjectionToken`;
- the library's entry point (`src/public-api.ts`) exports that file.

A row whose token or file is wrong, or a port file left out of the entry
point, fails.

Usage: tools/check_web_ports.py [--root DIR]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

LIBRARY = Path("src/web/projects/maple-common/src")
DOC = Path("docs/web.md")
HEADING = "### Ports a server-backed host provides"

CODE = re.compile(r"`([^`]+)`")
TOKEN = re.compile(r"^[A-Z][A-Z0-9_]+$")


def table_rows(doc: str) -> list[tuple[str, str]]:
    """(token, file) pairs from the port table; a row may name several."""
    if HEADING not in doc:
        return []
    section = doc.split(HEADING, 1)[1].split("\n#", 1)[0]
    pairs = []
    for line in section.splitlines():
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) < 2:
            continue
        tokens = [name for name in CODE.findall(cells[0]) if TOKEN.match(name)]
        files = [name for name in CODE.findall(cells[1]) if name.endswith(".ts")]
        if not tokens or not files:
            continue
        pairs += [
            (token, files[index] if index < len(files) else files[-1])
            for index, token in enumerate(tokens)
        ]
    return pairs


def problems(root: Path) -> list[str]:
    doc_path = root / DOC
    if not doc_path.is_file():
        return []
    rows = table_rows(doc_path.read_text(encoding="utf-8"))
    entry_path = root / LIBRARY / "public-api.ts"
    entry = entry_path.read_text(encoding="utf-8") if entry_path.is_file() else ""
    exported = set(re.findall(r"""export \* from ['"]\./lib/([^'"]+)['"]""", entry))
    found = []
    for token, file in rows:
        source = root / LIBRARY / "lib" / file
        if not source.is_file():
            found.append(f"{token}: {DOC.as_posix()} names {file}, which does not exist")
            continue
        declares = re.search(
            rf"export const {re.escape(token)}\s*=\s*new InjectionToken\b",
            source.read_text(encoding="utf-8"),
        )
        if not declares:
            found.append(f"{token}: {file} does not declare it as an exported InjectionToken")
        if file.removesuffix(".ts") not in exported:
            found.append(f"{token}: the entry point does not export {file}")
    if HEADING in doc_path.read_text(encoding="utf-8") and not rows:
        found.append(f"{DOC.as_posix()}: the port table has no rows")
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    arguments = parser.parse_args()
    found = problems(arguments.root)
    for line in found:
        print(f"FAIL: {line}", file=sys.stderr)
    if found:
        print(
            f"{len(found)} host port(s) a server-backed app cannot import as documented. "
            "Export the port's file from src/public-api.ts, or correct the table.",
            file=sys.stderr,
        )
        return 1
    count = len(table_rows((arguments.root / DOC).read_text(encoding="utf-8")))
    print(f"OK: all {count} documented host ports are exported from the entry point")
    return 0


if __name__ == "__main__":
    sys.exit(main())
