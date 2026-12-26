#!/usr/bin/env python3
"""Package the GPUI desktop app as its own Mac app, beside the store app (#6790).

`build` makes `Maple Syrup.app` from one or two release executables (lipo makes them one
universal binary), signs it with this Mac's certificate and zips it with ditto, which keeps the
executable bit and the signature. `build --adhoc` needs no certificate, for CI. `sign` re-signs a bundle with a Developer ID identity and the hardened runtime.
`notarize` sends a signed bundle to Apple's notary service, staples the ticket and zips the
result. All run only on macOS."""

import argparse
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PACKAGING = Path(__file__).resolve().parent
DESKTOP = PACKAGING.parents[1]
ROOT = DESKTOP.parents[1]
ICONS = ROOT / "src/apple/Maple/Assets.xcassets/AppIcon.appiconset"
BUNDLE_ID = "app.justmaple.maplesyrup"
DISPLAY_NAME = "Maple Syrup"
EXECUTABLE = "maple-desktop"
MINIMUM_MACOS = "12.0"
ARCHITECTURES = {"arm64", "x86_64"}

# iconutil names each slot by its point size and scale; the store app's icon set has every pixel size.
ICONSET = {
    "icon_16x16.png": "maple16.png",
    "icon_16x16@2x.png": "maple32.png",
    "icon_32x32.png": "maple32.png",
    "icon_32x32@2x.png": "maple64.png",
    "icon_128x128.png": "maple128.png",
    "icon_128x128@2x.png": "maple256.png",
    "icon_256x256.png": "maple256.png",
    "icon_256x256@2x.png": "maple512.png",
    "icon_512x512.png": "maple512.png",
    "icon_512x512@2x.png": "maple1024.png",
}

# Specific camera formats conform to public.camera-raw-image, so Finder offers the app for them.
OPENED_TYPES = [
    "public.camera-raw-image",
    "com.adobe.raw-image",
    "public.jpeg",
    "public.png",
    "public.tiff",
    "org.webmproject.webp",
]


def version() -> str:
    manifest = (DESKTOP / "Cargo.toml").read_text()
    match = re.search(r'^version = "([^"]+)"', manifest, re.MULTILINE)
    if not match:
        raise SystemExit("src/desktop/Cargo.toml has no package version")
    return match.group(1)


def info_plist(app_version: str) -> dict:
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": DISPLAY_NAME,
        "CFBundleName": DISPLAY_NAME,
        "CFBundleExecutable": EXECUTABLE,
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleIconFile": "AppIcon",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": app_version,
        "CFBundleVersion": app_version,
        "LSApplicationCategoryType": "public.app-category.photography",
        "LSMinimumSystemVersion": MINIMUM_MACOS,
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        "NSSupportsAutomaticGraphicsSwitching": True,
        "CFBundleDocumentTypes": [
            {
                "CFBundleTypeName": "Photo",
                "CFBundleTypeRole": "Viewer",
                "LSHandlerRank": "Alternate",
                "LSItemContentTypes": OPENED_TYPES,
            },
            {
                "CFBundleTypeName": "Folder",
                "CFBundleTypeRole": "Viewer",
                "LSHandlerRank": "Alternate",
                "LSItemContentTypes": ["public.folder"],
            },
        ],
    }


def run(*command: str) -> None:
    subprocess.run(command, check=True)


def universal(binaries: list[Path], destination: Path) -> None:
    run("lipo", "-create", *map(str, binaries), "-output", str(destination))
    found = subprocess.run(
        ["lipo", "-archs", str(destination)], check=True, capture_output=True, text=True
    ).stdout.split()
    if len(binaries) == 2 and set(found) != ARCHITECTURES:
        raise SystemExit(f"expected a universal binary, lipo found {found}")


