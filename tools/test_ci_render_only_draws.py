"""Contract of the render-only-draws ratchet (#6469)."""

import importlib.util
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("check", TOOLS / "check_render_only_draws.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

CELL = check.VIEW_MODULES / "MapleLibraryUI/Cell.swift"


def write(root: Path, relative: Path, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class CountTests(unittest.TestCase):
    def test_counts_collection_work_on_the_render_path(self):
        text = """
        struct Grid: View {
          var visible: [Item] { items.filter { $0.shown }.sorted() }
          var body: some View {
            let ids = Set(items.map(\\.id))
            if items.contains(where: { $0.flagged }) { Text("x") }
            row(items.reversed())
          }
          func row(_ items: [Item]) -> some View { ForEach(items.compactMap { $0 }) { _ in } }
        }
        """
        self.assertEqual(check.count_in(text), 6)

    def test_ignores_comments_strings_previews_and_non_views(self):
        self.assertEqual(
            check.count_in(
                """
                struct Grid: View {
                  // items.filter { }
                  var body: some View { Text(".sorted() Set(") }
                }
                #Preview { Grid(items: all.filter { $0.ok }) }
                """
            ),
            0,
        )
        self.assertEqual(
            check.count_in("final class Model { var shown: [Int] { all.filter { $0 > 0 } } }"), 0
        )

    def test_map_and_stored_properties_are_not_counted(self):
        text = """
        struct Grid: View {
          let ids = Set<Int>()
          var body: some View { ForEach(items.map(\\.id), id: \\.self) { Text("\\($0)") } }
        }
        """
        self.assertEqual(check.count_in(text), 0)


class RatchetTests(unittest.TestCase):
    def test_growth_fails_and_shrink_notes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write(root, CELL, "struct C: View { var body: some View { a.filter { $0 } } }")
            self.assertEqual(check.run(root, update_baseline=True)[0], 0)
            write(root, CELL, "struct C: View { var body: some View { a.filter{$0}.sorted() } }")
            self.assertEqual(check.run(root)[0], 1)
            write(root, CELL, "struct C: View { var body: some View { a } }")
            code, messages = check.run(root)
            self.assertEqual(code, 0)
            self.assertTrue(any(m.startswith("NOTE") for m in messages))

    def test_a_grown_baseline_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            old = root / "old.txt"
            old.write_text("", encoding="utf-8")
            write(root, CELL, "struct C: View { var body: some View { a.filter { $0 } } }")
            check.run(root, update_baseline=True)
            self.assertEqual(check.run(root, shrinks_from=old)[0], 1)


if __name__ == "__main__":
    unittest.main()
