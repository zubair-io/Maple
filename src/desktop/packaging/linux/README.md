# Maple for Linux: packages

Maple for Linux is the [GPUI desktop app](../../README.md), the same `src/desktop`
crate as the Windows app (#6786). It replaced the egui Linux shell. The binary is
built as `maple-desktop` and installed as `maple`.

## Packages

Maple is packaged as a native `.deb` for Ubuntu 24.04, as an AppImage and as a
single-file Flatpak bundle. All three are built by `desktop.yml` from the same
Ubuntu 24.04 release executable, and each artifact has a `.sha256` file beside
it. The `.deb` and AppImage need glibc 2.39 or newer on the host; the Flatpak
brings its own through the `org.freedesktop.Platform` 25.08 runtime. The Flatpak
is a downloadable bundle, not a Flathub listing. Build them locally from a
release executable (the `.deb` needs `dpkg-dev`, the AppImage `squashfs-tools`
and the pinned [type2 runtime](https://github.com/AppImage/type2-runtime/releases/tag/20251108),
the Flatpak `flatpak-builder`, which installs the runtime and SDK from Flathub):

```bash
cargo build --locked --release --manifest-path src/desktop/Cargo.toml --bin maple-desktop
python3 src/desktop/packaging/linux/package.py deb --output-dir dist
python3 src/desktop/packaging/linux/package.py appimage --runtime runtime-x86_64 --output-dir dist
python3 src/desktop/packaging/linux/package.py flatpak --output-dir dist
```

All three install the same desktop integration: the `app.justmaple.aperture`
desktop entry, the Maple icon and file associations, so **Open With → Maple**
works from a file manager and opens the photo's folder with that photo selected.
The associated MIME types are the formats the app opens (`LINUX_TYPES` in
[`src/open_with.rs`](../../src/open_with.rs), checked against the extensions the
shell lists). RAW types that shared-mime-info does not define are declared by
Maple's own MIME package, [`app.justmaple.aperture.xml`](app.justmaple.aperture.xml).
The `open_with` unit tests fail if the desktop entry or the MIME package drifts
from that table, and on Linux they also check the system MIME database knows
every other type.

- **`.deb`:** `sudo apt install ./maple_<version>_amd64.deb`. Installing a newer
  `.deb` the same way updates it; `sudo apt purge maple` removes it, and the
  desktop, MIME and icon caches refresh through dpkg triggers. The package
  depends on the Vulkan, Wayland, xcb and xkbcommon libraries Maple loads and
  recommends Mesa's Vulkan driver and `xdg-desktop-portal`.
- **AppImage:** run `install-maple-appimage.sh Maple-<version>-x86_64.AppImage`
  as your normal user. It extracts the AppImage into `~/.local/opt/maple-appimage`
  (no FUSE or root needed), installs the desktop entry, icon and MIME package
  under `$XDG_DATA_HOME`, and refreshes the user's caches. Running it again with
  a newer AppImage replaces the installation;
  `~/.local/opt/maple-appimage/install-maple-appimage.sh --uninstall` removes it,
  keeping any integration file changed since installation. The AppImage does not
  bundle graphics libraries; on Ubuntu 24.04 install
  `libvulkan1 mesa-vulkan-drivers libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libxcb1`.
- **Flatpak:** `flatpak install --user Maple-<version>-x86_64.flatpak`. The first
  install also downloads `org.freedesktop.Platform` 25.08 and its graphics
  extension from Flathub. Run it from the menu or with
  `flatpak run app.justmaple.aperture`; `flatpak uninstall --user --delete-data app.justmaple.aperture`
  removes it. The manifest, [`app.justmaple.aperture.yml`](app.justmaple.aperture.yml),
  repackages the release executable rather than rebuilding it and justifies each
  sandbox permission. Maple reads and writes the home directory, `/media`,
  `/run/media` and `/mnt`, because sidecars are written beside the originals and
  the document portal cannot create them.

All formats use the same desktop file ID, so a per-user AppImage or Flatpak
takes precedence over an installed `.deb` in menus and file associations.
Photos and XMP sidecars are never touched by install, update or removal.

## Diagnostics

`maple --diagnose` (for the AppImage,
`~/.local/opt/maple-appimage/usr/bin/maple --diagnose`; for the Flatpak,
`flatpak run app.justmaple.aperture --diagnose`) prints an installation report
without opening a window and without network access: the GPU adapter Maple would
use and whether it is Vulkan, the display session GPUI will use and whether it is
reachable (a set `WAYLAND_DISPLAY` means Wayland with no X11 fallback), the
runtime libraries that session loads, and whether the desktop portal file chooser
is available for the folder picker. GPUI has no other picker, so a missing portal
is a problem. It never starts the portal; an installed but inactive portal is
reported as activatable. Environment values and photo paths are never printed. It
exits 1 when it finds a problem that stops Maple from working, and 0 otherwise.

## Support matrix

[`support-matrix.json`](support-matrix.json) is the published support claim. The
table below is generated from it by
`python3 src/desktop/packaging/linux/support_matrix.py --write`, and CI fails if
they disagree. Every `ci-smoke` row becomes a CI container job, so a row cannot
claim automation that does not run. A `qualified` row requires an evidence link,
and none exists yet: physical Intel, AMD and NVIDIA GPUs under GNOME and KDE, on
Wayland and X11, still need qualification with visible photo pixels.

<!-- support-matrix:start -->

| Distribution     | Package  | Session                         | GPU                      | Status   |
| ---------------- | -------- | ------------------------------- | ------------------------ | -------- |
| Ubuntu 24.04 LTS | .deb     | X11 (Xvfb, no desktop shell)    | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | .deb     | Wayland (Weston nested in Xvfb) | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | AppImage | X11 (Xvfb, no desktop shell)    | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | AppImage | Wayland (Weston nested in Xvfb) | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | Flatpak  | X11 (Xvfb, no desktop shell)    | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | Flatpak  | Wayland (Weston nested in Xvfb) | Mesa llvmpipe (software) | ci-smoke |
| Ubuntu 24.04 LTS | .deb     | GNOME Wayland                   | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | .deb     | GNOME X11                       | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | .deb     | KDE Plasma Wayland              | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | .deb     | KDE Plasma X11                  | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | AppImage | GNOME Wayland                   | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | AppImage | GNOME X11                       | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | AppImage | KDE Plasma Wayland              | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | AppImage | KDE Plasma X11                  | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | Flatpak  | GNOME Wayland                   | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | Flatpak  | GNOME X11                       | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | Flatpak  | KDE Plasma Wayland              | Intel, AMD, NVIDIA       | untested |
| Ubuntu 24.04 LTS | Flatpak  | KDE Plasma X11                  | Intel, AMD, NVIDIA       | untested |

- **qualified**: Installed, launched and showing photo pixels on physical hardware; evidence linked.
- **ci-smoke**: Installed, launched, opened through Open With, updated (.deb from an older version; AppImage through its installed installer; Flatpak by installing the bundle recommitted as a newer build) and removed in a clean container by every Linux CI run, on Mesa llvmpipe software Vulkan. Proves startup and a committed window buffer, not photo pixels, desktop shell behaviour or GPU performance.
- **untested**: Not verified; no support claim is made.

<!-- support-matrix:end -->

## Qualification and CI

`desktop.yml` builds the release executable on Ubuntu 24.04, uploads it, and the
`linux-packages` job builds the `.deb`, AppImage and Flatpak from it. That job
extracts the `.deb` and launches it under Xvfb (`smoke.py`: a live window with the
launched PID, minimum size and Maple's `app.justmaple.aperture` window class),
then under Weston (`weston_smoke.py --accessibility`).

GPUI's Wayland client needs a seat, which Weston's headless backend does not
offer, so `weston_smoke.py` runs Weston's X11 backend inside a private Xvfb and
starts Maple with `DISPLAY` unset. `wayland_smoke.py` follows Maple's own xdg
toplevel and requires an acknowledged configuration and a committed content
buffer. With `--accessibility` it then runs `accessibility_smoke.py` over the
AT-SPI bus: it opens a staged RAW, sets Exposure through the slider's Value,
waits for the XMP autosave, presses Undo, picks More → Film → Kodak Portra 400
and waits for `photo:FilmLook` in the sidecar, then checks the original RAW bytes are
unchanged. It needs dbus-python and runs inside `dbus-run-session`.

Each package then runs `install_smoke.py` in a clean `ubuntu:24.04` container
(`linux-package-smoke`): install, `--diagnose` before and after the runtime
libraries are present, file associations, X11 and Wayland launch of the installed
executable, an **Open With** launch through the installed desktop entry, an update
and removal. The Flatpak runs the same checks through `flatpak run` in a
privileged container with a system D-Bus, because bubblewrap and Ubuntu's
`flatpak run` need them.

Run the checks locally:

```bash
python3 src/desktop/packaging/linux/smoke.py /path/to/maple
python3 src/desktop/packaging/linux/wayland_smoke.py /path/to/maple   # on a live Wayland desktop
dbus-run-session -- python3 src/desktop/packaging/linux/weston_smoke.py /path/to/maple --accessibility
python3 -m unittest discover -s src/desktop/packaging/linux
```

Each check stops only the process it launched. These establish startup, buffer
submission and the accessible editing path on software Vulkan, not camera colour,
physical-GPU performance or full screen-reader qualification.
