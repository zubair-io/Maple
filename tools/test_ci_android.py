"""Android dependency, device gate, ABI and bounded setup recovery contracts."""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from android_test_reports import verify
from ci_changes import ALL, BUILDS, classify_paths, dependencies
from ci_result import validate
from test_ci_workflows import ROOT, workflow

SCRIPTS = ROOT / "src/android/scripts"


class AndroidSelectionTests(unittest.TestCase):
    def test_android_inputs_select_the_consumer(self):
        paths = (
            "src/android/app/src/main/java/app/justmaple/aperture/MainActivity.kt",
            "src/android/app/src/main/cpp/bridge.cpp",
            "src/android/app/src/main/cpp/CMakeLists.txt",
            "src/android/app/build.gradle.kts",
            "src/android/gradle/wrapper/gradle-wrapper.properties",
            "src/android/native/Cargo.lock",
            "src/android/native/src/preview.rs",
            "src/android/app/src/main/java/app/justmaple/aperture/generated/UiTokens.kt",
            "src/raw-pipeline/raw-core/src/types.rs",
            "src/raw-pipeline/raw-gpu/src/shaders/present.wgsl",
            "src/raw-pipeline/codegen/src/main.rs",
            "src/raw-pipeline/Cargo.lock",
            "src/raw-pipeline/third_party/rav1d/src/lib.rs",
            "resources/film-luts/velvia.mlut",
            "test-fixtures/android/large-48mp.heic",
            "test-fixtures/batch-transfer/source.dng",
            "test-fixtures/raster-metadata/avif-10.avif",
            "src/apple/MapleUITests/Fixtures/layout/rgb-gradient.png",
            "src/apple/Packages/MapleUI/Sources/MapleUIAtoms/Resources/MaterialSymbols/Rounded.ttf",
            "src/apple/Maple/Assets.xcassets/AppIcon.appiconset/maple512.png",
            "src/web/projects/maple-common/src/lib/icons/tool-glyph-shapes.ts",
            "src/android/scripts/build-native.sh",
            "src/api/src/thumbs/render.ts",
            "src/api/src/indexer/previewer.ts",
            "src/web/projects/maple-common/src/lib/maple-cache/preview-cache-protocol.ts",
            "src/web/projects/maple-common/src/lib/maple-cache/cache-image-format.ts",
            "tools/codegen.sh",
            "tools/ci_changes.py",
            "tools/ci_result.py",
            "tools/test_ci_android.py",
            ".github/workflows/android.yml",
            ".github/workflows/ci-changes.yml",
        )
        for path in paths:
            with self.subTest(path=path):
                self.assertTrue(classify_paths([path])[0]["android"])

    def test_actual_staged_assets_remain_required_and_select_android(self):
        gradle = ROOT / "src/android/app/build.gradle.kts"
        paths = re.findall(r'rootProject.file\("([^"]+)"\)', gradle.read_text())
        self.assertGreaterEqual(len(paths), 7)
        for relative in paths:
            path = (ROOT / "src/android" / relative).resolve()
            with self.subTest(path=path):
                self.assertTrue(
                    path.is_file(), "Committed device fixtures may not skip-pass"
                )
                self.assertIn(
                    "android", dependencies(path.relative_to(ROOT).as_posix())
                )

    def test_platform_changes_do_not_expand_to_unrelated_consumers(self):
        for path in (
            "app/build.gradle.kts",
            "native/Cargo.lock",
            "app/src/main/cpp/bridge.cpp",
            "scripts/build-native.sh",
            "scripts/test-device-ci.sh",
        ):
            self.assertEqual(dependencies("src/android/" + path), {"android"})
        self.assertEqual(
            dependencies(
                "src/android/app/src/main/java/app/justmaple/aperture/generated/UiTokens.kt"
            ),
            {"android", "codegen"},
        )
        for path in (
            "docs/android.md",
            "src/apple/Maple/App.swift",
            "src/windows/Maple.WinUI/App.xaml.cs",
            "src/web/projects/maple/src/main.ts",
            "src/api/src/routes/assets.ts",
        ):
            with self.subTest(path=path):
                self.assertNotIn("android", dependencies(path))
        self.assertEqual(dependencies("unknown/shared-input"), ALL)
        self.assertEqual(dependencies("test-fixtures/new-corpus/photo.dng"), BUILDS)


