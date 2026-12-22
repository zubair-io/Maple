#!/usr/bin/env python3
"""Run the packaged Wayland startup check under an owned, nested Weston (#4317, #6786).

GPUI needs a wl_seat, which Weston's headless backend does not offer, so Weston
runs on its X11 backend inside a private Xvfb; the application itself only
sees the compositor's Wayland socket.
"""

import argparse
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def stop(process: subprocess.Popen) -> None:
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def start_xvfb(runtime: Path) -> tuple[subprocess.Popen, str]:
    read, write = os.pipe()
    server = subprocess.Popen(
        ["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x800x24", "-nolisten", "tcp"],
        pass_fds=(write,),
        stdout=subprocess.DEVNULL,
        stderr=(runtime / "xvfb.log").open("w"),
    )
    os.close(write)
    with os.fdopen(read) as display:
        number = display.readline().strip()
    if not number:
        stop(server)
        raise RuntimeError(f"Xvfb did not start: {(runtime / 'xvfb.log').read_text()}")
    return server, f":{number}"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument(
        "--accessibility",
        action="store_true",
        help="also walk the app through AT-SPI (needs a session bus and dbus-python)",
    )
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="maple-weston-") as directory:
        runtime = Path(directory)
        runtime.chmod(0o700)
        environment = os.environ.copy()
        environment.pop("DISPLAY", None)
        environment.pop("WAYLAND_DISPLAY", None)
        environment["XDG_RUNTIME_DIR"] = str(runtime)
        server, display = start_xvfb(runtime)
        try:
            with (runtime / "weston.log").open("w+") as log:
                compositor = subprocess.Popen(
                    [
                        "weston",
                        "--backend=x11-backend.so",
                        "--renderer=pixman",
                        "--width=1280",
                        "--height=800",
                        "--socket=maple-test",
                        "--idle-time=0",
                    ],
                    env={**environment, "DISPLAY": display},
                    stdout=log,
                    stderr=log,
                )
                try:
                    deadline = time.monotonic() + 10
                    while not (runtime / "maple-test").is_socket():
                        if compositor.poll() is not None or time.monotonic() >= deadline:
                            log.seek(0)
                            raise RuntimeError(f"Weston did not start: {log.read()}")
                        time.sleep(0.1)
                    # The checker and its app inherit only this compositor's private socket.
                    subprocess.run(
                        [
                            sys.executable,
                            str(Path(__file__).with_name("wayland_smoke.py")),
                            str(binary),
                        ],
                        env={**environment, "WAYLAND_DISPLAY": "maple-test"},
                        check=True,
                    )
                    if args.accessibility:
                        subprocess.run(
                            [
                                sys.executable,
                                str(Path(__file__).with_name("accessibility_smoke.py")),
                                str(binary),
                            ],
                            env={**environment, "WAYLAND_DISPLAY": "maple-test"},
                            check=True,
                        )
                    if compositor.poll() is not None:
                        raise RuntimeError("Weston exited during the application check")
                finally:
                    stop(compositor)
        finally:
            stop(server)


if __name__ == "__main__":
    main()
