"""Regressions for the tier, UI/core boundary and duplicate-component gates."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

import check_duplicate_components as duplicates
import check_module_layers as layers

UI = layers.SWIFT_UI
CORE = layers.SWIFT_CORE / "MapleCore"
WEB = layers.WEB_UI
APP = duplicates.APP_TARGET


def write(root: Path, relative: Path | str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def run(module, root: Path, *flags: str) -> tuple[int, str]:
    output = io.StringIO()
    with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
        code = module.main(["--root", str(root), *flags])
    return code, output.getvalue()


class TreeCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "tools").mkdir()


class LayerTests(TreeCase):
    def setUp(self):
        super().setUp()
        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiButton.swift",
            "public struct MuiButton: View {}\n",
        )
        write(
            self.root,
            UI / "MapleUIMolecules/Molecules/MuiSearchBar.swift",
            "public struct MuiSearchBar: View { var body: some View { MuiButton() } }\n",
        )

    def test_using_an_earlier_tier_passes(self):
        self.assertEqual(layers.collect(self.root), set())
        self.assertEqual(run(layers, self.root)[0], 0)

    def test_atom_using_a_molecule_fails(self):
        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiBadge.swift",
            "struct MuiBadge: View { let bar: MuiSearchBar }\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {
                f"layer|{(UI / 'MapleUIAtoms/Atoms/MuiBadge.swift').as_posix()}|MuiSearchBar"
            },
        )
        code, output = run(layers, self.root)
        self.assertEqual(code, 1)
        self.assertIn("MuiSearchBar", output)

    def test_template_using_an_organism_fails_but_not_the_reverse(self):
        write(
            self.root,
            UI / "MapleUITemplates/Templates/MuiAppShell.swift",
            "struct MuiAppShell: View { let s: MuiSidebar }\n",
        )
        write(
            self.root,
            UI / "MapleUIOrganisms/Organisms/MuiSidebar.swift",
            "struct MuiSidebar: View { let s: MuiAppShell? }\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {
                f"layer|{(UI / 'MapleUITemplates/Templates/MuiAppShell.swift').as_posix()}|MuiSidebar"
            },
        )

    def test_a_helper_takes_the_tier_of_its_module(self):
        write(
            self.root,
            UI / "MapleUIMolecules/Internal/MuiSearchBarMath.swift",
            "enum MuiSearchBarMath { static let bar = MuiSearchBar.self }\n",
        )
        self.assertEqual(layers.collect(self.root), set())

        write(
            self.root,
            UI / "MapleUIAtoms/Internal/MuiButtonMath.swift",
            "enum MuiButtonMath { static let button = MuiButton.self }\n",
        )
        helper = (UI / "MapleUIAtoms/Internal/MuiButtonMath.swift").as_posix()
        self.assertEqual(layers.collect(self.root), {f"layer|{helper}|MuiButton"})

    def test_level_one_molecule_using_a_level_two_molecule_fails(self):
        write(
            self.root,
            UI / "MapleUIMolecules/MoleculesL2/MuiFilterBar.swift",
            "struct MuiFilterBar: View { let bar: MuiSearchBar }\n",
        )
        self.assertEqual(layers.collect(self.root), set())
        write(
            self.root,
            UI / "MapleUIMolecules/Molecules/MuiChipRow.swift",
            "struct MuiChipRow: View { let bar: MuiFilterBar }\n",
        )
        row = (UI / "MapleUIMolecules/Molecules/MuiChipRow.swift").as_posix()
        self.assertEqual(layers.collect(self.root), {f"layer|{row}|MuiFilterBar"})

    def test_a_page_in_its_flat_module_may_use_an_organism(self):
        write(
            self.root,
            UI / "MapleUIOrganisms/OrganismsB/MuiSidebar.swift",
            "struct MuiSidebar: View {}\n",
        )
        write(
            self.root,
            UI / "MapleUIPages/MuiPageBrowse.swift",
            "struct MuiPageBrowse: View { let s: MuiSidebar }\n",
        )
        self.assertEqual(layers.collect(self.root), set())

    def test_a_mention_in_a_comment_is_not_a_use(self):
        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiBadge.swift",
            "// pairs with MuiSearchBar\nstruct MuiBadge: View {}\n",
        )
        self.assertEqual(layers.collect(self.root), set())

    def test_design_system_importing_the_core_fails(self):
        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiImage.swift",
            "import SwiftUI\nimport MapleCore\nstruct MuiImage: View {}\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {
                f"ui-core|{(UI / 'MapleUIAtoms/Atoms/MuiImage.swift').as_posix()}|MapleCore"
            },
        )

    def test_core_importing_a_ui_framework_fails(self):
        write(
            self.root, CORE / "EditSession.swift", "import Foundation\nimport SwiftUI\n"
        )
        write(
            self.root, CORE / "Crop.swift", "import Foundation\nimport CoreGraphics\n"
        )
        self.assertEqual(
            layers.collect(self.root),
            {f"core-ui|{(CORE / 'EditSession.swift').as_posix()}|SwiftUI"},
        )

    def test_core_module_importing_a_module_beneath_it_passes(self):
        sources = layers.SWIFT_CORE
        write(
            self.root,
            sources / "MapleFormats/SidecarPath.swift",
            "import MapleEditModel\n",
        )
        write(
            self.root,
            sources / "MapleRender/Exports.swift",
            "@_exported import MapleEditModel\n@_exported import MapleFormats\n",
        )
        write(
            self.root,
            sources / "MapleSourceImmich/ImmichSource.swift",
            "import MapleImmichKit\nimport MapleSources\n",
        )
        write(
            self.root,
            sources / "MapleLibrary/BrowseViewModel.swift",
            "import MapleRender\nimport MapleSourcePhotos\nimport MapleSources\n",
        )
        write(
            self.root,
            sources / "MapleCore/ModuleReexports.swift",
            "@_exported import MapleRender\n@_exported import MapleSourceSMB\n",
        )
        self.assertEqual(layers.collect(self.root), set())

    def test_core_module_importing_a_sibling_or_a_module_above_it_fails(self):
        sources = layers.SWIFT_CORE
        offenders = {
            "MapleEditModel/Crop.swift": "MapleFormats",
            "MapleRender/EditSession.swift": "MapleSources",
            "MapleSources/FilesystemSource.swift": "MapleRender",
            "MapleSourceSMB/SMBSource.swift": "MapleSourcePhotos",
            "MapleLibrary/GridFilter.swift": "MapleCore",
            "MapleRender/Session.swift": "MapleLibrary",
            "MapleFormats/AssetRef.swift": "MapleCore",
            "MapleUnlisted/Thing.swift": "MapleEditModel",
        }
        for relative, module in offenders.items():
            write(self.root, sources / relative, f"import {module}\n")
        self.assertEqual(
            layers.collect(self.root),
            {
                f"core-layer|{(sources / relative).as_posix()}|{module}"
                for relative, module in offenders.items()
            },
        )
        code, output = run(layers, self.root)
        self.assertEqual(code, 1)
        self.assertIn("core-layer", output)

    def test_baseline_allows_a_known_core_layer_violation(self):
        relative = layers.SWIFT_CORE / "MapleRender/EditSession.swift"
        write(self.root, relative, "import MapleSources\n")
        write(
            self.root,
            layers.BASELINE,
            f"core-layer|{relative.as_posix()}|MapleSources\n",
        )
        self.assertEqual(run(layers, self.root)[0], 0)

    def test_design_system_importing_a_split_core_module_fails(self):
        write(self.root, UI / "Atoms/MuiBadge.swift", "import MapleEditModel\n")
        self.assertEqual(
            layers.collect(self.root),
            {f"ui-core|{(UI / 'Atoms/MuiBadge.swift').as_posix()}|MapleEditModel"},
        )

    def test_nothing_beneath_the_editor_ui_package_imports_it(self):
        badge = UI / "MapleUIAtoms/Atoms/MuiBadge.swift"
        session = layers.SWIFT_CORE / "MapleRender/EditSession.swift"
        write(self.root, badge, "import MapleTheme\n")
        write(self.root, session, "import MapleEditorUI\n")
        self.assertEqual(
            layers.collect(self.root),
            {
                f"ui-editor|{badge.as_posix()}|MapleTheme",
                f"core-ui|{session.as_posix()}|MapleEditorUI",
            },
        )
        self.assertEqual(run(layers, self.root)[0], 1)

    def test_editor_ui_package_may_import_the_design_system_and_core_but_not_the_app(
        self,
    ):
        dock = layers.EDITOR_UI / "MapleEditorUI/ToolDock.swift"
        write(
            self.root, dock, "import MapleRender\nimport MapleTheme\nimport MapleUI\n"
        )
        self.assertEqual(layers.collect(self.root), set())

        write(self.root, dock, "import Maple\nimport MapleUI\n")
        self.assertEqual(
            layers.collect(self.root), {f"editor-app|{dock.as_posix()}|Maple"}
        )

    def test_the_editor_and_the_library_views_do_not_import_each_other(self):
        grid = layers.EDITOR_UI / "MapleLibraryUI/BrowseGrid.swift"
        dock = layers.EDITOR_UI / "MapleEditorUI/ToolDock.swift"
        canvas = layers.EDITOR_UI / "MapleCanvasUI/CanvasZoomHost.swift"
        write(
            self.root,
            grid,
            "import MapleCanvasUI\nimport MapleEditorUI\nimport MapleTheme\n",
        )
        write(self.root, dock, "import MapleCanvasUI\nimport MapleLibraryUI\n")
        write(self.root, canvas, "import MapleTheme\nimport MapleEditorUI\n")

        self.assertEqual(
            layers.collect(self.root),
            {
                f"view-layer|{grid.as_posix()}|MapleEditorUI",
                f"view-layer|{dock.as_posix()}|MapleLibraryUI",
                f"view-layer|{canvas.as_posix()}|MapleEditorUI",
            },
        )

    def test_shared_modules_hold_no_app_shell_or_navigation_container(self):
        panel = layers.EDITOR_UI / "MapleEditorUI/ToneCurveSection.swift"
        write(
            self.root,
            panel,
            "struct ToneCurveSection: View { var body: some View { VStack {} } }\n",
        )
        self.assertEqual(layers.collect(self.root), set())

        sheet = layers.EDITOR_UI / "MapleEditorUI/ExportSheet.swift"
        shell = UI / "MapleUITemplates/Templates/MuiAppShell.swift"
        app = UI / "MapleUIPages/MuiDemoApp.swift"
        write(
            self.root,
            sheet,
            "struct PeoplePickerSheet: View { var body: some View { NavigationStack {} } }\n",
        )
        write(
            self.root,
            shell,
            "struct MuiAppShell: View { var body: some View { TabView {} } }\n",
        )
        write(
            self.root,
            app,
            "@main struct MuiDemoApp: App { var body: some Scene { WindowGroup {} } }\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {
                f"shell|{sheet.as_posix()}|NavigationStack",
                f"shell|{shell.as_posix()}|TabView",
                f"shell|{app.as_posix()}|@main",
                f"shell|{app.as_posix()}|App",
                f"shell|{app.as_posix()}|WindowGroup",
            },
        )
        self.assertEqual(run(layers, self.root)[0], 1)

    def test_a_navigation_container_named_in_a_comment_is_not_a_use(self):
        panel = layers.EDITOR_UI / "MapleEditorUI/ToneCurveSection.swift"
        write(
            self.root,
            panel,
            "// The host wraps this in a NavigationStack.\nstruct ToneCurveSection: View {}\n",
        )
        self.assertEqual(layers.collect(self.root), set())

    def test_a_file_listed_as_a_shell_exception_passes(self):
        sheet = layers.EDITOR_UI / "MapleEditorUI/PeoplePickerSheet.swift"
        write(
            self.root,
            sheet,
            "struct PeoplePickerSheet: View { var body: some View { NavigationStack {} } }\n",
        )
        self.assertIn("MapleEditorUI/PeoplePickerSheet.swift", layers.SHELL_EXCEPTIONS)
        self.assertEqual(layers.collect(self.root), set())

    def test_web_tiers_follow_the_apple_component_of_the_same_name(self):
        write(
            self.root,
            WEB / "button/mui-button.component.ts",
            "import { X } from '../search-bar/x';\n",
        )
        write(
            self.root,
            WEB / "search-bar/mui-search-bar.component.ts",
            "import { B } from '../button/b';\n",
        )
        write(
            self.root,
            WEB / "button/mui-button.component.spec.ts",
            "import { X } from '../search-bar/x';\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {f"layer|{(WEB / 'button/mui-button.component.ts').as_posix()}|search-bar"},
        )

    def test_web_directory_without_a_tier_fails(self):
        write(self.root, WEB / "mystery/mui-mystery.component.ts", "")
        self.assertEqual(
            layers.collect(self.root), {f"unclassified|{(WEB / 'mystery').as_posix()}|"}
        )

    def test_web_tiers_come_from_the_catalog_when_apple_has_no_such_component(self):
        write(
            self.root,
            layers.CATALOG,
            "## 1. Atoms\n\n| Component | Web |\n| --- | :-: |\n| Status Text | ✓ |\n\n"
            "## 5. Organisms\n\n| Component | Web |\n| --- | :-: |\n| Backup Monitor | ✓ |\n\n"
            "## Totals\n\n| Tier | Web |\n| --- | --- |\n| Atoms | 1 |\n",
        )
        write(
            self.root,
            WEB / "status-text/mui-status-text.component.ts",
            "import { M } from '../backup-monitor/m';\n",
        )
        write(
            self.root,
            WEB / "backup-monitor/mui-backup-monitor.component.ts",
            "import { S } from '../status-text/s';\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {
                f"layer|{(WEB / 'status-text/mui-status-text.component.ts').as_posix()}|backup-monitor"
            },
        )

    def test_a_page_named_like_an_organism_does_not_change_the_organism_tier(self):
        write(
            self.root,
            layers.CATALOG,
            "## 5. Organisms\n\n| Component | Web |\n| --- | :-: |\n| Chat | ✓ |\n\n"
            "## 6. Pages\n\n| Component | Web |\n| --- | :-: |\n| Chat | ✓ |\n",
        )
        write(
            self.root,
            WEB / "chat/mui-chat.component.ts",
            "import { P } from '../pages/chat/mui-page-chat.component';\n",
        )
        write(
            self.root,
            WEB / "pages/chat/mui-page-chat.component.ts",
            "import { C } from '../../chat/mui-chat.component';\n",
        )
        self.assertEqual(
            layers.collect(self.root),
            {f"layer|{(WEB / 'chat/mui-chat.component.ts').as_posix()}|pages"},
        )

    def test_component_names_map_to_web_directories(self):
        cases = {
            "Pad2D": "pad-2d",
            "FrameTimeHUD": "frame-time-hud",
            "QrCode": "qr-code",
            "Button": "button",
        }
        for name, directory in cases.items():
            self.assertEqual(layers.kebab(name), directory)

    def test_baseline_allows_known_violations_and_reports_fixed_ones(self):
        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiBadge.swift",
            "struct MuiBadge: View { let bar: MuiSearchBar }\n",
        )
        self.assertEqual(run(layers, self.root, "--update-baseline")[0], 0)
        self.assertEqual(run(layers, self.root)[0], 0)

        write(
            self.root,
            UI / "MapleUIAtoms/Atoms/MuiBadge.swift",
            "struct MuiBadge: View {}\n",
        )
        code, output = run(layers, self.root)
        self.assertEqual(code, 0)
        self.assertIn("no longer violated", output)


class DuplicateTests(TreeCase):
    def setUp(self):
        super().setUp()
        write(
            self.root,
            UI / "MapleUIOrganisms/Organisms/MuiToneCurvePanel.swift",
            "public struct MuiToneCurvePanel: View {}\n",
        )

    def test_app_view_with_the_same_job_fails(self):
        write(
            self.root,
            APP / "Views/ToneCurveSection.swift",
            "struct ToneCurveSection: View {}\n",
        )
        pair = (
            f"ToneCurveSection@{(APP / 'Views/ToneCurveSection.swift').as_posix()}"
            f"|MuiToneCurvePanel@{(UI / 'MapleUIOrganisms/Organisms/MuiToneCurvePanel.swift').as_posix()}"
        )
        self.assertEqual(duplicates.collect(self.root), {pair})
        self.assertEqual(run(duplicates, self.root)[0], 1)

    def test_editor_ui_view_with_the_same_job_fails(self):
        view = duplicates.EDITOR_UI / "MapleEditorUI/ToneCurveSection.swift"
        write(self.root, view, "public struct ToneCurveSection: View {}\n")
        pair = (
            f"ToneCurveSection@{view.as_posix()}"
            f"|MuiToneCurvePanel@{(UI / 'MapleUIOrganisms/Organisms/MuiToneCurvePanel.swift').as_posix()}"
        )
        self.assertEqual(duplicates.collect(self.root), {pair})
        self.assertEqual(run(duplicates, self.root)[0], 1)

    def test_a_pair_listed_as_not_a_duplicate_passes(self):
        write(
            self.root,
            UI / "MapleUITemplates/Templates/MuiAppShell.swift",
            "public struct MuiAppShell: View {}\n",
        )
        write(self.root, APP / "Views/AppShell.swift", "struct AppShell: View {}\n")
        self.assertIn(("AppShell", "MuiAppShell"), duplicates.NOT_DUPLICATES)
        self.assertEqual(duplicates.collect(self.root), set())
        self.assertEqual(run(duplicates, self.root)[0], 0)

    def test_different_jobs_and_non_views_pass(self):
        write(
            self.root,
            APP / "Views/ToneCurvePlot.swift",
            "struct ToneCurvePlot: View {}\n",
        )
        write(
            self.root, APP / "Views/ToneCurve.swift", "struct ToneCurve: Equatable {}\n"
        )
        self.assertEqual(duplicates.collect(self.root), set())
        self.assertEqual(run(duplicates, self.root)[0], 0)

    def test_gallery_specimens_are_not_components(self):
        write(
            self.root,
            UI / "MapleUIGallery/SettingsGallery.swift",
            "struct SettingsView: View {}\n",
        )
        write(
            self.root,
            APP / "Views/SettingsView.swift",
            "struct SettingsView: View {}\n",
        )
        self.assertEqual(duplicates.collect(self.root), set())

    def test_baseline_allows_known_pairs_and_reports_removed_ones(self):
        write(
            self.root,
            APP / "Views/ToneCurveSection.swift",
            "struct ToneCurveSection: View {}\n",
        )
        self.assertEqual(run(duplicates, self.root, "--update-baseline")[0], 0)
        self.assertEqual(run(duplicates, self.root)[0], 0)

        (self.root / APP / "Views/ToneCurveSection.swift").unlink()
        code, output = run(duplicates, self.root)
        self.assertEqual(code, 0)
        self.assertIn("no longer duplicated", output)


class RepositoryTests(unittest.TestCase):
    def test_the_tree_matches_its_baselines(self):
        root = Path(layers.__file__).resolve().parent.parent
        self.assertEqual(run(layers, root)[0], 0)
        self.assertEqual(run(duplicates, root)[0], 0)


if __name__ == "__main__":
    unittest.main()
