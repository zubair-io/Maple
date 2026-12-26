# Maple Syrup: the desktop app on macOS

On a Mac the [GPUI desktop app](../../README.md) is its own app, **Maple Syrup**
(`app.justmaple.maplesyrup`, #6790). It installs beside the store app (Maple,
`app.justmaple.aperture`), which stays the Mac, iPad and iPhone app. The two share no
bundle ID, settings or cache: the store app is sandboxed in its own container, and Maple
Syrup keeps its settings in `~/Library/Application Support/Maple` and its caches in
`~/Library/Caches/Maple`. Both read and write the same XMP sidecars.

The name is not final; it lives in `DISPLAY_NAME` in [`bundle.py`](bundle.py). The
bundle ID is fixed once people install it.

## Build

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --locked --release \
    --manifest-path src/desktop/Cargo.toml --bin maple-desktop --target "$target"
done
python3 src/desktop/packaging/macos/bundle.py build \
  src/desktop/target/aarch64-apple-darwin/release/maple-desktop \
  src/desktop/target/x86_64-apple-darwin/release/maple-desktop --output-dir dist
```

`build` joins the two executables into one universal binary with `lipo`, writes the
`Info.plist`, makes `AppIcon.icns` from the store app's icon set with `iconutil`, signs
the bundle with the hardened runtime and this Mac's Developer ID certificate
(`tools/apple/mac-signing-identity.sh`) and zips it with `ditto`. It stops when there is no
certificate; `--adhoc` signs without one, for CI. The x86_64 build
needs `nasm` (`brew install nasm`). One executable also works, for a one-architecture
build.

The `Info.plist` lists Maple Syrup as an alternate handler for camera RAW, JPEG, PNG,
TIFF and WebP images and for folders, so Finder's **Open With** offers it without
taking over the default app. Finder and the Dock hand files over through
`application:openURLs:`; the app opens a photo in its folder, or a folder in the
sidebar, as a drop on the window does (`open_with::finder_paths`).

## Sign and notarize

```bash
python3 src/desktop/packaging/macos/bundle.py sign "dist/Maple Syrup.app" --identity "Developer ID Application: …"
python3 src/desktop/packaging/macos/bundle.py notarize "dist/Maple Syrup.app" \
  --key AuthKey.p8 --key-id KEY_ID --issuer ISSUER_ID --output-dir dist
```

`notarize` submits to Apple's notary service, waits, staples the ticket, checks
Gatekeeper accepts the app and zips it. It uses the same Developer ID certificate and
App Store Connect API key as the store app's DMG in `release.yml`; a Developer ID app
needs no provisioning profile.

## CI

`desktop.yml`'s `macos-app` job runs on every change: it tests `bundle.py`, builds both
architectures, bundles the universal app, and opens a photo with it through Launch
Services (`open -a`), as Finder's Open With does. It passes when the app records the
photo's folder as the one it opened, and checks the original is unchanged. The ad hoc
build is uploaded as `maple-syrup-macos-adhoc`.

`macos-app-signing.yml` runs only on request, given a `desktop.yml` run id: in the
`apple-signing` environment, `sign-and-notarize.sh` signs that run's ad hoc build with
Developer ID, notarizes it and uploads `maple-syrup-macos-notarized`. Nothing is attached
to a release; publishing Maple Syrup is a separate decision.
