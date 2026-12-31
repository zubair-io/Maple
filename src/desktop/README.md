# Maple desktop shell (GPUI)

One Rust desktop shell for Windows, Linux and macOS on the Maple core, drawn with
[GPUI](https://gpui.rs) (the UI framework of the Zed editor). It is the
Windows app Maple releases: it replaced the WinUI 3 shell (#6470, #6641). The
SwiftUI Apple app and the Compose Android app stay. It is also Maple for Linux,
packaged as a .deb, AppImage and Flatpak (see
[packaging/linux/README.md](packaging/linux/README.md)). On macOS it is bundled as its
own app, Maple Syrup (`app.justmaple.maplesyrup`), beside the store app (see
[packaging/macos/README.md](packaging/macos/README.md)); it is not released yet.

What it does today: add a folder (it reopens the last one at launch) or open a single
photo, both from the foot of the sidebar, show
every photo in a virtualised grid with a 1,280 px preview of the selected photo
beside it, and fill the window with that photo in Preview (Enter or a
double-click; Esc returns to Browse). Arrow keys move the selection. The pencil
in Preview opens the editor: the photo developed on the GPU under a floating panel of
sliders and a tool rail (Light, Color, Effects, Detail, Crop, and More for Tone Curve,
Film, Lens, Geometry, Mask and Heal), saved to the XMP sidecar when each drag ends. Dragging a
slider hides everything but that slider. Under 760 points wide the rail runs along the
window's foot. The path line stays at the foot over the photo: pressing the photo's name
(or Esc) leaves the editor, and pressing a folder goes back to its photos.

- **Commands** live in one table (`src/commands.rs`): the keymap, the macOS menu
  bar and the menu bar drawn inside the window on Windows and Linux are built
  from it.
- **Sidecars** are read and written through `maple-sidecar`, the store shared with the
  core's sidecar tests; each tile's accessible name carries its rating, flag and
  whether it has edits.
- **Settings** are one JSON file (`desktop-settings.json` under Application
  Support, `%APPDATA%\Maple` or `$XDG_CONFIG_HOME/Maple`; `MAPLE_SETTINGS_DIR`
  overrides it). Every write reloads it first. A `--bench` run never touches it.
- **Diagnostics** go to `maple.log` in the cache folder through one background
  writer that drops lines rather than stall a frame. A panic, or on Windows any
  exception nothing caught, is written there before the app ends (`crash`): the
  thread, the message or C++ type, the module that threw it and the stack as
  `module+offset`, which the CI run's `windows-symbols` artifact turns into lines.

- **Pixels** come from `raw-core`: a RAW's embedded camera preview, read by
  seeking, a develop through the server's preview chain when the RAW has none,
  or a raster's full decode, upright by EXIF orientation. At most four
  full-size decodes run at once. An edited photo is developed with its edits.
- **Loading** goes through `maple-browse` (#6463): each frame the grid names the
  tiles it wants (visible, then a page ahead, then a page behind) and queued work
  nobody wants any more is dropped before it starts; decoded tiles live under a
  256 MB budget that never evicts what is on screen; thumbnails are kept as small
  JPEGs in the packed hot tier (`~/.cache/Maple/desktop-thumbs`,
  `~/Library/Caches/Maple/desktop-thumbs`, `%LOCALAPPDATA%\Maple\desktop-thumbs`;
  `MAPLE_THUMB_CACHE` overrides it).
- **Editing** draws through one `EditorCanvas` trait (`src/editor/canvas.rs`).
  The copy-back backend develops each slider tick with `maple-gpu-preview`, the
  resident GPU preview, into a BGRA texture sized for the
  viewport, reads it back through two staging buffers without stalling, and hands
  it to GPUI as an image. A drag develops at half the viewport's long edge; 150 ms
  after the last tick a full-size refine replaces it. Only the newest tick is
  developed. Photos the GPU chain cannot take, and every machine without a GPU,
  develop on the CPU instead. The `editor-canvas` example already shares raw-gpu's
  texture with the window without a copy; moving that path behind `EditorCanvas`
  is #6533.
- **Design tokens** are read from `raw_core::transit_tokens` (Transit 2), with
  Lato from `src/apple/Maple/Resources/Fonts`.

GPUI 0.3 follows the latest stable Rust, so this crate pins 1.100.1 in its own
`rust-toolchain.toml` (the core workspace pins 1.98.1). On Linux it needs the
X11/Wayland/xkbcommon development packages and a Vulkan driver (see
`.github/workflows/desktop.yml`).

The sidebar, the info panel and the editor's panels scroll through
[`transit-gpui`](https://github.com/zubair-io/transit-gpui), which pins one exact GPUI
version, so the two move together. The photo grid has its own scrolling: don't wrap it.

```bash
cargo run --release --manifest-path src/desktop/Cargo.toml -- ~/Pictures/shoot

# A 2,000-photo benchmark folder: 12 distinct 24 MP DNGs with camera previews, hard-linked.
cargo run --release --manifest-path src/desktop/Cargo.toml --example fixture-folder -- /tmp/fixture 2000 12

# Open it, wait for the first screen of tiles, scroll to the end at 3,000 px/s, write one JSON row, quit.
MAPLE_THUMB_CACHE=/tmp/thumbs cargo run --release --manifest-path src/desktop/Cargo.toml -- \
  /tmp/fixture --bench /tmp/bench.json --scroll-speed 3000

# Slider ticks through the editor's canvas on a RAW: frame times per phase as JSON.
cargo run --release --manifest-path src/desktop/Cargo.toml --example editor-bench -- \
  photo.dng --long-edge 1600 --bench /tmp/editor.json

# Every tile of a folder without a window, cold then warm.
cargo run --release --manifest-path src/desktop/Cargo.toml --example tile-throughput -- /tmp/fixture
```

### Headless checks

A build with `--features headless` opens the app in GPUI's headless platform: no
X server, compositor or screen recording. It plays a script, then writes the
window as a PNG (`--snap`) and its accessibility tree as JSON (`--tree`: each
control's role, name, state and bounds in device pixels). It reads and writes
none of the user's settings, only those in `MAPLE_SETTINGS_DIR` when that is set. `--size` sets the window in points (default
1440x900) and `--scale` the pixel density (default 1).

```bash
cargo run --manifest-path src/desktop/Cargo.toml --features headless -- \
  /tmp/fixture --script src/desktop/tests/headless/open-photo.json --snap /tmp/end.png --tree /tmp/end.json
```

A script is a JSON list of steps, each one of: `{"click": "View"}` and
`{"double_click": "IMG_00000.dng"}` (the first control with that accessible
name), `{"click_at": [x, y]}`, `{"key": "ctrl-i"}`, `{"type": "text"}`,
`{"scroll": {"by": [0, -600], "at": [700, 400]}}`,
`{"hold": {"from": [x, y], "to": [x, y]}}` (a drag held until the next click),
`{"wait": 500}` (ms),
`{"snap": "a.png"}` and `{"tree": "a.json"}`. After each step the app runs until
it has drawn no frame for a second (30 s at most); thumbnails and previews decode
on worker threads, so use `wait` when a slow decode must land first. Linux
renders with wgpu (lavapipe or llvmpipe without a GPU) and macOS with Metal;
Windows has no headless renderer in GPUI 0.3, so there `--tree` and scripts work
but `--snap` fails. CI walks the benchmark fixture this way on Linux and macOS
and keeps the PNGs and trees as the `desktop-headless-*` artifact.

The benchmark row: `launch_to_first_frame_ms`, `launch_to_first_screen_ms` (every
visible tile has pixels), the scroll's frame intervals (`frame_ms_*`,
`dropped_frames` over 1.5 × 16.7 ms), the time the browser spends building its
element tree per frame (`view_build_ms_*`), how many frames showed a tile without
pixels, and peak resident memory (Linux and macOS). Frame intervals only mean something on
a real GPU: under Xvfb with Mesa's software Vulkan every frame takes ~48 ms, even
for an empty window.

## Windows icon, installer and signing

This crate is the Windows app Maple releases (#6641). The WinUI app it replaced is gone from the repository.

A Windows build carries the Maple icon (`build.rs` compiles `assets/maple.ico` into the executable as icon resource 1, which GPUI also uses for the window) and, in release, opens no console. Started from a terminal it borrows that terminal's console for its usage error and diagnostics.

`installer/maple.iss` is an Inno Setup script for a per-user install with no UAC prompt. The payload is the one executable, installed as `Maple.exe`, so CI links the C runtime statically (`RUSTFLAGS=-C target-feature=+crt-static`) and the app starts on a PC with no Visual C++ runtime. The script keeps the WinUI installer's AppId, name and folder, so it upgrades a WinUI install in place: it first runs that install's own uninstaller, which removes exactly the files the WinUI installer wrote and its `bin` entry on the user PATH. The `maple` command-line shim and `maple-cli.exe` are no longer installed.

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --bin maple-desktop
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DAppVersion=0.0.0 installer\maple.iss
```

- `windows.yml` builds, tests and packages on x64 and arm64 Windows runners and uploads an unsigned installer from each (`windows-installer-unsigned-x64`, `-arm64`). Its `Windows result` job is a required check.
- `desktop.yml` builds and tests the same crate on Linux and macOS, then builds the Linux .deb, AppImage and Flatpak and smoke-tests them (X11, nested Weston with an AT-SPI walk, and clean distro containers).
- `release.yml` builds both architectures in `windows-build` (no secrets), and `windows-app` signs the executable and the installer with Azure Trusted Signing on an x64 runner. It attaches `MapleSetup-<arch>-<version>.exe` and `Maple-Windows-<arch>-<version>.zip` to the release, the names the WinUI app used.
