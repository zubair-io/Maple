#!/usr/bin/env python3
"""Keep unreachable source out of the web libraries (#6330).

Every non-test TypeScript file in `src/web/projects/maple-common/src/lib` must
be reachable from an entry point: the Hosted app (`projects/maple-syrup`), the
e2e suites, the workspace scripts, the repo tools that import web sources, or a
test of a file that is itself reachable. Code that only an app outside this
repository used does not stay here.

How reach is followed:

- relative `import`/`export ... from`, dynamic `import()` and
  `new URL(..., import.meta.url)`;
- a named import from a library alias (`@maple-common`, `@maple-ui` and their
  secondary entry points) reaches the files that declare those names, not the
  whole entry point; a namespace or side-effect import reaches every file the
  entry point exports;
- a spec or story is an entry point only when it tests reachable code: every
  file it imports from its own folder is reachable, or is a test helper
  (`*.test-helpers.ts`, `*.test-support.ts`, `*test-files.ts`, a `testing/`
  folder) that itself meets that condition; or it imports nothing from its
  own folder and everything it imports is reachable. A dead file is not kept
  alive by its own test.

Files under `lib/generated/` are codegen output. The codegen drift check holds
them to their Rust source, so they count as reached.

`maple-ui` is a library other apps import, so its files are not required to be
reached here; they are only followed.

Usage: tools/check_web_reachability.py [--root DIR] [--list]
"""

from __future__ import annotations

import argparse
import json
import posixpath
import re
import sys
from pathlib import Path

WEB = Path("src/web")
CHECKED = WEB / "projects/maple-common/src/lib"
LIBRARY_ROOTS = (WEB / "projects/maple-common/src", WEB / "projects/maple-ui/src")
ENTRY_FOLDERS = (
    WEB / "projects/maple-syrup/src",
    WEB / "e2e",
    WEB / "scripts",
    Path("tools"),
    Path("src/android/scripts"),
)
SOURCE_SUFFIXES = (".ts", ".mjs")
TEST_SUFFIXES = (".spec.ts", ".stories.ts")
GENERATED = re.compile(r"/raw-pipeline/pkg/")
CODEGEN_OUTPUT = re.compile(r"/lib/generated/")
TEST_HELPER = re.compile(r"(test-support|test-helpers|test-files)\.ts$|/testing/")

SPECIFIER = re.compile(
    r"""(?:\bfrom\s*|\bimport\s*\(?\s*|\bnew\s+URL\s*\(\s*)(['"])([^'"\n]+)\1"""
)
NAMED = re.compile(
    r"""(?:import|export)\s+(?:type\s+)?\{([^}]*)\}\s*from\s*(['"])([^'"\n]+)\2""", re.DOTALL
)
DECLARED = re.compile(
    r"^export\s+(?:default\s+)?(?:abstract\s+)?(?:declare\s+)?(?:async\s+)?"
    r"(?:class|const|function\*?|interface|type|enum|let)\s+(\w+)",
    re.MULTILINE,
)


def without_comments(text: str) -> str:
    """Drop `//` and `/* */` comments, leaving string and template literals whole."""
    out: list[str] = []
    index, length = 0, len(text)
    while index < length:
        char = text[index]
        pair = text[index : index + 2]
        if char in "'\"`":
            end = index + 1
            while end < length and text[end] != char:
                end += 2 if text[end] == "\\" else 1
            out.append(text[index : end + 1])
            index = end + 1
        elif pair == "//":
            end = text.find("\n", index)
            index = length if end == -1 else end
        elif pair == "/*":
            end = text.find("*/", index + 2)
            index = length if end == -1 else end + 2
        else:
            out.append(char)
            index += 1
    return "".join(out)


def is_test(path: str) -> bool:
    return path.endswith(TEST_SUFFIXES)