class AndroidHostPressureTests(unittest.TestCase):
    def test_pre_launch_hook_sets_the_panel_then_snapshots_nonfatally(self):
        job = workflow("android")["jobs"]["android-build"]
        emulator = next(
            s for s in job["steps"] if "emulator-runner@" in s.get("uses", "")
        )
        self.assertEqual(emulator["with"]["avd-name"], "test")
        panel, hook = emulator["with"]["pre-emulator-launch-script"].strip().splitlines()
        self.assertEqual(panel, "bash src/android/scripts/configure-ci-panel.sh test")
        self.assertEqual(
            hook,
            "bash src/android/scripts/host-pressure-snapshot.sh "
            "src/android/ci-artifacts/host-before-emulator.txt || true",
        )
        with tempfile.TemporaryDirectory() as temporary:
            result = subprocess.run(
                ["sh", "-c", hook],
                cwd=temporary,
                capture_output=True,
                text=True,
                timeout=10,
            )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_host_snapshots_bracket_boot_and_remain_best_effort(self):
        job = workflow("android")["jobs"]["android-build"]
        emulator = next(
            s for s in job["steps"] if "emulator-runner@" in s.get("uses", "")
        )
        before = emulator["with"]["pre-emulator-launch-script"].strip().splitlines()[-1]
        runner = (SCRIPTS / "test-device-ci.sh").read_text()
        start = runner.index("bash scripts/host-pressure-snapshot.sh ")
        after = runner[start : runner.index("\n", start)]
        self.assertGreater(start, runner.index("healthy after one recovery boot"))
        self.assertLess(start, runner.index("\nadb logcat -c"))
        self.assertLess(start, runner.index("connectedDebugAndroidTest"))
        for script, filename in (
            (before, "host-before-emulator.txt"),
            (after, "host-after-boot-guard.txt"),
        ):
            for failing in (False, True):
                with self.subTest(filename=filename, failing=failing):
                    with tempfile.TemporaryDirectory() as temporary:
                        root = Path(temporary)
                        binary = root / "bin"
                        binary.mkdir()
                        artifacts = root / "src/android/ci-artifacts"
                        for directory in ("src/android/scripts", "scripts"):
                            helper = root / directory / "host-pressure-snapshot.sh"
                            helper.parent.mkdir(parents=True)
                            helper.write_text(
                                (SCRIPTS / "host-pressure-snapshot.sh").read_text()
                            )
                        for command in ("date", "uptime", "nproc", "cat"):
                            executable = binary / command
                            executable.write_text(
                                f'#!/bin/sh\necho "{command} $*"\n'
                                f"exit {int(failing)}\n"
                            )
                            executable.chmod(0o755)
                        result = subprocess.run(
                            ["bash", "-e", "-c", script],
                            cwd=root,
                            env={
                                **os.environ,
                                "PATH": f"{binary}:{os.environ['PATH']}",
                                "artifacts": str(artifacts),
                            },
                            capture_output=True,
                            text=True,
                            timeout=10,
                        )
                        self.assertEqual(result.returncode, 0, result.stderr)
                        snapshot = (artifacts / filename).read_text()
                        for value in (
                            "date -u +%Y-%m-%dT%H:%M:%SZ",
                            "uptime",
                            "nproc",
                            *[f"cat /proc/pressure/{r}" for r in ("cpu", "memory", "io")],
                        ):
                            self.assertIn(value, snapshot)

    def test_snapshot_directory_failure_remains_nonfatal(self):
        with tempfile.TemporaryDirectory() as temporary:
            blocker = Path(temporary) / "not-a-directory"
            blocker.touch()
            result = subprocess.run(
                [
                    "bash",
                    str(SCRIPTS / "host-pressure-snapshot.sh"),
                    str(blocker / "snapshot.txt"),
                ],
                capture_output=True,
                text=True,
                timeout=10,
            )
        self.assertEqual(result.returncode, 0, result.stderr)


