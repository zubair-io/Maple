"""Exercise the Windows beta path in the release workflow without Store access."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import yaml
from test_ci_native_workflow import enabled

ROOT = Path(__file__).resolve().parents[1]
RELEASE = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_text())
JOBS = RELEASE["jobs"]
BUILD = "windows-build"
PACKAGE = "windows-store-package"
SUBMIT = "windows-store-submit"
TAG = "refs/tags/v1.2.3"
MAIN = "refs/heads/main"
PRODUCT = "9P1D8BCHZR93"


def step(job, name):
    return next(s for s in JOBS[job]["steps"] if s.get("name") == name)


def selected(ref=MAIN, event="push", deleted=False, product=PRODUCT, group="123"):
    name = ref.split("/", 2)[2]
    context = {
        "contains(github.ref_name, '-')": "-" in name,
        "github.event_name": event,
        "github.event.deleted": deleted,
        "github.ref_type": "tag" if ref.startswith("refs/tags/") else "branch",
        "github.ref_name": name,
        "github.ref": ref,
        "inputs.cloud_build_id": "",
        "inputs.release_tag": "",
        "vars.MSSTORE_PRODUCT_ID": product,
        "vars.MSSTORE_BETA_GROUP_ID": group,
        "vars.MSSTORE_FLIGHT_ID": "",
    }
    return {key for key, job in JOBS.items() if enabled(job["if"], context)}


class WindowsBetaTests(unittest.TestCase):
    def test_every_main_push_only_builds_packages_and_submits_the_beta(self):
        self.assertEqual(RELEASE[True]["push"], {"branches": ["main"], "tags": ["v*"]})
        self.assertEqual(RELEASE["permissions"], {"contents": "read"})
        self.assertEqual(selected(), {BUILD, PACKAGE, SUBMIT})
        self.assertEqual(selected(group=""), {BUILD, PACKAGE})
        self.assertEqual(JOBS[PACKAGE]["needs"], [BUILD])
        self.assertEqual(JOBS[SUBMIT]["needs"], [PACKAGE])
        for job in (BUILD, PACKAGE):
            self.assertNotIn("environment", JOBS[job])
            self.assertNotIn("secrets.", str(JOBS[job]))

    def test_store_upload_gates(self):
        for change in (
            {"event": "workflow_dispatch"},
            {"event": "workflow_dispatch", "ref": TAG},
            {"ref": TAG + "-rc.1"},
            {"ref": "refs/heads/test"},
            {"deleted": True},
            {"ref": TAG, "deleted": True},
            {"product": ""},
            {"product": "9WZDNCRD91MD"},
            {"ref": TAG, "product": ""},
        ):
            with self.subTest(change=change):
                self.assertNotIn(SUBMIT, selected(**change))
        self.assertNotIn(PACKAGE, selected(ref=TAG + "-rc.1"))
        self.assertEqual(selected(ref=TAG, group=""), set(JOBS))

    def test_queue_builds_per_ref_and_serialize_store_writes_across_refs(self):
        self.assertEqual(
            RELEASE["concurrency"],
            {"group": "release-${{ github.ref }}", "queue": "max"},
        )
        self.assertEqual(
            JOBS[SUBMIT]["concurrency"],
            {"group": "microsoft-store-submission", "queue": "max"},
        )

    def test_native_tests_gate_both_payloads(self):
        matrix = JOBS[BUILD]["strategy"]["matrix"]["include"]
        self.assertEqual(
            {(m["arch"], m["runner"], m["target"]) for m in matrix},
            {
                ("x64", "windows-latest", "x86_64-pc-windows-msvc"),
                ("arm64", "windows-11-arm", "aarch64-pc-windows-msvc"),
            },
        )
        build = step(BUILD, "Build the app")
        self.assertNotIn("if", build)
        script = " ".join(build["run"].split())
        self.assertIn(
            "$env:GITHUB_EVENT_NAME -eq 'push' -and $env:GITHUB_REF -eq 'refs/heads/main'",
            script,
        )
        self.assertIn('"-beta.$env:GITHUB_RUN_NUMBER"', script)
        self.assertIn(
            "cargo test --locked --release --target ${{ matrix.target }} "
            "--manifest-path src/desktop/Cargo.toml if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }",
            script,
        )
        self.assertLess(script.index("cargo test"), script.index("cargo build"))

    def test_msix_run_number_bounds_and_rollover(self):
        version = step(PACKAGE, "Resolve Store version")
        self.assertEqual(version["shell"], "python")
        for number, expected in (
            (0, None),
            (1, "1.0.1"),
            (65535, "1.0.65535"),
            (65536, "1.1.0"),
            (0xFFFFFFFF, "1.65535.65535"),
            (0x100000000, None),
        ):
            with self.subTest(number=number), tempfile.TemporaryDirectory() as tmp:
                output = Path(tmp) / "output"
                run = subprocess.run(
                    [sys.executable, "-c", version["run"]],
                    check=False,
                    cwd=tmp,
                    env={
                        **os.environ,
                        "GITHUB_RUN_NUMBER": str(number),
                        "GITHUB_OUTPUT": str(output),
                    },
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                if expected is None:
                    self.assertNotEqual(run.returncode, 0)
                    self.assertFalse(output.exists())
                else:
                    self.assertEqual(run.returncode, 0, run.stderr)
                    self.assertEqual(output.read_text().strip(), f"version={expected}")
        pack = step(PACKAGE, "Pack and bundle")["run"]
        self.assertIn(
            "$version = '${{ steps." + version["id"] + ".outputs.version }}'", pack
        )
        self.assertEqual(pack.count("-Version $version"), 2)
        self.assertIn("foreach ($arch in 'x64', 'arm64')", pack)

    def test_submit_uses_guarded_helper_and_separate_flight_settings(self):
        self.assertEqual(JOBS[SUBMIT]["environment"], "microsoft-store")
        submit = step(SUBMIT, "Submit the bundle")
        self.assertEqual(submit["run"].strip(), "python tools/windows_store_submit.py")
        resolve = step(SUBMIT, "Resolve the beta flight")
        self.assertEqual(resolve["if"], "github.ref == 'refs/heads/main'")
        self.assertEqual(resolve["run"].strip(), "python tools/windows_store_flight.py")
        self.assertEqual(
            submit["env"]["BETA_FLIGHT_ID"],
            "${{ steps." + resolve["id"] + ".outputs.flight_id }}",
        )
        for key in ("PRODUCT_ID", "BETA_GROUP_ID", "FLIGHT_ID"):
            self.assertEqual(submit["env"][key], "${{ vars.MSSTORE_" + key + " }}")
        for key in ("PRODUCT_ID", "BETA_GROUP_ID"):
            self.assertEqual(resolve["env"][key], submit["env"][key])
        self.assertNotIn("msstore publish", str(JOBS[SUBMIT]))


if __name__ == "__main__":
    unittest.main()
