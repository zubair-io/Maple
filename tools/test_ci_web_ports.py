"""Tests for tools/check_web_ports.py."""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "check_web_ports", Path(__file__).with_name("check_web_ports.py")
)
ports = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ports)

LIB = ports.LIBRARY
TABLE = """# Web

### Ports a server-backed host provides

| Token | Defined in | What |
| --- | --- | --- |
| `PRESET_SERVER` | `editor/presets/preset-server.ts` | Presets |
| `FOLDER_TREE_EXTENSIONS`, `INFO_PANEL_EXTENSION` | `components/tree-extension.ts`, `info/panel-extension.ts` | Additions |

## Next section

| `NOT_A_PORT` | `elsewhere.ts` | outside the port table |
"""


def token(name: str) -> str:
    return f"export const {name} = new InjectionToken<unknown>('{name}');\n"


def write(root: Path, relative: Path | str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class WebPortsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        write(self.root, ports.DOC, TABLE)
        write(self.root, LIB / "lib/editor/presets/preset-server.ts", token("PRESET_SERVER"))
        write(self.root, LIB / "lib/components/tree-extension.ts", token("FOLDER_TREE_EXTENSIONS"))
        write(self.root, LIB / "lib/info/panel-extension.ts", token("INFO_PANEL_EXTENSION"))
        self.export_all()

    def tearDown(self) -> None:
        self.directory.cleanup()

    def export_all(self, without: str = "") -> None:
        files = ["editor/presets/preset-server", "components/tree-extension", "info/panel-extension"]
        write(
            self.root,
            LIB / "public-api.ts",
            "".join(f"export * from './lib/{file}';\n" for file in files if file != without),
        )

    def test_reads_only_the_port_table_and_pairs_tokens_with_files(self) -> None:
        self.assertEqual(
            ports.table_rows(TABLE),
            [
                ("PRESET_SERVER", "editor/presets/preset-server.ts"),
                ("FOLDER_TREE_EXTENSIONS", "components/tree-extension.ts"),
                ("INFO_PANEL_EXTENSION", "info/panel-extension.ts"),
            ],
        )

    def test_every_port_declared_and_exported_passes(self) -> None:
        self.assertEqual(ports.problems(self.root), [])

    def test_a_port_file_missing_from_the_entry_point_fails(self) -> None:
        self.export_all(without="editor/presets/preset-server")
        self.assertEqual(
            ports.problems(self.root),
            ["PRESET_SERVER: the entry point does not export editor/presets/preset-server.ts"],
        )

    def test_a_named_re_export_of_something_else_does_not_count(self) -> None:
        self.export_all(without="info/panel-extension")
        write(
            self.root,
            LIB / "public-api.ts",
            (self.root / LIB / "public-api.ts").read_text(encoding="utf-8")
            + "export type { Other } from './lib/info/panel-extension';\n",
        )
        self.assertEqual(len(ports.problems(self.root)), 1)

    def test_a_table_row_naming_a_missing_file_fails(self) -> None:
        (self.root / LIB / "lib/info/panel-extension.ts").unlink()
        self.assertIn("which does not exist", ports.problems(self.root)[0])

    def test_a_file_that_does_not_declare_the_token_fails(self) -> None:
        write(self.root, LIB / "lib/editor/presets/preset-server.ts", "export const OTHER = 1;\n")
        self.assertEqual(
            ports.problems(self.root),
            [
                "PRESET_SERVER: editor/presets/preset-server.ts does not declare it "
                "as an exported InjectionToken"
            ],
        )

    def test_a_port_heading_with_no_rows_fails(self) -> None:
        write(self.root, ports.DOC, f"{ports.HEADING}\n\nNo table here.\n")
        self.assertEqual(len(ports.problems(self.root)), 1)

    def test_a_tree_without_the_doc_passes(self) -> None:
        (self.root / ports.DOC).unlink()
        self.assertEqual(ports.problems(self.root), [])


if __name__ == "__main__":
    unittest.main()
