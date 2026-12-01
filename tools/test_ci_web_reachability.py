"""Tests for tools/check_web_reachability.py."""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "check_web_reachability", Path(__file__).with_name("check_web_reachability.py")
)
reach = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(reach)

WEB = reach.WEB
LIB = reach.CHECKED
PREFIX = LIB.as_posix()
UI = WEB / "projects/maple-ui/src"
APP = WEB / "projects/maple-syrup/src/app"
TSCONFIG = """/* comment */
{
  "compilerOptions": {
    "paths": {
      "@maple-editor": ["./projects/maple-editor/src/public-api.ts"],
      "@maple-ui": ["./projects/maple-ui/src/public-api.ts"],
      "@maple-ui/util": ["./projects/maple-ui/src/util.ts"]
    }
  }
}
"""


def write(root: Path, relative: Path | str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class WebReachabilityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        write(self.root, WEB / "tsconfig.json", TSCONFIG)
        write(
            self.root,
            WEB / "projects/maple-editor/src/public-api.ts",
            "export * from './lib/editor/editor';\n"
            "export * from './lib/api/dead.service';\n"
            "export * from './lib/state/used-by-name';\n",
        )
        write(self.root, LIB / "editor/editor.ts", "export class Editor {}\n")
        write(self.root, LIB / "api/dead.service.ts", "export class DeadService {}\n")
        write(self.root, LIB / "state/used-by-name.ts", "export const usedByName = 1;\n")
        write(self.root, APP / "app.ts", "import { Editor } from '@maple-editor';\n")

    def tearDown(self) -> None:
        self.directory.cleanup()

    def dead(self) -> list[str]:
        return [file.removeprefix(f"{PREFIX}/") for file in reach.unreachable(self.root)]

    def test_a_named_alias_import_reaches_only_the_declaring_file(self) -> None:
        self.assertEqual(self.dead(), ["api/dead.service.ts", "state/used-by-name.ts"])

    def test_relative_imports_are_followed(self) -> None:
        write(self.root, LIB / "editor/editor.ts", "import { usedByName } from '../state/used-by-name';\nexport class Editor {}\n")
        self.assertEqual(self.dead(), ["api/dead.service.ts"])

    def test_a_namespace_import_of_an_alias_reaches_everything_it_exports(self) -> None:
        write(self.root, APP / "all.ts", "import * as common from '@maple-editor';\n")
        self.assertEqual(self.dead(), [])

    def test_dynamic_import_and_worker_url_are_followed(self) -> None:
        write(
            self.root,
            LIB / "editor/editor.ts",
            "export class Editor {}\n"
            "const a = import('../api/dead.service');\n"
            "const w = new Worker(new URL('../state/used-by-name', import.meta.url));\n",
        )
        self.assertEqual(self.dead(), [])

    def test_e2e_scripts_and_tools_are_entry_points(self) -> None:
        write(
            self.root,
            WEB / "e2e/a.spec.ts",
            "import { DeadService } from '../projects/maple-editor/src/lib/api/dead.service';\n",
        )
        write(
            self.root,
            "tools/check.ts",
            "import { usedByName } from '../src/web/projects/maple-editor/src/lib/state/used-by-name';\n",
        )
        self.assertEqual(self.dead(), [])

    def test_a_dead_file_is_not_kept_alive_by_its_own_test(self) -> None:
        write(
            self.root,
            LIB / "api/dead.service.spec.ts",
            "import { DeadService } from './dead.service';\nimport { Editor } from '../editor/editor';\n",
        )
        self.assertEqual(
            self.dead(),
            ["api/dead.service.spec.ts", "api/dead.service.ts", "state/used-by-name.ts"],
        )

    def test_a_test_of_a_live_file_keeps_what_it_needs(self) -> None:
        write(
            self.root,
            LIB / "editor/editor.spec.ts",
            "import { Editor } from './editor';\nimport { usedByName } from '../state/used-by-name';\n",
        )
        self.assertEqual(self.dead(), ["api/dead.service.ts"])

    def test_a_test_reaches_its_subject_through_a_helper_beside_it(self) -> None:
        write(self.root, LIB / "editor/editor.test-support.ts", "export { Editor } from './editor';\n")
        write(
            self.root,
            LIB / "editor/editor.gesture.spec.ts",
            "import { Editor } from './editor.test-support';\n",
        )
        self.assertNotIn("editor/editor.test-support.ts", self.dead())
        self.assertNotIn("editor/editor.gesture.spec.ts", self.dead())

    def test_a_test_with_no_subject_beside_it_needs_all_its_imports_live(self) -> None:
        write(self.root, LIB / "api/live.spec.ts", "import { Editor } from '../editor/editor';\n")
        write(
            self.root,
            LIB / "auth/mixed.spec.ts",
            "import { Editor } from '../editor/editor';\n"
            "import { DeadService } from '../api/dead.service';\n",
        )
        self.assertNotIn("api/live.spec.ts", self.dead())
        self.assertIn("auth/mixed.spec.ts", self.dead())

    def test_codegen_output_counts_as_reached(self) -> None:
        write(self.root, LIB / "generated/table.generated.ts", "export const TABLE = [];\n")
        write(
            self.root,
            LIB / "editor/table.spec.ts",
            "import { TABLE } from '../generated/table.generated';\n",
        )
        self.assertNotIn("generated/table.generated.ts", self.dead())
        self.assertNotIn("editor/table.spec.ts", self.dead())

    def test_an_import_inside_a_comment_reaches_nothing(self) -> None:
        write(
            self.root,
            LIB / "editor/editor.ts",
            "// import { DeadService } from '../api/dead.service';\n"
            "/* import { usedByName } from '../state/used-by-name'; */\n"
            "export class Editor {}\n",
        )
        self.assertEqual(self.dead(), ["api/dead.service.ts", "state/used-by-name.ts"])

    def test_a_comment_marker_inside_a_string_does_not_hide_code(self) -> None:
        write(
            self.root,
            LIB / "editor/editor.ts",
            "const glob = 'src/**/*.ts';\n"
            "import { usedByName } from '../state/used-by-name';\n"
            "const url = 'https://example.test/*/';\n"
            "export class Editor {}\n",
        )
        self.assertEqual(self.dead(), ["api/dead.service.ts"])

    def test_the_design_system_is_followed_but_not_required_to_be_reached(self) -> None:
        write(self.root, UI / "public-api.ts", "export * from './lib/ui/button';\n")
        write(self.root, UI / "util.ts", "export * from './lib/util/idb';\n")
        write(self.root, UI / "lib/ui/button.ts", "export class MuiButton {}\n")
        write(self.root, UI / "lib/ui/unused.ts", "export class MuiUnused {}\n")
        write(self.root, UI / "lib/util/idb.ts", "export const openDb = 1;\n")
        self.assertEqual(self.dead(), ["api/dead.service.ts", "state/used-by-name.ts"])


if __name__ == "__main__":
    unittest.main()
