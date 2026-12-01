"""Tests for tools/check_web_layers.py."""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "check_web_layers", Path(__file__).with_name("check_web_layers.py")
)
layers = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(layers)

UI = layers.PROJECTS / "maple-ui" / "src/lib"


def write(root: Path, relative: Path | str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class WebLayersTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)

    def tearDown(self) -> None:
        self.directory.cleanup()

    def found(self) -> list[str]:
        return layers.violations(self.root)

    def test_imports_inside_the_design_system_pass(self) -> None:
        write(
            self.root,
            UI / "ui/button/mui-button.component.ts",
            "import { Component } from '@angular/core';\n"
            "import { MapleIconComponent } from '../../icons/maple-icon.component';\n"
            "export * from '../internal/activation-keydown';\n",
        )
        write(self.root, UI / "tokens.scss", "@use 'generated/ui-tokens';\n@use './fonts';\n")
        self.assertEqual(self.found(), [])

    def test_alias_import_of_the_editor_library_fails(self) -> None:
        write(self.root, UI / "ui/a/a.ts", "import { Asset } from '@maple-common';\n")
        self.assertEqual(
            self.found(),
            ["src/web/projects/maple-ui/src/lib/ui/a/a.ts: imports maple-common (@maple-common)"],
        )

    def test_relative_import_that_leaves_the_project_fails(self) -> None:
        write(
            self.root,
            UI / "ui/a/a.ts",
            "import { x } from '../../../../../maple-common/src/lib/models/asset';\n",
        )
        self.assertEqual(len(self.found()), 1)
        self.assertIn("imports maple-common", self.found()[0])

    def test_import_of_the_hosted_app_fails(self) -> None:
        write(self.root, UI / "a.ts", "export { y } from '../../../maple-syrup/src/app/app';\n")
        self.assertIn("imports maple-syrup", self.found()[0])

    def test_dynamic_import_and_worker_url_fail(self) -> None:
        write(
            self.root,
            UI / "a.ts",
            "const m = import('@maple-common');\n"
            "const w = new URL('../../../maple-common/src/lib/x.worker', import.meta.url);\n",
        )
        self.assertEqual(len(self.found()), 2)

    def test_multi_line_import_fails(self) -> None:
        write(self.root, UI / "a.ts", "import {\n  A,\n  B,\n} from '@maple-common';\n")
        self.assertEqual(len(self.found()), 1)

    def test_spec_files_are_checked(self) -> None:
        write(self.root, UI / "a.spec.ts", "import { A } from '@maple-common';\n")
        self.assertEqual(len(self.found()), 1)

    def test_sass_use_of_the_editor_library_fails(self) -> None:
        write(self.root, UI / "ui/a/a.scss", "@use '../../../../../maple-common/src/lib/x';\n")
        self.assertIn("imports maple-common", self.found()[0])

    def test_comments_are_ignored(self) -> None:
        write(
            self.root,
            UI / "util/typed-storage.ts",
            "// import { TypedStorage } from '@maple-common';\n"
            "/* import { A } from '@maple-common'; */\n"
            "export const url = 'https://example.test/maple-common';\n",
        )
        self.assertEqual(self.found(), [])

    def test_a_package_that_only_shares_the_prefix_passes(self) -> None:
        write(self.root, UI / "a.ts", "import { A } from 'maple-commonplace';\n")
        self.assertEqual(self.found(), [])

    def test_other_projects_may_import_the_design_system(self) -> None:
        write(
            self.root,
            layers.PROJECTS / "maple-common/src/lib/a.ts",
            "import { MuiButtonComponent } from '@maple-ui';\n",
        )
        self.assertEqual(self.found(), [])

    def test_a_tree_without_the_project_passes(self) -> None:
        self.assertEqual(self.found(), [])


if __name__ == "__main__":
    unittest.main()
