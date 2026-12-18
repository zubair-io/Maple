# Windows app

The Windows product is the **Rust desktop shell** in `src/desktop`: one Rust program drawn with [GPUI](https://gpui.rs) that links the shared core (`raw-core`, `raw-gpu`) as ordinary cargo dependencies. It replaced the WinUI 3 app (#6641), and the WinUI source was removed from the repository in #6716. The same crate builds and is tested on Linux and macOS, where it is not a release surface.

How the shell is put together (commands, loading, the editor canvas, settings, diagnostics, benchmarks) is in [`src/desktop/README.md`](../src/desktop/README.md). This page covers what is specific to Windows.

## What ships

- One executable, installed as `Maple.exe`. There is no runtime to install beside it: CI links the C runtime statically (`RUSTFLAGS=-C target-feature=+crt-static`), so the app starts on a PC with no Visual C++ runtime.
- A per-user Inno Setup installer (`src/desktop/installer/maple.iss`) with no UAC prompt, for x64 and arm64. It keeps the application identity, name and install folder the WinUI installer used, so it upgrades a WinUI install in place: it first runs that install's own uninstaller, which removes exactly the files the WinUI installer wrote.
- The Maple icon (`src/desktop/assets/maple.ico`), compiled into the executable by `build.rs` as icon resource 1, which GPUI also uses for the window.
- No console window in release. Started from a terminal, the app borrows that terminal's console for its usage error and diagnostics.

The `maple` command-line shim and `maple-cli.exe` are not installed on Windows.

## Talking to the core

There is no FFI boundary on Windows. The app calls `raw-core` and `raw-gpu` as Rust crates, reads and writes sidecars through the `maple-sidecar` crate (`src/raw-pipeline/maple-sidecar`) and develops photos through the same wgpu chain as every other platform. Constants and schemas that other platforms receive through generated files are read from `raw-core` directly.

`src/desktop` is its own cargo workspace. Its `[patch.crates-io]` table repeats the core workspace's patched crates, because a patch reaches only the workspace that declares it (see `CONTRIBUTING.md`).

## File Explorer integration

- **Open with.** At launch the installed app registers a per-user ProgID (`Maple.Exposure.Image`) and adds it to `OpenWithProgids` for each photo extension it opens, so Maple appears in Explorer's "Open with" list. The uninstaller removes the key. The Microsoft Store package skips that registration, because a packaged app's registry writes never reach Explorer; its manifest declares the same extensions instead, and a unit test keeps the two lists equal. Opening a photo that way starts Maple on that photo's folder with the photo selected.
- **Drop in.** A folder dropped on the window opens it; a photo dropped on the window opens its folder on that photo.
- **Drag out.** Dragging photos out of the grid hands Explorer the files with their sidecars, as a copy (`src/desktop/src/drag_out.rs`).
- **Show in Explorer** and **Move to Trash** (the Recycle Bin, with Maple's own `.maple/trash` as the fallback on a volume that has none).

## Where things are kept

| What            | Where                                                      |
| --------------- | ---------------------------------------------------------- |
| Settings        | `%APPDATA%\Maple\desktop-settings.json`                    |
| Grid thumbnails | `%LOCALAPPDATA%\Maple\desktop-thumbs` (packed hot tier)    |
| Shared previews | `<folder>\.maple\thumbs`, shared with the other Maple apps |
| Presets         | `%LOCALAPPDATA%\Maple\Presets`                             |
| Export recipes  | `%LOCALAPPDATA%\Maple\exports\recipes.json`                |
| Log             | `maple.log` in the cache folder                            |

Every cache, its key and its invalidation trigger is tabulated in [caching.md](caching.md).

## Build and run

On Windows with the MSVC toolchain and NASM (x64 only, for the AV1 encoder's assembly):

```powershell
cargo run --release --manifest-path src/desktop/Cargo.toml -- C:\Photos\shoot

# The installer
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --manifest-path src/desktop/Cargo.toml --bin maple-desktop
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DAppVersion=0.0.0 src\desktop\installer\maple.iss
```

The crate pins Rust 1.100.1 in its own `rust-toolchain.toml`, because GPUI follows the latest stable Rust (the core workspace pins 1.98.1).

## Tests

`cargo test --manifest-path src/desktop/Cargo.toml` runs the unit tests and the GPU integration tests under `src/desktop/tests`. The relocate tests replay the shared file-operation corpus (`test-fixtures/file-operations/cases.json`), and the outside-rename tests replay the shared rename-reconcile corpus, so Windows file operations are held to the same cases as the Apple app.

## CI

`.github/workflows/windows.yml` runs on x64 (`windows-latest`) and arm64 (`windows-11-arm`). Each architecture checks formatting, runs clippy with warnings as errors, runs the app's tests and the `raw-core` unit tests, builds the release executable, verifies its architecture (`src/desktop/scripts/verify-native-architecture.ps1`), opens a generated folder in a real window to record a benchmark row, builds an unsigned installer, and packs the Microsoft Store MSIX with a stand-in identity, which checks its manifest, icons and resource index. The installer and the benchmark row are uploaded as `windows-installer-unsigned-<arch>` and `windows-bench-<arch>`.

The stable `Windows result` check is required on `main`. It requires both architectures to succeed whenever a change touches `src/desktop/` or the core the app builds on. The benchmark row is recorded, never compared: the runners have no physical GPU.

`.github/workflows/desktop.yml` builds and tests the same crate on Linux and macOS.

## Release and signing

`.github/workflows/release.yml` builds both architectures in `windows-build`, which holds no secrets, and `windows-app` signs the executable and the installer with Azure Trusted Signing on an x64 runner. It attaches `MapleSetup-<arch>-<version>.exe` and `Maple-Windows-<arch>-<version>.zip` to the release. Both installers share one application identity and install folder, so installing arm64 over an x64 installation upgrades the app in place.

## Microsoft Store

The Store build is an MSIX package of the same `Maple.exe`, one per architecture, bundled into one `.msixbundle` (#6724). Everything for it lives in `src/desktop/packaging/msix`: the manifest (`AppxManifest.xml`), the icons, `build-msix.ps1` (fills in the identity and version, builds the resource index with `makepri`, packs with `makeappx`) and `bundle-msix.ps1`. Both need the Windows SDK. The package is not signed: the Store signs what it publishes. Its version is the product's `X.Y.Z` with a `.0` revision, which the Store requires.

`release.yml` adds two jobs:

- `windows-store-package` packs both unsigned builds from `windows-build` and bundles them as the `windows-store-bundle` artifact. It holds no secrets and runs once the Partner Center identity is set in the repository variables. A tag run uses the tag's version; a manual dry run uses the version in `src/maple/package.json`.
- `windows-store-submit` sends that bundle to Partner Center with the Microsoft Store Developer CLI (`msstore publish --replacePackages`). It runs only for a stable release tag, in the `microsoft-store` environment, and only once `MSSTORE_PRODUCT_ID` is set. With `MSSTORE_FLIGHT_ID` set it submits to that package flight, which only the flight's testers receive; without it, it submits to the product's own submission. The Store then certifies the submission, which can take from hours to a few days.

### Testing before launch

Package flights need a published submission first, so the first test round uses the listing itself: set its visibility to **Private audience** (Partner Center, Pricing and availability), which hides it from the Store and offers it only to the people in a known user group, through the listing's direct link. Once the app is public, set `MSSTORE_FLIGHT_ID` so that release builds reach only the flight group's testers, and publish to everyone from Partner Center.

### One-time setup in Partner Center

1. **Reserve the name.** Apps and games, New product, MSIX or PWA app, reserve "Maple".
2. **Note the identity.** Product management, Product identity shows `Package/Identity/Name`, `Package/Identity/Publisher` and `Package/Properties/PublisherDisplayName`. Save them as the repository variables `MSSTORE_IDENTITY_NAME`, `MSSTORE_PUBLISHER` and `MSSTORE_PUBLISHER_DISPLAY_NAME`. They are public, not secrets.
3. **Make a tester group.** Customers, Known user groups (also offered when you make a flight): add the testers' Microsoft account email addresses.
4. **Make the first submission by hand.** The submission API cannot create an app's first submission. Run a release, or a manual `release.yml` dry run, download the `windows-store-bundle` artifact, and upload it in a new submission with the listing, age rating, pricing, and visibility set to Private audience for the tester group. Choose the version with care: the Store takes each package version once, so a bundle from a dry run carries the version the next release tag will have.
5. **Connect CI.** Account settings, User management, Microsoft Entra applications: add a new application with the Manager role (the account needs to be linked to a Microsoft Entra tenant first) and create a key. Save as secrets of a GitHub environment named `microsoft-store`: `MSSTORE_TENANT_ID`, `MSSTORE_CLIENT_ID`, `MSSTORE_CLIENT_SECRET`, and `MSSTORE_SELLER_ID` (Account settings, Legal info, Developer, Seller ID). Keys expire: renew the secret before the date Partner Center shows.
6. **Turn on submissions.** Save the Store ID (Product identity, for example `9N...`) as the variable `MSSTORE_PRODUCT_ID`. From the next stable release tag on, CI submits. After launch, make a package flight for the tester group and save its ID as `MSSTORE_FLIGHT_ID` (`msstore flights list <product id>` prints it).
