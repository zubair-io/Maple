"""tools/install-nasm.sh on a Linux runner whose Ubuntu archive is unreachable (#6265).

The script runs against stub commands on PATH, so no network, root or package manager is needed.
"""

import hashlib
import os
import stat
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "install-nasm.sh"
GOOD_DEB = b"not a real package, but the bytes the pin names"
GOOD_SHA = hashlib.sha256(GOOD_DEB).hexdigest()

CURL_STUB = """\
#!/usr/bin/env python3
import os, sys
args = sys.argv[1:]
url = args[-1]
out = args[args.index("--output") + 1]
with open(os.environ["STUB_LOG"], "a") as log:
    log.write("curl " + " ".join(args) + "\\n")
behaviour = {}
for line in open(os.environ["STUB_MIRRORS"]).read().splitlines():
    host, action = line.split()
    behaviour[host] = action
action = next(a for h, a in behaviour.items() if h in url)
if action == "fail":
    sys.exit(28)
with open(out, "wb") as f:
    f.write(open(os.environ["STUB_GOOD_DEB"], "rb").read() if action == "good" else b"corrupt")
"""

SHA256SUM_STUB = """\
#!/usr/bin/env python3
import hashlib, sys
expected, name = sys.stdin.read().split(None, 1)
actual = hashlib.sha256(open(name.strip().lstrip("*"), "rb").read()).hexdigest()
sys.exit(0 if actual == expected else 1)
"""

NASM_STUB = """\
#!/usr/bin/env bash
echo "NASM version 2.16.01 compiled on Sep 10 2023"
"""

DPKG_STUB = """\
#!/usr/bin/env bash
echo "dpkg $*" >> "$STUB_LOG"
case "$1" in
--print-architecture) echo "${STUB_ARCH:-amd64}" ;;
-i) [[ "${STUB_DPKG_FAILS:-}" == 1 ]] && exit 1; cp "$STUB_BIN/nasm.real" "$STUB_BIN/nasm" ;;
esac
"""

APT_GET_STUB = """\
#!/usr/bin/env bash
echo "apt-get $*" >> "$STUB_LOG"
[[ " $* " == *" install "* && " $* " != *"--download-only"* ]] && cp "$STUB_BIN/nasm.real" "$STUB_BIN/nasm"
exit 0
"""

SUDO_STUB = """\
#!/usr/bin/env bash
case "$1" in
dpkg | apt-get | timeout) exec "$@" ;;
*) echo "sudo (not run) $*" >> "$STUB_LOG" ;;
esac
"""

TIMEOUT_STUB = """\
#!/usr/bin/env bash
shift
exec "$@"
"""

NOT_INSTALLED_NASM_STUB = """\
#!/usr/bin/env bash
exit 127
"""

UNAME_STUB = """\
#!/usr/bin/env bash
echo Linux
"""


def write_executable(path: Path, text: str) -> None:
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


class Runner:
    def __init__(self, root: Path, mirrors: dict[str, str]):
        self.bin = root / "bin"
        self.bin.mkdir()
        self.log = root / "log.txt"
        self.log.write_text("")
        self.mirrors = root / "mirrors.txt"
        self.mirrors.write_text("\n".join(f"{host} {action}" for host, action in mirrors.items()))
        self.good_deb = root / "good.deb"
        self.good_deb.write_bytes(GOOD_DEB)
        self.os_release = root / "os-release"
        self.os_release.write_text('VERSION_CODENAME=noble\nID=ubuntu\n')
        self.work = root / "work"
        self.work.mkdir()
        for name, text in {
            "curl": CURL_STUB,
            "sha256sum": SHA256SUM_STUB,
            "dpkg": DPKG_STUB,
            "apt-get": APT_GET_STUB,
            "sudo": SUDO_STUB,
            "timeout": TIMEOUT_STUB,
            "uname": UNAME_STUB,
            "nasm": NOT_INSTALLED_NASM_STUB,
            "nasm.real": NASM_STUB,
        }.items():
            write_executable(self.bin / name, text)

    def env(self, **extra: str) -> dict[str, str]:
        return {
            "PATH": f"{self.bin}:/usr/bin:/bin",
            "HOME": str(self.work),
            "STUB_LOG": str(self.log),
            "STUB_MIRRORS": str(self.mirrors),
            "STUB_GOOD_DEB": str(self.good_deb),
            "STUB_BIN": str(self.bin),
            **extra,
        }

    def bash(self, body: str, **extra: str) -> subprocess.CompletedProcess:
        prelude = textwrap.dedent(
            f"""\
            set -uo pipefail
            source {SCRIPT}
            NASM_DEB_SHA256={GOOD_SHA}
            DEB_MIRRORS=(https://one.test/ubuntu https://two.test/ubuntu https://three.test/ubuntu)
            os_release_file={self.os_release}
            """
        )
        return subprocess.run(
            ["bash", "-c", prelude + body],
            env=self.env(**extra),
            capture_output=True,
            text=True,
            cwd=self.work,
            timeout=60,
        )

    def run_script(self, **extra: str) -> subprocess.CompletedProcess:
        return self.bash("main", **extra)

    def calls(self) -> list[str]:
        return self.log.read_text().splitlines()


class InstallNasmTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def runner(self, **mirrors: str) -> Runner:
        hosts = {"one.test": "fail", "two.test": "good", "three.test": "good"}
        return Runner(self.root, {**hosts, **mirrors})

    def test_takes_the_package_from_the_next_mirror_when_the_first_is_down(self) -> None:
        runner = self.runner()
        result = runner.bash(f"fetch_pinned_deb {runner.work}/nasm.deb")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((runner.work / "nasm.deb").read_bytes(), GOOD_DEB)
        urls = [line.split()[-1] for line in runner.calls() if line.startswith("curl")]
        self.assertEqual(
            urls,
            [
                "https://one.test/ubuntu/pool/universe/n/nasm/nasm_2.16.01-1build1_amd64.deb",
                "https://two.test/ubuntu/pool/universe/n/nasm/nasm_2.16.01-1build1_amd64.deb",
            ],
        )

    def test_rejects_a_package_whose_hash_is_not_the_pinned_one(self) -> None:
        runner = self.runner(**{"one.test": "corrupt", "two.test": "good"})
        result = runner.bash(f"fetch_pinned_deb {runner.work}/nasm.deb")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((runner.work / "nasm.deb").read_bytes(), GOOD_DEB)
        self.assertEqual(len([c for c in runner.calls() if c.startswith("curl")]), 2)

    def test_gives_up_and_leaves_no_file_when_every_mirror_is_down_or_wrong(self) -> None:
        runner = self.runner(**{"two.test": "corrupt", "three.test": "fail"})
        result = runner.bash(f"fetch_pinned_deb {runner.work}/nasm.deb")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((runner.work / "nasm.deb").exists())

    def test_every_download_is_bounded_and_retried(self) -> None:
        runner = self.runner()
        runner.bash(f"fetch_pinned_deb {runner.work}/nasm.deb")
        curl = next(c for c in runner.calls() if c.startswith("curl"))
        for flag in ("--fail", "--max-time", "--retry"):
            self.assertIn(flag, curl)

    def test_the_pin_applies_only_to_the_release_and_architecture_it_names(self) -> None:
        runner = self.runner()
        runner.os_release.write_text("VERSION_CODENAME=jammy\n")
        self.assertNotEqual(runner.bash("pinned_deb_applies").returncode, 0)
        runner.os_release.write_text("VERSION_CODENAME=noble\n")
        self.assertEqual(runner.bash("pinned_deb_applies").returncode, 0)
        self.assertNotEqual(runner.bash("pinned_deb_applies", STUB_ARCH="arm64").returncode, 0)

    def test_installs_from_the_pinned_package_without_touching_apt(self) -> None:
        runner = self.runner()
        result = runner.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("NASM version 2.16", result.stdout)
        calls = runner.calls()
        self.assertTrue(any(c.startswith("dpkg -i") for c in calls), calls)
        self.assertFalse(any(c.startswith("apt-get") for c in calls), calls)

    def test_falls_back_to_apt_when_the_pinned_package_cannot_be_fetched(self) -> None:
        runner = self.runner(**{"two.test": "fail", "three.test": "fail"})
        result = runner.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(any(c.startswith("apt-get") for c in runner.calls()), runner.calls())

    def test_still_fails_when_nasm_cannot_be_installed_at_all(self) -> None:
        runner = self.runner(**{"two.test": "fail", "three.test": "fail"})
        (runner.bin / "apt-get").write_text("#!/usr/bin/env bash\nexit 100\n")
        result = runner.run_script()
        self.assertNotEqual(result.returncode, 0)

    def test_falls_back_to_apt_when_dpkg_rejects_the_pinned_package(self) -> None:
        runner = self.runner()
        result = runner.run_script(STUB_DPKG_FAILS="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("falling back to apt", result.stderr)
        self.assertTrue(any(c.startswith("apt-get") for c in runner.calls()), runner.calls())

    def test_leaves_an_existing_new_enough_nasm_alone_when_run_directly(self) -> None:
        runner = self.runner()
        write_executable(runner.bin / "nasm", NASM_STUB)
        result = subprocess.run(
            ["bash", str(SCRIPT)],
            env=runner.env(),
            capture_output=True,
            text=True,
            cwd=runner.work,
            timeout=60,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("NASM version 2.16", result.stdout)
        self.assertEqual(runner.calls(), [])


if __name__ == "__main__":
    unittest.main()
