"""Whole-diff selection: dependency selector plus raw-pipeline's paths (#5406)."""

import re
import unittest
from pathlib import Path

import yaml

import ci_changes as ci

ROOT = Path(ci.__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github/workflows"
PLATFORM_BUILDS = ("android", "windows")
SELECTOR_GATE = re.compile(r"needs\.changes\.outputs\.(\w+)")
NARROWED_TREES = {
    "src/linux": "src/linux/src/main.rs",
    "src/cloudflare": "src/cloudflare/package.json",
    "src/desktop/scripts": "src/desktop/scripts/verify-native-architecture.ps1",
}

# A browser-editor PR: docs, the Hosted app, the shared library and the
# runtime package the workflow fixture server loads.
WEB_ONLY_PR = (
    "docs/features.md",
    "docs/web.md",
    "src/maple/src/index.ts",
    "src/web/projects/maple-editor/src/lib/xmp/hosted-workflow-writer.service.ts",
    "src/web/projects/maple-syrup/src/app/app.ts",
    "src/web/e2e/workflow/fixture-server.ts",
)
RAW_PIPELINE_RECORDS = (
    "test-fixtures/qualification/synthetic_grey.json",
    "test-fixtures/qualification/color_chart.json",
    "test-fixtures/qualification/grey_adjustments.json",
    "test-fixtures/qualification/grey_dcp.json",
    "test-fixtures/qualification/gpu_chain_parity_lavapipe.json",
    "test-fixtures/qualification/gpu_chain_parity_metal.json",
    "test-fixtures/qualification/lensfun-reference.json",
    "test-fixtures/qualification/lensfun-vs-lcp.json",
)


def github_glob(pattern):
    escaped = re.escape(pattern).replace(r"\*\*", "\0").replace(r"\*", "[^/]*")
    return re.compile(escaped.replace("\0", ".*").replace(r"\?", "[^/]") + r"\Z")


def raw_pipeline_triggered(event, paths):
    """GitHub path filters: patterns apply in order and the last match wins."""
    workflow = yaml.safe_load((ROOT / ".github/workflows/raw-pipeline.yml").read_text())
    patterns = [
        (not pattern.startswith("!"), github_glob(pattern.removeprefix("!")))
        for pattern in workflow[True][event]["paths"]
    ]

    def included(path):
        verdicts = [keep for keep, glob in patterns if glob.match(path)]
        return bool(verdicts) and verdicts[-1]

    return any(included(path) for path in paths)


def selector_gated_jobs():
    for file in sorted(WORKFLOWS.glob("*.yml")):
        for name, job in yaml.safe_load(file.read_text())["jobs"].items():
            gates = set(SELECTOR_GATE.findall(str(job.get("if", ""))))
            if gates:
                yield f"{file.stem}.{name}", gates, str(job)


class PathScenarioTests(unittest.TestCase):
    def selected(self, paths):
        outputs, _ = ci.classify_paths(list(paths))
        return {name for name, value in outputs.items() if value}

    def assert_raw_pipeline(self, paths, expected):
        for event in ("pull_request", "push"):
            with self.subTest(event=event):
                self.assertEqual(raw_pipeline_triggered(event, paths), expected)

    def test_web_only_pr_skips_platform_builds_and_gpu(self):
        selected = self.selected(WEB_ONLY_PR)
        self.assertEqual(selected, {"maple", "web"})
        self.assertFalse(selected & set(PLATFORM_BUILDS))
        self.assertFalse(selected & {"release", "ci", "swift"})
        self.assert_raw_pipeline(WEB_ONLY_PR, False)

    def test_sidecar_contract_records_select_only_their_suite(self):
        cases = {
            "test-fixtures/qualification/sidecar_contract_apple.json": {
                "swift",
                "codegen",
            },
        }
        for path, expected in cases.items():
            with self.subTest(path=path):
                self.assertEqual(self.selected([path]), expected)
                self.assert_raw_pipeline([path], False)

    def test_raw_pipeline_exclusions_match_the_selector_records(self):
        workflow = yaml.safe_load(
            (ROOT / ".github/workflows/raw-pipeline.yml").read_text()
        )
        for event in ("pull_request", "push"):
            with self.subTest(event=event):
                excluded = {
                    pattern.removeprefix("!")
                    for pattern in workflow[True][event]["paths"]
                    if pattern.startswith("!")
                }
                self.assertEqual(excluded, set(ci.SIDECAR_CONTRACT_RECORDS))

    def test_raw_pipeline_change_runs_gpu_and_every_platform_build(self):
        for path in (
            "src/raw-pipeline/raw-gpu/src/shaders/tone.wgsl",
            "src/raw-pipeline/raw-ffi/src/lib.rs",
            "src/raw-pipeline/raw-core/src/color/mod.rs",
        ):
            with self.subTest(path=path):
                self.assertEqual(self.selected([path]), set(ci.BUILDS))
                self.assert_raw_pipeline([path], True)
        mixed = [*WEB_ONLY_PR, "src/raw-pipeline/raw-core/src/lib.rs"]
        self.assertEqual(self.selected(mixed), set(ci.BUILDS))
        self.assert_raw_pipeline(mixed, True)

    def test_raw_pipeline_records_keep_their_gates(self):
        for path in RAW_PIPELINE_RECORDS:
            with self.subTest(path=path):
                self.assertEqual(self.selected([path]), set(ci.BUILDS))
                self.assert_raw_pipeline([path], True)
        unknown = "test-fixtures/qualification/new_suite.json"
        self.assertEqual(self.selected([unknown]), set(ci.BUILDS))
        self.assert_raw_pipeline([unknown], True)

    def test_windows_change_runs_windows_without_gpu(self):
        path = "src/desktop/src/app.rs"
        self.assertEqual(self.selected([path]), {"windows"})
        self.assert_raw_pipeline([path], False)

    def test_self_filtered_workflows_cover_their_whole_tree(self):
        for name in ("linux", "cloudflare"):
            workflow = yaml.safe_load((WORKFLOWS / f"{name}.yml").read_text())
            for event in ("pull_request", "push"):
                with self.subTest(workflow=name, event=event):
                    paths = workflow[True][event]["paths"]
                    self.assertIn(f"src/{name}/**", paths)
                    self.assertFalse([path for path in paths if path.startswith("!")])

    def test_selector_gated_jobs_reading_a_narrowed_tree_stay_selected(self):
        readers = [
            (job, gates, tree)
            for job, gates, text in selector_gated_jobs()
            for tree in NARROWED_TREES
            if tree in text
        ]
        self.assertIn("src/desktop/scripts", {tree for *_, tree in readers})
        for job, gates, tree in readers:
            with self.subTest(job=job, tree=tree):
                self.assertLessEqual(gates, self.selected([NARROWED_TREES[tree]]))

    def test_glob_translation(self):
        self.assertTrue(github_glob("src/a/**").match("src/a/b/c.rs"))
        self.assertTrue(github_glob("a/*.json").match("a/b.json"))
        self.assertFalse(github_glob("a/*.json").match("a/b/c.json"))
        self.assertFalse(github_glob("a/*.json").match("a/b.jsonx"))


if __name__ == "__main__":
    unittest.main()
