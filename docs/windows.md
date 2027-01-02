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
| Grid thumbnails | `<folder>\.maple\thumbs`, shared with the other Maple apps |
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

The Store signs one `.msixbundle` containing both native architectures. The manifest, artwork and Windows SDK packaging scripts live under `src/desktop/packaging/msix`. The package identity is `53436HelixTen.MapleRawPhotoEditor`, published by Helix Ten as **Maple: Raw Photo Editor** (Store ID `9P1D8BCHZR93`).

### What ships

- Each push to `main` queues a Windows beta in `release.yml`, including merges that only change other platforms. Both native builds run the desktop tests and verify the executable architecture. The app shows the version from `src/maple/package.json` with a `-beta.<run number>` suffix. Only the **Maple Windows Beta** package flight can receive this build.
- A stable `vX.Y.Z` tag targets the product submission. The optional `MSSTORE_FLIGHT_ID` overrides the destination for stable tags only. Keep it unset for normal releases. Store visibility follows the product's settings in Partner Center.
- A manual run with empty inputs produces a bundle without submitting. Pull requests and prerelease tags never submit. The Windows installer signing, Mac archive and GitHub release jobs do not run on a push to `main`.

The build and bundle jobs have no Store credentials. The `windows-store-bundle` artifact contains the exact file used by the submission job. To keep stable and beta packages in increasing order even when the app version stays the same, both use the release workflow run number. Run 42 becomes `1.0.42.0`, and run 65536 becomes `1.1.0.0`. The last component is reserved for the Store. Rerunning a workflow retains its number. Start a fresh run for a new package.

### First publication

1. In Partner Center, create the **Maple Windows Beta** known user group with the testers' personal Microsoft accounts. In the first submission, set **Pricing and availability → Visibility → Private audience** to that group. Save its numeric group ID in the repository Actions variable `MSSTORE_BETA_GROUP_ID`.
2. Upload the bundle from a fresh run to the first submission. Complete the listing, properties, age rating, pricing and submission options, then submit for certification. Leave `MSSTORE_PRODUCT_ID` unset until the private submission is published. Microsoft requires this first submission before [package flights](https://learn.microsoft.com/en-us/windows/apps/publish/package-flights) are available.
3. Link the publisher's Entra tenant in Partner Center and give the CI application the Manager role. Allow only the `main` branch and `v*` tags in the GitHub `microsoft-store` environment. Store `MSSTORE_TENANT_ID`, `MSSTORE_CLIENT_ID`, `MSSTORE_CLIENT_SECRET` and `MSSTORE_SELLER_ID` there as secrets. Renew the client secret before it expires.
4. Once the private submission is published, set the repository Actions variable `MSSTORE_PRODUCT_ID` to `9P1D8BCHZR93`. The next push to `main` creates the first beta flight if there are no flights yet. Later runs look up the flight by its exact name and group. No beta flight ID needs to be copied to GitHub.

Testers install Maple from the private Store listing with the account in the group. The Store delivers certified updates through its usual update mechanism. Add or remove testers in the known user group. Keep testers out of higher-ranked flights that would take precedence.

### If a submission stops

The submit job serializes writes and checks the destination before calling `msstore publish --replacePackages`. A missing or ambiguous flight, an unexpected audience, an existing draft or a failed submission stops the upload. The one exception is the empty draft Partner Center opens with a new flight, which the first upload fills. Check Partner Center before retrying. CI waits up to two hours for an earlier flight submission to clear. If that times out, rerun the failed submit job after certification finishes, provided a newer build has not already shipped. Removing `MSSTORE_BETA_GROUP_ID` pauses beta submissions. Removing `MSSTORE_PRODUCT_ID` pauses all Store uploads.
