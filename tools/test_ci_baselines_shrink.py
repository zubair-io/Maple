"""Tests for tools/check-baselines-shrink.sh."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("check-baselines-shrink.sh")
LAYERS = "tools/module-layers-baseline.txt"
DUPLICATES = "tools/duplicate-components-baseline.txt"
OLD_WEB = "unclassified|src/web/projects/maple-common/src/lib/ui/panorama-edges|"
NEW_WEB = "unclassified|src/web/projects/maple-ui/src/lib/ui/panorama-edges|"


class BaselinesShrinkTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        self.git("init", "-q")
        self.git("config", "user.email", "test@example.test")
        self.git("config", "user.name", "Test")

    def tearDown(self) -> None:
        self.directory.cleanup()

    def git(self, *arguments: str) -> str:
        return subprocess.run(
            ["git", *arguments], cwd=self.root, check=True, capture_output=True, text=True
        ).stdout.strip()

    def commit(self, files: dict[str, str]) -> str:
        for relative, text in files.items():
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "change")
        return self.git("rev-parse", "HEAD")

    def run_check(self, base: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["bash", str(SCRIPT), base], cwd=self.root, capture_output=True, text=True
        )

    def test_an_unchanged_baseline_passes(self) -> None:
        base = self.commit({LAYERS: f"# header\n{OLD_WEB}\n"})
        self.assertEqual(self.run_check(base).returncode, 0)

    def test_a_removed_entry_passes(self) -> None:
        base = self.commit({LAYERS: f"{OLD_WEB}\nlayer|a.swift|B\n"})
        self.commit({LAYERS: f"{OLD_WEB}\n"})
        self.assertEqual(self.run_check(base).returncode, 0)

    def test_the_web_directory_under_its_new_project_is_the_same_entry(self) -> None:
        base = self.commit({LAYERS: f"{OLD_WEB}\n"})
        self.commit({LAYERS: f"{NEW_WEB}\n"})
        self.assertEqual(self.run_check(base).returncode, 0)

    def test_a_new_entry_fails(self) -> None:
        base = self.commit({LAYERS: f"{OLD_WEB}\n"})
        self.commit({LAYERS: f"{NEW_WEB}\nlayer|src/apple/x.swift|MapleUIPages\n"})
        result = self.run_check(base)
        self.assertEqual(result.returncode, 1)
        self.assertIn("layer|src/apple/x.swift|MapleUIPages", result.stderr)

    def test_another_web_directory_is_a_new_entry(self) -> None:
        base = self.commit({LAYERS: f"{OLD_WEB}\n"})
        self.commit(
            {LAYERS: f"{NEW_WEB}\nunclassified|src/web/projects/maple-ui/src/lib/ui/other|\n"}
        )
        result = self.run_check(base)
        self.assertEqual(result.returncode, 1)
        self.assertIn("lib/ui/other", result.stderr)

    def test_a_web_path_outside_the_component_folder_is_a_new_entry(self) -> None:
        base = self.commit({LAYERS: "layer|src/web/projects/maple-common/src/lib/editor/a.ts|x\n"})
        self.commit({LAYERS: "layer|src/web/projects/maple-ui/src/lib/editor/a.ts|x\n"})
        self.assertEqual(self.run_check(base).returncode, 1)

    def test_a_moved_duplicate_pair_is_the_same_entry(self) -> None:
        base = self.commit({DUPLICATES: "MuiA@old/A.swift|EditorA@old/B.swift\n"})
        self.commit({DUPLICATES: "MuiA@new/A.swift|EditorA@new/B.swift\n"})
        self.assertEqual(self.run_check(base).returncode, 0)

    def test_a_new_web_boundary_tie_fails(self) -> None:
        boundary = "tools/web-boundary-baseline.txt"
        base = self.commit({boundary: "a.ts|api/x\n"})
        self.commit({boundary: "a.ts|api/x\nb.ts|auth/auth.service\n"})
        result = self.run_check(base)
        self.assertEqual(result.returncode, 1)
        self.assertIn("b.ts|auth/auth.service", result.stderr)

    def test_a_baseline_that_is_new_on_the_branch_is_skipped(self) -> None:
        base = self.commit({"README.md": "x\n"})
        self.commit({LAYERS: f"{NEW_WEB}\n"})
        self.assertEqual(self.run_check(base).returncode, 0)


if __name__ == "__main__":
    unittest.main()