def icon(destination: Path) -> None:
    with tempfile.TemporaryDirectory() as scratch:
        iconset = Path(scratch) / "AppIcon.iconset"
        iconset.mkdir()
        for slot, source in ICONSET.items():
            shutil.copyfile(ICONS / source, iconset / slot)
        run("iconutil", "--convert", "icns", "--output", str(destination), str(iconset))


def local_identity() -> str | None:
    script = ROOT / "tools/apple/mac-signing-identity.sh"
    found = subprocess.run([str(script)], stdout=subprocess.PIPE, text=True)
    if found.returncode != 0:
        raise SystemExit("Maple Syrup was not signed; `build --adhoc` makes it without a certificate")
    identity = found.stdout.strip()
    return None if identity == "-" else identity


def sign(app: Path, identity: str | None) -> None:
    signer = ["codesign", "--force", "--options", "runtime"]
    signer += ["--timestamp", "--sign", identity] if identity else ["--sign", "-"]
    run(*signer, str(app))
    run("codesign", "--verify", "--strict", "--verbose=2", str(app))


def archive(app: Path, output_dir: Path, suffix: str) -> Path:
    zipped = output_dir / f"{DISPLAY_NAME.replace(' ', '-')}-{version()}-macOS{suffix}.zip"
    run("ditto", "-c", "-k", "--keepParent", str(app), str(zipped))
    print(zipped)
    return zipped


def build(arguments: argparse.Namespace) -> Path:
    identity = None if arguments.adhoc else local_identity()
    app = arguments.output_dir / f"{DISPLAY_NAME}.app"
    if app.exists():
        shutil.rmtree(app)
    contents = app / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    universal(arguments.binary, contents / "MacOS" / EXECUTABLE)
    with (contents / "Info.plist").open("wb") as plist:
        plistlib.dump(info_plist(version()), plist)
    run("plutil", "-lint", str(contents / "Info.plist"))
    icon(contents / "Resources" / "AppIcon.icns")
    sign(app, identity)
    archive(app, arguments.output_dir, "-signed" if identity else "-adhoc")
    return app


def notarize(arguments: argparse.Namespace) -> Path:
    app = arguments.app
    upload = arguments.output_dir / f"{app.stem}-upload.zip"
    run("ditto", "-c", "-k", "--keepParent", str(app), str(upload))
    run(
        "xcrun", "notarytool", "submit", str(upload),
        "--key", str(arguments.key), "--key-id", arguments.key_id,
        "--issuer", arguments.issuer, "--wait",
    )
    upload.unlink()
    run("xcrun", "stapler", "staple", str(app))
    run("spctl", "--assess", "--type", "execute", "--verbose=2", str(app))
    return archive(app, arguments.output_dir, "")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    built = commands.add_parser("build", help="make and sign the .app")
    built.add_argument("binary", type=Path, nargs="+", help="one or two release executables")
    built.add_argument("--output-dir", type=Path, default=Path("dist"))
    built.add_argument("--adhoc", action="store_true", help="sign without a certificate")
    signed = commands.add_parser("sign", help="re-sign a bundle with a Developer ID identity")
    signed.add_argument("app", type=Path)
    signed.add_argument("--identity", required=True)
    notarized = commands.add_parser("notarize", help="notarize, staple and zip a signed .app")
    notarized.add_argument("app", type=Path)
    notarized.add_argument("--output-dir", type=Path, default=Path("dist"))
    notarized.add_argument("--key", type=Path, required=True, help="App Store Connect API key (.p8)")
    notarized.add_argument("--key-id", required=True)
    notarized.add_argument("--issuer", required=True)
    arguments = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("bundle.py runs on macOS")
    if arguments.command == "build":
        if len(arguments.binary) > 2:
            raise SystemExit("pass one executable, or one per architecture")
        arguments.output_dir.mkdir(parents=True, exist_ok=True)
        build(arguments)
    elif arguments.command == "sign":
        sign(arguments.app, arguments.identity)
    else:
        arguments.output_dir.mkdir(parents=True, exist_ok=True)
        notarize(arguments)


if __name__ == "__main__":
    main()
