"""Swift (macOS runner) job selection: Apple inputs and shared fixtures."""

import unittest

import ci_changes as ci


class SwiftSelectionTests(unittest.TestCase):
    """macOS runners are the CI bottleneck; Swift jobs run only when Swift can be affected."""

    def swift(self, *paths):
        return ci.classify_paths(list(paths))[0]["swift"]

    def test_runtime_package_diff_skips_swift(self):
        for path in (
            "src/maple/package.json",
            "src/maple/src/index.ts",
            "src/maple/test/metadata.test.ts",
        ):
            with self.subTest(path=path):
                self.assertFalse(self.swift(path))

    def test_shared_fixture_diff_runs_swift(self):
        for path in (
            "test-fixtures/file-operations/cases.json",
            "test-fixtures/xmp-namespaces/namespaces.xmp",
            "test-fixtures/export-recipes/interchange-cases.json",
            "test-fixtures/local-adjustments/mask.json",
            ".github/swift-regressions/run.txt",
            ".github/swift-regressions/excluded.txt",
            "docs/design/maple-ui/apple-icon-inventory.json",
        ):
            with self.subTest(path=path):
                self.assertTrue(self.swift(path))

    def test_swift_regression_lists_select_only_swift(self):
        for path in sorted(ci.SWIFT_REGRESSION_LISTS):
            with self.subTest(path=path):
                outputs, _ = ci.classify_paths([path])
                self.assertEqual(
                    {key for key, value in outputs.items() if value}, {"swift"}
                )

    def test_swift_regression_lists_keep_other_selections(self):
        outputs, _ = ci.classify_paths(
            [
                ".github/swift-regressions/run.txt",
                "src/windows/Maple.WinUI/App.xaml.cs",
                "src/android/app/build.gradle.kts",
            ]
        )
        self.assertEqual(
            {key for key, value in outputs.items() if value},
            {"swift", "windows", "android"},
        )

    def test_other_github_paths_still_select_everything(self):
        for path in (
            ".github/swift-regressions/other.txt",
            ".github/swift-regressions/run.txt.bak",
            ".github/swift-regressions/nested/run.txt",
            ".github/CODEOWNERS",
            ".github/dependabot.yml",
            ".github/actions/setup/action.yml",
        ):
            with self.subTest(path=path):
                self.assertEqual(set(ci.dependencies(path)), set(ci.ALL))

    def test_apple_workflow_edit_runs_swift_and_the_release_validation(self):
        self.assertEqual(
            set(ci.dependencies(".github/workflows/apple.yml")),
            {"swift", "ci", "release"},
        )

    def test_native_core_diff_runs_swift(self):
        for path in (
            "src/raw-pipeline/raw-ffi/src/lib.rs",
            "src/raw-pipeline/raw-core/src/color/mod.rs",
            "src/raw-pipeline/Cargo.lock",
        ):
            with self.subTest(path=path):
                self.assertTrue(self.swift(path))

    def test_apple_source_and_recipe_interchange_inputs_run_swift(self):
        for path in (
            "src/apple/Maple/App.swift",
            "src/apple/Packages/MapleCore/Sources/MapleCore/Foo.swift",
            "src/apple/Packages/MapleUI/Sources/MapleUIAtoms/Resources/font.ttf",
            "src/apple/Packages/MapleEditorUI/Sources/MapleEditorUI/ToolDock.swift",
            "src/apple/Maple.xcodeproj/project.pbxproj",
            "src/web/package.json",
            "src/web/bun.lock",
            "src/web/e2e/recipe-interchange/spec.ts",
            "src/web/playwright.recipe-interchange.config.ts",
            "src/web/projects/maple-common/src/lib/export/export-recipe-store.ts",
            "src/web/projects/maple-common/src/lib/generated/export-recipe.generated.ts",
            "src/scripts/test_export_recipe_interchange.sh",
            "tools/check-swift-regressions-coverage.py",
            ".github/workflows/apple.yml",
        ):
            with self.subTest(path=path):
                self.assertTrue(self.swift(path))

    def test_docs_metadata_and_unrelated_consumers_skip_swift(self):
        for path in (
            "docs/features.md",
            "docs/testing.md",
            "docs/design/maple-ui/components/slider.md",
            "README.md",
            "src/web/projects/maple-syrup/src/main.ts",
            "src/windows/Maple.WinUI/App.xaml.cs",
            "src/android/app/build.gradle.kts",
            "tools/release_handoff.py",
        ):
            with self.subTest(path=path):
                self.assertFalse(self.swift(path))

    def test_mixed_diff_runs_swift_when_any_path_needs_it(self):
        self.assertTrue(
            self.swift("src/maple/src/index.ts", "src/apple/Maple/App.swift")
        )

    def test_uncertain_events_still_run_swift(self):
        self.assertTrue(ci.classify_paths([])[0]["swift"])
        self.assertTrue(self.swift("some/new/domain.txt"))
        self.assertTrue(ci.select("workflow_dispatch", {})[0]["swift"])
        self.assertTrue(
            ci.select(
                "pull_request",
                {"pull_request": {"head": {"ref": "release/next-v1.2.3"}}},
            )[0]["swift"]
        )


if __name__ == "__main__":
    unittest.main()