class Workspace:
    def __init__(self, root: Path) -> None:
        self.root = root
        self.text: dict[str, str] = {}
        for folder in (*LIBRARY_ROOTS, *ENTRY_FOLDERS):
            base = root / folder
            if not base.is_dir():
                continue
            for path in base.rglob("*"):
                relative = path.relative_to(root).as_posix()
                if (
                    path.suffix in (".ts", ".mjs")
                    and path.is_file()
                    and "node_modules" not in path.parts
                    and not GENERATED.search(relative)
                ):
                    raw = path.read_text(encoding="utf-8")
                    self.text[relative] = without_comments(raw)
        self.aliases = self.read_aliases()
        self.declared_in: dict[str, dict[str, set[str]]] = {
            entry: self.names_of(entry) for entry in set(self.aliases.values())
        }

    def read_aliases(self) -> dict[str, str]:
        tsconfig = self.root / WEB / "tsconfig.json"
        if not tsconfig.is_file():
            return {}
        data = json.loads(without_comments(tsconfig.read_text(encoding="utf-8")))
        return {
            alias: posixpath.normpath((WEB / targets[0]).as_posix())
            for alias, targets in data.get("compilerOptions", {}).get("paths", {}).items()
        }

    def resolve(self, importer: str, specifier: str) -> str | None:
        base = posixpath.normpath(posixpath.join(posixpath.dirname(importer), specifier))
        candidates = (base, f"{base}.ts", f"{base}/index.ts", re.sub(r"\.js$", ".ts", base))
        return next((candidate for candidate in candidates if candidate in self.text), None)

    def exported_files(self, entry: str, seen: frozenset[str] = frozenset()) -> set[str]:
        if entry in seen or entry not in self.text:
            return set()
        files = {entry}
        for _, specifier in re.findall(
            r"""export\s+(?:type\s+)?(?:\*|\{[^}]*\})\s*from\s*(['"])(\.[^'"\n]+)\1""",
            self.text[entry],
            re.DOTALL,
        ):
            target = self.resolve(entry, specifier)
            if target:
                files |= self.exported_files(target, seen | {entry})
        return files

    def names_of(self, entry: str) -> dict[str, set[str]]:
        names: dict[str, set[str]] = {}
        for file in self.exported_files(entry):
            for name in DECLARED.findall(self.text[file]):
                names.setdefault(name, set()).add(file)
        return names

    def imports(self, file: str) -> set[str]:
        text = self.text[file]
        found: set[str] = set()
        named_from_alias: set[str] = set()
        for body, _, specifier in NAMED.findall(text):
            entry = self.aliases.get(specifier)
            if entry is None:
                continue
            named_from_alias.add(specifier)
            for item in body.split(","):
                name = re.sub(r"^\s*type\s+", "", item.strip()).split(" as ")[0].strip()
                found |= self.declared_in[entry].get(name, set())
        for _, specifier in SPECIFIER.findall(text):
            if specifier.startswith("."):
                target = self.resolve(file, specifier)
                if target:
                    found.add(target)
            elif specifier in self.aliases and specifier not in named_from_alias:
                found |= self.exported_files(self.aliases[specifier])
        return found

    def closure(self, seeds: set[str]) -> set[str]:
        reached: set[str] = set()
        pending = list(seeds)
        while pending:
            file = pending.pop()
            if file in reached or file not in self.text:
                continue
            reached.add(file)
            pending.extend(self.imports(file))
        return reached

    def reachable(self) -> set[str]:
        entry_prefixes = tuple(f"{folder.as_posix()}/" for folder in ENTRY_FOLDERS)
        seeds = {
            file
            for file in self.text
            if file.startswith(entry_prefixes) or CODEGEN_OUTPUT.search(file)
        }
        tests = [
            file
            for file in self.text
            if is_test(file) and not file.startswith(entry_prefixes)
        ]
        reached = self.closure(seeds)
        while True:
            adopted = {
                test for test in tests if test not in reached and self.tests_live_code(test, reached)
            }
            if not adopted:
                return reached
            reached |= self.closure(adopted)

    def tests_live_code(self, test: str, reached: set[str]) -> bool:
        """Whether `test` exercises only files that are already reachable.

        Its subject is what it imports from its own folder. Every such file
        must be reachable, or be a test helper whose own imports from the
        folder meet the same condition. A test that imports nothing from its
        own folder counts when everything it does import is reachable.
        """
        folder = posixpath.dirname(test)
        imported = {file for file in self.imports(test) if not is_test(file)}
        beside = {file for file in imported if posixpath.dirname(file) == folder}
        if not beside:
            return imported <= reached
        seen: set[str] = set()
        pending = list(beside)
        while pending:
            file = pending.pop()
            if file in seen or file in reached:
                continue
            seen.add(file)
            if not TEST_HELPER.search(file):
                return False
            pending.extend(
                target
                for target in self.imports(file)
                if posixpath.dirname(target) == folder and not is_test(target)
            )
        return True


def unreachable(root: Path) -> list[str]:
    workspace = Workspace(root)
    reached = workspace.reachable()
    prefix = f"{CHECKED.as_posix()}/"
    return sorted(
        file
        for file in workspace.text
        if file.startswith(prefix) and file not in reached
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--list", action="store_true", help="print the unreachable files only")
    arguments = parser.parse_args()
    dead = unreachable(arguments.root)
    if arguments.list:
        print("\n".join(dead))
        return 0
    for file in dead:
        print(f"FAIL: nothing reaches {file}", file=sys.stderr)
    if dead:
        print(
            f"{len(dead)} file(s) in maple-common that no app, e2e suite, script, tool or "
            "live test reaches. Delete them, or import them from an entry point.",
            file=sys.stderr,
        )
        return 1
    print("OK: every maple-common source file is reachable from an entry point")
    return 0


if __name__ == "__main__":
    sys.exit(main())
