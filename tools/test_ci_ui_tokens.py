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


tokens = load("check_ui_tokens")

MOLECULE = tokens.DESIGN_SYSTEM / "MapleUIMolecules/Molecules/MuiChip.swift"
EDITOR = tokens.VIEW_MODULES / "MapleEditorUI/ToolDock.swift"


def write(root: Path, relative: Path, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class CountTests(unittest.TestCase):
    def test_literals_named_and_system_colours_are_counted(self):
        text = """
        Color(red: 0.2, green: 0.3, blue: 0.4)
        Color(hue: 0.5, saturation: 1, brightness: 1)
        Color(white: 0.9)
        Color(.sRGB, red: 1, green: 1, blue: 1)
        Color(hex: "#262524")
        Color(proHex: 0x15130F)
        Color.white
        Color.orange
        .stroke(.white, lineWidth: 2)
        .shadow(color: .black.opacity(0.45), radius: 1)
        Color.secondary
        Color.accentColor
        Color(nsColor: .windowBackgroundColor)
        UIColor.white
        """
        self.assertEqual(tokens.count_in(text), 16)

    def test_tokens_theme_clear_and_computed_colours_are_not_counted(self):
        text = """
        MuiTokens.primary
        MapleTokens.textMuted
        ProTokens.accent
        Color.clear
        UIColor.clear
        Color(muiToken: MapleUITokens.border)
        Color(red: stop.r, green: stop.g, blue: stop.b)
        Color(hue: hue / 360.0, saturation: saturation / 100.0, brightness: 1.0)
        palette.white
        style.black
        """
        self.assertEqual(tokens.count_in(text), 0)

    def test_comments_and_previews_are_ignored(self):
        text = """
        // Color.white is the thumb
        let fill = MuiTokens.surface  // was Color.black
        #Preview("Demo") {
          Text("x").background(Color.black)
        }
        """
        self.assertEqual(tokens.count_in(text), 0)


class RatchetTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)

    def baseline(self, text: str) -> None:
        write(self.root, tokens.BASELINE, text)

    def test_a_file_at_its_baseline_passes(self):
        write(self.root, MOLECULE, "Color.white\nColor.black\n")
        self.baseline(f"2 {MOLECULE.as_posix()}\n")

        self.assertEqual(tokens.run(self.root)[0], 0)

    def test_a_count_that_grows_fails(self):
        write(self.root, MOLECULE, "Color.white\nColor.black\nColor.red\n")
        self.baseline(f"2 {MOLECULE.as_posix()}\n")

        code, messages = tokens.run(self.root)

        self.assertEqual(code, 1)
        self.assertIn(
            f"FAIL: hard-coded colours grew in {MOLECULE.as_posix()}: 3 (was 2)",
            messages,
        )

    def test_a_new_file_with_a_hard_coded_colour_fails(self):
        write(self.root, EDITOR, "Color.white\n")
        self.baseline("# header\n")

        code, messages = tokens.run(self.root)

        self.assertEqual(code, 1)
        self.assertIn(
            f"FAIL: hard-coded colours grew in {EDITOR.as_posix()}: 1 (was 0)", messages
        )

    def test_a_count_that_falls_is_reported_and_passes(self):
        write(self.root, MOLECULE, "Color.white\n")
        self.baseline(f"3 {MOLECULE.as_posix()}\n")

        code, messages = tokens.run(self.root)

        self.assertEqual(code, 0)
        self.assertIn(
            f"NOTE: fewer hard-coded colours in {MOLECULE.as_posix()}: 1 (baseline 3)",
            messages,
        )

    def test_token_definitions_the_theme_the_gallery_and_previews_are_not_scanned(self):
        for relative in (
            tokens.DESIGN_SYSTEM / "MapleUIAtoms/DesignTokens.swift",
            tokens.DESIGN_SYSTEM / "MapleUIAtoms/Generated/UITokens.swift",
            tokens.DESIGN_SYSTEM / "MapleUIGallery/AtomsGallery.swift",
            tokens.VIEW_MODULES / "MapleTheme/ProTokens.swift",
            tokens.VIEW_MODULES / "MapleLibraryUI/BrowseGrid+Previews.swift",
        ):
            write(self.root, relative, "Color.white\nColor(proHex: 0x15130F)\n")
        self.baseline("# header\n")

        self.assertEqual(
            tokens.run(self.root),
            (
                0,
                [
                    "OK: no new hard-coded colours (0 in 0 file(s), 0 below the baseline)"
                ],
            ),
        )

    def test_the_baseline_itself_may_not_grow(self):
        write(self.root, MOLECULE, "Color.white\nColor.black\nColor.red\n")
        write(self.root, EDITOR, "Color.white\n")
        self.baseline(f"3 {MOLECULE.as_posix()}\n1 {EDITOR.as_posix()}\n")
        old = self.root / "old-baseline.txt"
        old.write_text(f"2 {MOLECULE.as_posix()}\n", encoding="utf-8")

        code, messages = tokens.run(self.root, shrinks_from=old)

        self.assertEqual(code, 1)
        self.assertIn(
            f"FAIL: the baseline grew for {MOLECULE.as_posix()}: 3 (was 2)", messages
        )
        self.assertIn(
            f"FAIL: the baseline grew for {EDITOR.as_posix()}: 1 (was 0)", messages
        )

    def test_a_baseline_that_only_shrank_passes(self):
        write(self.root, MOLECULE, "Color.white\n")
        self.baseline(f"1 {MOLECULE.as_posix()}\n")
        old = self.root / "old-baseline.txt"
        old.write_text(
            f"2 {MOLECULE.as_posix()}\n1 {EDITOR.as_posix()}\n", encoding="utf-8"
        )

        self.assertEqual(tokens.run(self.root, shrinks_from=old)[0], 0)

    def test_update_baseline_writes_counts_and_totals_group_by_module(self):
        write(self.root, MOLECULE, "Color.white\nColor.black\n")
        write(self.root, EDITOR, "Color.white\n")

        tokens.run(self.root, update_baseline=True)

        self.assertEqual(
            tokens.read_baseline(self.root / tokens.BASELINE),
            {MOLECULE.as_posix(): 2, EDITOR.as_posix(): 1},
        )
        self.assertEqual(
            tokens.totals(tokens.counts(self.root)),
            [
                "MapleEditorUI: 1 in 1 file(s)",
                "MapleUIMolecules: 2 in 1 file(s)",
                "total: 3 in 2 file(s)",
            ],
        )


class RepositoryTests(unittest.TestCase):
    def test_the_tree_matches_its_baseline(self):
        self.assertEqual(tokens.run(TOOLS.parent)[0], 0)


if __name__ == "__main__":
    unittest.main()
