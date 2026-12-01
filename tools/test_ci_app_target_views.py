import importlib.util
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent


def load(name: str):
    spec = importlib.util.spec_from_file_location(name, TOOLS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


views = load("check_app_target_views")

VIEW = "import SwiftUI\n\nstruct ExportQueue: View {\n  var body: some View { EmptyView() }\n}\n"


def write(root: Path, relative: Path, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class AppTargetViewTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)

    def messages(self):
        return views.run(self.root)

    def test_a_new_view_in_the_app_target_fails(self):
        write(self.root, views.APP_TARGET / "Views/ExportQueue.swift", VIEW)

        code, messages = self.messages()

        self.assertEqual(code, 1)
        self.assertIn(
            "FAIL: view in the app target: src/apple/Maple/Views/ExportQueue.swift",
            messages,
        )

    def test_a_listed_view_passes_and_a_removed_one_is_reported(self):
        listed = "src/apple/Maple/Views/AppShell.swift"
        gone = "src/apple/Maple/Views/BrowseGrid.swift"
        write(self.root, Path(listed), VIEW)
        write(self.root, views.BASELINE, f"# header\n{listed}\n{gone}\n")

        code, messages = self.messages()

        self.assertEqual(code, 0)
        self.assertIn(f"NOTE: no longer a view in the app target: {gone}", messages)

    def test_a_view_under_a_shell_folder_passes(self):
        for folder in views.SHELL_FOLDERS:
            write(self.root, views.APP_TARGET / folder / "Root.swift", VIEW)

        self.assertEqual(self.messages()[0], 0)

    def test_modifiers_and_platform_wrappers_count_as_views(self):
        write(
            self.root,
            views.APP_TARGET / "Views/Glass.swift",
            "struct Glass: ViewModifier {\n}\n",
        )
        write(
            self.root,
            views.APP_TARGET / "Views/Player.swift",
            "struct Player: NSViewRepresentable {\n}\n",
        )

        self.assertEqual(self.messages()[0], 1)
        self.assertEqual(len([m for m in self.messages()[1] if "view in the" in m]), 2)

    def test_a_file_without_a_view_passes(self):
        write(
            self.root,
            views.APP_TARGET / "DeepLinkRouter.swift",
            "import Foundation\n\n// struct Old: View {}\nenum DeepLinkRouter {\n}\n",
        )

        self.assertEqual(self.messages()[0], 0)

    def test_update_baseline_writes_what_is_there(self):
        write(self.root, views.APP_TARGET / "Views/AppShell.swift", VIEW)
        write(self.root, views.BASELINE, "")

        views.run(self.root, update_baseline=True)

        self.assertEqual(
            views.read_baseline(self.root / views.BASELINE),
            {"src/apple/Maple/Views/AppShell.swift"},
        )


if __name__ == "__main__":
    unittest.main()
