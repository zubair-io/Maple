"""Tests for tools/check_web_boundary.py."""

from __future__ import annotations

import contextlib
import importlib.util
import io
import sys
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "check_web_boundary", Path(__file__).with_name("check_web_boundary.py")
)
boundary = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(boundary)

LIB = boundary.LIBRARY
PREFIX = LIB.as_posix()


def write(root: Path, relative: Path | str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class WebBoundaryTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)

    def tearDown(self) -> None:
        self.directory.cleanup()

    def run_main(self, *arguments: str) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        argv = sys.argv
        sys.argv = ["check_web_boundary.py", "--root", str(self.root), *arguments]
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = boundary.main()
        finally:
            sys.argv = argv
        return code, out.getvalue(), err.getvalue()

    def test_editor_importing_editor_passes(self) -> None:
        write(self.root, LIB / "editor/a.ts", "import { parse } from '../addressing/maple-address';\n")
        write(self.root, LIB / "state/b.ts", "import { T } from '../workspace/server-api.types';\n")
        self.assertEqual(boundary.ties(self.root), set())

    def test_editor_importing_a_server_service_is_a_tie(self) -> None:
        write(
            self.root,
            LIB / "state/library-fetch.service.ts",
            "import { AuthService } from '../auth/auth.service';\n",
        )
        self.assertEqual(
            boundary.ties(self.root),
            {f"{PREFIX}/state/library-fetch.service.ts|auth/auth.service"},
        )

    def test_nested_importer_and_multi_line_import(self) -> None:
        write(
            self.root,
            LIB / "components/folder-tree/x.ts",
            "import {\n  A,\n  B,\n} from '../../api/bun-api-backend.service';\n",
        )
        self.assertEqual(
            boundary.ties(self.root),
            {f"{PREFIX}/components/folder-tree/x.ts|api/bun-api-backend.service"},
        )

    def test_type_import_dynamic_import_and_re_export_are_ties(self) -> None:
        write(
            self.root,
            LIB / "editor/a.ts",
            "import type { X } from '../api/search.service';\n"
            "export { Y } from '../trash/trash.service';\n"
            "const m = import('../pano/pano-dialog.component');\n",
        )
        self.assertEqual(len(boundary.ties(self.root)), 3)

    def test_spec_files_are_checked(self) -> None:
        write(self.root, LIB / "editor/a.spec.ts", "import { S } from '../api/search.service';\n")
        self.assertEqual(len(boundary.ties(self.root)), 1)

    def test_a_file_at_the_library_root_is_editor_side(self) -> None:
        write(self.root, LIB / "maple-editor.ts", "import { S } from './api/search.service';\n")
        self.assertEqual(len(boundary.ties(self.root)), 1)

    def test_server_code_may_import_anything(self) -> None:
        write(
            self.root,
            LIB / "api/bun-api-backend.service.ts",
            "import { AuthService } from '../auth/auth.service';\n"
            "import { parse } from '../addressing/maple-address';\n",
        )
        self.assertEqual(boundary.ties(self.root), set())

    def test_a_folder_that_only_shares_a_prefix_is_not_server_code(self) -> None:
        write(self.root, LIB / "editor/a.ts", "import { x } from '../api-types/x';\n")
        self.assertEqual(boundary.ties(self.root), set())

    def test_comments_and_packages_are_ignored(self) -> None:
        write(
            self.root,
            LIB / "editor/a.ts",
            "// import { S } from '../api/search.service';\n"
            "/* import { S } from '../api/search.service'; */\n"
            "import { firstValueFrom } from 'rxjs';\n",
        )
        self.assertEqual(boundary.ties(self.root), set())

    def test_a_tie_fails_the_check(self) -> None:
        write(self.root, LIB / "state/b.ts", "import { A } from '../auth/auth.service';\n")
        code, _, err = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("state/b.ts imports server client code: auth/auth.service", err)

    def test_the_http_client_in_a_source_file_is_a_tie(self) -> None:
        write(
            self.root,
            LIB / "editor/presets.service.ts",
            "import { HttpClient, HttpParams } from '@angular/common/http';\n",
        )
        self.assertEqual(
            boundary.ties(self.root),
            {
                f"{PREFIX}/editor/presets.service.ts|@angular/common/http HttpClient",
                f"{PREFIX}/editor/presets.service.ts|@angular/common/http HttpParams",
            },
        )

    def test_the_http_error_type_is_allowed(self) -> None:
        write(
            self.root,
            LIB / "state/a.ts",
            "import { HttpErrorResponse } from '@angular/common/http';\n"
            "import type { HttpClient } from '@angular/common/http';\n",
        )
        self.assertEqual(boundary.ties(self.root), set())

    def test_a_spec_may_stand_in_for_a_server_with_the_http_testing_tools(self) -> None:
        write(
            self.root,
            LIB / "state/a.spec.ts",
            "import { HttpClient, provideHttpClient } from '@angular/common/http';\n"
            "import { provideHttpClientTesting } from '@angular/common/http/testing';\n",
        )
        self.assertEqual(boundary.ties(self.root), set())

    def test_a_tree_without_the_library_passes(self) -> None:
        self.assertEqual(self.run_main()[0], 0)


if __name__ == "__main__":
    unittest.main()