class AndroidWorkflowTests(unittest.TestCase):
    def test_emulator_and_existing_gates_are_required(self):
        config = workflow("android")
        self.assertIsNone(config[True]["pull_request"])
        self.assertEqual(config[True]["push"], {"branches": ["main"]})
        job = config["jobs"]["android-build"]
        self.assertEqual(job["runs-on"], "ubuntu-24.04")
        for step in job["steps"]:
            self.assertNotIn("continue-on-error", step)
        emulator = next(
            s for s in job["steps"] if "emulator-runner@" in s.get("uses", "")
        )
        inputs = emulator["with"]
        self.assertEqual(inputs["api-level"], 36)
        self.assertEqual(inputs["arch"], "x86_64")
        self.assertEqual(inputs["profile"], "pixel_tablet")
        self.assertIn("-gpu swiftshader", inputs["emulator-options"])
        self.assertNotIn("-Vulkan", inputs["emulator-options"])
        self.assertEqual(
            inputs["script"],
            "bash src/android/scripts/test-device-ci.sh x86_64 arm64-v8a,x86_64",
        )
        commands = "\n".join(s.get("run", "") for s in job["steps"])
        for gate in (
            "assembleDebug assembleDebugAndroidTest testDebugUnitTest lintDebug",
            "-PmapleAbis=arm64-v8a,x86_64",
            "cargo test --locked --manifest-path native/Cargo.toml --lib",
            "-p raw-gpu --lib present_chain_pipeline::tests -- --test-threads=1",
            "vulkaninfo --summary",
            "lvp_icd*.json",
            "python3 tools/android_test_reports.py",
            "sudo udevadm trigger --settle --name-match=kvm",
            "test -r /dev/kvm && test -w /dev/kvm",
            "bun install --frozen-lockfile",
            "bun scripts/prewarm-temporal.ts",
        ):
            self.assertIn(gate, commands)
        reports = next(
            s
            for s in job["steps"]
            if s.get("name") == "Publish Android test reports and device evidence"
        )
        self.assertEqual(reports["if"], "always()")
        self.assertEqual(reports["with"]["if-no-files-found"], "error")
        runner = (SCRIPTS / "test-device-ci.sh").read_text()
        for contract in (
            "trap collect EXIT",
            "connectedDebugAndroidTest",
            "vulkan.level",
            "logcat -d",
            "screencap",
            "scripts/with-cloud-api.sh ./gradlew",
        ):
            self.assertIn(contract, runner)
        self.assertNotIn("connectedDebugAndroidTest ||", runner)

    def test_pair_device_rename_requires_cached_host_filename_engine(self):
        steps = workflow("android")["jobs"]["android-build"]["steps"]
        native = next(
            step
            for step in steps
            if step.get("name") == "Build host filename engine for pair device tests"
        )
        self.assertEqual(
            native["env"]["CARGO_TARGET_DIR"],
            "${{ github.workspace }}/src/android/native/target",
        )
        self.assertIn(
            "cargo build --locked --manifest-path src/raw-pipeline/Cargo.toml -p raw-ffi --lib",
            native["run"],
        )
        self.assertNotIn("--features", native["run"])
        self.assertIn(
            'cp "$CARGO_TARGET_DIR/debug/libraw_ffi.so" src/api/native/', native["run"]
        )
        emulator = next(
            step for step in steps if "emulator-runner@" in step.get("uses", "")
        )
        self.assertLess(steps.index(native), steps.index(emulator))

    def test_result_rejects_failed_cancelled_and_skipped_selected_android(self):
        for result in ("failure", "cancelled", "skipped"):
            needs = {
                "changes": {"result": "success", "outputs": {"android": "true"}},
                "android-build": {"result": result},
            }
            with self.subTest(result=result), self.assertRaises(ValueError):
                validate(needs, {"android-build": "android"}, "pull_request")


class AndroidPanelTests(unittest.TestCase):
    def configure(self, config):
        with tempfile.TemporaryDirectory() as temporary:
            avd = Path(temporary) / "test.avd"
            avd.mkdir()
            if config is not None:
                (avd / "config.ini").write_text(config)
            result = subprocess.run(
                ["bash", str(SCRIPTS / "configure-ci-panel.sh"), "test"],
                env={**os.environ, "ANDROID_AVD_HOME": temporary},
                capture_output=True,
                text=True,
                timeout=10,
            )
            written = (avd / "config.ini").read_text() if config is not None else ""
            return result, written, sorted(path.name for path in avd.iterdir())

    def test_pixel_tablet_panel_is_replaced_by_the_tested_layout(self):
        result, written, files = self.configure(
            "hw.lcd.density = 320\nhw.lcd.height=1600\nhw.lcd.width=2560\nhw.ramSize=4096M\n"
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        lcd = [line for line in written.splitlines() if line.startswith("hw.lcd.")]
        self.assertEqual(
            lcd, ["hw.lcd.width=1280", "hw.lcd.height=800", "hw.lcd.density=160"]
        )
        self.assertIn("hw.ramSize=4096M", written)
        self.assertEqual(files, ["config.ini"])

    def test_missing_avd_config_is_reported_and_fails(self):
        result, _, _ = self.configure(None)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("test.avd/config.ini", result.stderr)

    def configure_display(self, size, density):
        runner = (SCRIPTS / "test-device-ci.sh").read_text()
        start = runner.index("require_native_panel() {")
        end = runner.index("\n}\n", runner.index("configure_display() {")) + 2
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            adb = root / "adb"
            adb.write_text(
                '#!/bin/sh\necho "$*" >>"$ADB_CALLS"\ncase "$*" in\n'
                '"shell wm size") printf \'%s\\r\\n\' "$PANEL_SIZE";;\n'
                '"shell wm density") printf \'%s\\r\\n\' "$PANEL_DENSITY";;\n'
                "esac\n"
            )
            adb.chmod(0o755)
            calls = root / "calls.txt"
            result = subprocess.run(
                ["bash", "-euc", runner[start:end] + "\nconfigure_display\n"],
                check=False,
                env={
                    **os.environ,
                    "PATH": f"{root}:{os.environ['PATH']}",
                    "ADB_CALLS": str(calls),
                    "PANEL_SIZE": size,
                    "PANEL_DENSITY": density,
                },
                capture_output=True,
                text=True,
                timeout=10,
            )
            return result, calls.read_text().splitlines()

    def test_native_panel_is_accepted_without_an_override(self):
        result, calls = self.configure_display(
            "Physical size: 1280x800", "Physical density: 160"
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls[:2], ["shell wm size", "shell wm density"])
        self.assertEqual(len([call for call in calls if " wm " in call]), 2)
        self.assertIn("shell settings put system user_rotation 0", calls)

    def test_runtime_override_is_refused_and_shown(self):
        result, calls = self.configure_display(
            "Physical size: 2560x1600\nOverride size: 1280x800",
            "Physical density: 160",
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Override size: 1280x800", result.stderr)
        self.assertEqual(calls, ["shell wm size", "shell wm density"])

    def test_panel_that_kept_its_density_is_refused(self):
        result, calls = self.configure_display(
            "Physical size: 1280x800", "Physical density: 320"
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Physical density: 320", result.stderr)
        self.assertEqual(calls, ["shell wm size", "shell wm density"])


class AndroidReportTests(unittest.TestCase):
    def test_missing_incomplete_skipped_and_failed_reports_are_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            with self.assertRaises(ValueError):
                verify(directory, 1)
            report = directory / "TEST-device.xml"
            report.write_text('<testsuite><testcase name="passed"/></testsuite>')
            verify(directory, 1)
            with self.assertRaises(ValueError):
                verify(directory, 37)
            for status in ("skipped", "failure", "error"):
                report.write_text(
                    f"<testsuite><testcase><{status}/></testcase></testsuite>"
                )
                with self.subTest(status=status), self.assertRaises(ValueError):
                    verify(directory, 1)


class AndroidScriptTests(unittest.TestCase):
    def run_script(self, name, *args, fail_until=0):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "bin"
            binary.mkdir()
            commands = root / "commands"
            for name_, text in {
                "sleep": "exit 0",
                "cargo": 'echo "$*" >> "$COMMANDS"',
                "sdkmanager": 'echo "$*" >> "$COMMANDS"\ncount=$(wc -l < "$COMMANDS")\n[ "$count" -gt "$FAIL_UNTIL" ]',
            }.items():
                path = binary / name_
                path.write_text("#!/bin/sh\n" + text + "\n")
                path.chmod(0o755)
            for host in ("darwin-x86_64", "linux-x86_64"):
                toolchain = (
                    root / "ndk/28.2.13676358/toolchains/llvm/prebuilt" / host / "bin"
                )
                toolchain.mkdir(parents=True)
                for target in ("aarch64", "x86_64"):
                    compiler = toolchain / f"{target}-linux-android29-clang"
                    compiler.touch()
                    compiler.chmod(0o755)
            result = subprocess.run(
                ["bash", str(SCRIPTS / name), *args],
                check=False,
                env={
                    **os.environ,
                    "PATH": f"{binary}:{os.environ['PATH']}",
                    "ANDROID_HOME": str(root),
                    "COMMANDS": str(commands),
                    "FAIL_UNTIL": str(fail_until),
                },
                capture_output=True,
                text=True,
                timeout=10,
            )
            return (
                result,
                commands.read_text().splitlines() if commands.exists() else [],
            )

    def test_sdk_retry_is_bounded_and_never_turns_exhaustion_green(self):
        for failures, expected_attempts, success in (
            (0, 1, True),
            (1, 2, True),
            (10, 3, False),
        ):
            with self.subTest(failures=failures):
                result, commands = self.run_script(
                    "install-ci-sdk.sh", fail_until=failures
                )
                self.assertEqual(result.returncode == 0, success, result.stderr)
                self.assertEqual(len(commands), expected_attempts)
                self.assertTrue(
                    all("ndk;28.2.13676358" in command for command in commands)
                )

    def test_requested_native_abis_build_with_locked_dependencies(self):
        result, commands = self.run_script("build-native.sh", "arm64-v8a", "x86_64")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(commands), 2)
        for command, target in zip(
            commands, ("aarch64-linux-android", "x86_64-linux-android")
        ):
            self.assertIn(f"--target {target} --release --locked", command)
        result, commands = self.run_script("build-native.sh", "unsupported")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(commands)


class AndroidBootServiceTests(unittest.TestCase):
    def run_boot_health(self, services, focus="launcher"):
        runner = (SCRIPTS / "test-device-ci.sh").read_text()
        start = runner.index("boot_ui_health() {")
        end = runner.index("\n}\n", start) + 2
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixture = root / "services.txt"
            fixture.write_text(services)
            adb = root / "adb"
            adb.write_text(
                '#!/bin/sh\ncase "$*" in\n'
                '"shell dumpsys window") if [ "$BOOT_FOCUS" = anr ]; then '
                'echo "mCurrentFocus=Application Not Responding: com.android.systemui"; '
                'else echo "mCurrentFocus=com.google.android.apps.nexuslauncher/.NexusLauncherActivity"; fi;;\n'
                '"shell dumpsys activity services") cat "$BOOT_SERVICE_FIXTURE";;\n'
                '"shell pidof com.android.systemui") echo 1020;;\n'
                "*) exit 1;;\nesac\n"
            )
            adb.chmod(0o755)
            sleep = root / "sleep"
            sleep.write_text("#!/bin/sh\nexit 0\n")
            sleep.chmod(0o755)
            return subprocess.run(
                ["bash", "-c", runner[start:end] + "\nboot_ui_health\n"],
                check=False,
                cwd=SCRIPTS.parent,
                env={
                    **os.environ,
                    "PATH": f"{root}:{os.environ['PATH']}",
                    "artifacts": str(root),
                    "BOOT_SERVICE_FIXTURE": str(fixture),
                    "BOOT_FOCUS": focus,
                },
                capture_output=True,
                text=True,
                timeout=10,
            )

    def test_starting_keyguard_cannot_report_a_healthy_boot(self):
        services = "  * ServiceRecord{123 u0 com.android.systemui/.keyguard.KeyguardService}\n    executeNesting=1 executeFg=true\n"
        result = self.run_boot_health(services)
        self.assertEqual(result.returncode, 1, result.stderr)

    def test_starting_systemui_service_cannot_report_a_healthy_boot(self):
        # #4984: SystemUIService was still executing when the guard passed; it ANRed 3 s later.
        services = "  * ServiceRecord{7e9 u0 com.android.systemui/.SystemUIService c:android}\n    executeNesting=1 executeFg=true\n"
        result = self.run_boot_health(services)
        self.assertEqual(result.returncode, 1, result.stderr)

    def test_other_services_do_not_make_idle_keyguard_busy(self):
        services = "  * ServiceRecord{abc u0 other/.Service}\n    executeNesting=2\n  * ServiceRecord{123 u0 com.android.systemui/.keyguard.KeyguardService}\n    executeNesting=0 executeFg=true\n  * ServiceRecord{def u0 other/.LastService}\n    executeNesting=1\n"
        result = self.run_boot_health(services)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_observed_anr_requests_the_existing_bounded_recovery(self):
        result = self.run_boot_health("", focus="anr")
        self.assertEqual(result.returncode, 2, result.stderr)


if __name__ == "__main__":
    unittest.main()
