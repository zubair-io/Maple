# Apple platform

Everything Apple lives under `src/apple/`: one Xcode project (`Maple.xcodeproj`) that ships a single universal app — product name **Maple**, bundle id `app.justmaple.aperture`, running on macOS, iPhone and iPad from one target — plus its unit and UI test bundles. The app is local-only: it edits photos in local folders, SMB shares and Apple Photos, and never talks to a Maple server; server libraries are the Just Maple app's job. Almost none of the interesting code is in the Xcode target: the domain lives in local Swift packages under `src/apple/Packages/` (`MapleCore`, `MapleUI`, `MapleMCP`), and all the image math lives in Rust, linked as a static library through `Frameworks/RawPipeline.xcframework`. Those `.a` slices and the generated `RawPipeline.h` headers are gitignored (the static libs are 200–500 MB each), so a fresh clone must build them once with `scripts/build-xcframework.sh` before Xcode can link or SwiftPM can compile. The editor renders through the Rust FFI — either the wgpu GPU path presenting straight into a `CAMetalLayer`, or a CoreImage CPU fallback — never through hand-written Apple render kernels, which were all deleted once the Rust chain subsumed them.

## The Xcode project

Three native targets, one committed scheme.

| Target       | Product          | Bundle id                | Platforms          | Deployment            |
| ------------ | ---------------- | ------------------------ | ------------------ | --------------------- |
| Maple        | app              | `app.justmaple.aperture` | macOS, iOS, iPadOS | macOS 14.0 / iOS 26.0 |
| MapleTests   | unit-test bundle | `…aperture.Tests`        | macOS, iOS         | —                     |
| MapleUITests | UI-test bundle   | `…aperture.UITests`      | macOS, iOS         | —                     |

The app target links the MapleCore and MapleUI package products; MapleCore brings its own modules (see below) and MapleMCP's agent-bridge products with it.

The **Maple** scheme under `Maple.xcodeproj/xcshareddata/xcschemes/` owns the MapleTests + MapleUITests test action, neither skipped. Its test action pre-sets `MAPLE_UITEST_FIXTURE_ROOT` to the repo's `test-fixtures/raws` and `MAPLE_UITEST_GOLDENS_ROOT` to `MapleUITests/Goldens`, so a test run from Xcode finds fixtures without extra arguments.

### Info.plist

The app target sets `GENERATE_INFOPLIST_FILE = YES` **and** `INFOPLIST_FILE = Maple-Info.plist` — Xcode merges the two. The synthesized half comes from `INFOPLIST_KEY_*` build settings: display name "Maple", photography app category, photo-library, Bluetooth and local-network usage strings, `NSBonjourServices = _smb._tcp`, the three bundled font files (`Lato-Regular`, `Lato-Bold`, `Merriweather-Bold`, registered at runtime from `MapleApp.init`), and the supported orientations. `Maple-Info.plist` carries only the keys Xcode's synthesizer refuses to allowlist: the `maple://` URL scheme (`CFBundleURLTypes`), the `CFBundleDocumentTypes` claims that put Maple in Finder's "Open With" (`public.camera-raw-image` plus JPEG/PNG/HEIC/HEIF/TIFF, both role `Viewer` / rank `Alternate`), the exported photo-selection type, `NSAllowsLocalNetworking` (a drone serves its files over plain HTTP), and `LSSupportsOpeningDocumentsInPlace`.

Build provenance keys (`MapleBuildGitSHA` and `MapleBuildDate`) are stamped directly into the generated `Info.plist` at build time by the "Stamp build provenance" Run Script phase. To prevent race conditions with Xcode's `ProcessInfoPlistFile` during parallel or incremental builds, the phase declares `$(TARGET_BUILD_DIR)/$(INFOPLIST_PATH)` as an input path in its `inputPaths` array, guaranteeing that Xcode finishes generating the plist before stamping begins (#4183).

The app's entitlements (`Maple/Maple.entitlements`) request the sandbox, the App Group `group.app.justmaple.aperture`, app-scope bookmarks, user-selected read/write, network client (SMB and the panorama runtime download), network server (the opt-in loopback MCP listener), the `…aperture.shared` keychain group, extended virtual addressing and increased memory limit (100 MP RAWs), and `com.apple.security.cs.disable-library-validation` — needed because panorama stitching `dlopen`s a Microsoft-signed ONNX Runtime dylib. iPhone and iPad builds use `Maple/Maple-iOS.entitlements` instead: the App Group, the keychain group and the memory entitlements, plus Hotspot Configuration, which lets the drone import join the drone's Wi-Fi.

## Drone import

A folder's head has an Import button on iPhone and iPad. It opens the drone over the whole screen, and what is chosen there is copied into that folder (#5877). Close, top right, goes back to the folder.

1. **Find.** `MapleDJI` looks for the drone over Bluetooth. The first time, the reader holds the drone's power button to accept the phone. Maple then knows itself to the drone by a random identity kept in the app's defaults.
2. **Join.** The drone gives its Wi-Fi name and password over Bluetooth and iOS asks before joining. Maple never stores the password. The network is removed again when the import ends or fails, or when the screen is closed with nothing copying, so the phone goes back to its own Wi-Fi. A drone that asks for encrypted pairing is not supported yet; the reader joins its Wi-Fi by hand from there on.
3. **Read.** Photos and videos come from the drone's own list and show at once. A page of that list that gets lost is asked for again, a record that makes no sense is left out, and what was read before a failure stays; the screen then says the list is short and offers "Copy details" for a report, with no names or times in it. The newest report is also kept in the app's container as `Library/Application Support/Drone Imports/last-photo-list.txt`, where `xcrun devicectl device copy from` can fetch it. "Copy details" is also there as long as nothing but panoramas has turned up. The internal storage's list is asked for as soon as the Wi-Fi is joined, before the file server is used, and each new try starts a new connection. A drone whose beacon does not say that its files already go over Wi-Fi is first asked to send them that way (`DJILinkSwitch`); a drone that already knows this phone is asked for its list even if it does not agree. A Mavic 4 Pro that was just switched on lists its photos only after this step. The report names the drone's state before and after. The same list names the panoramas, by the picture the drone made of each or, when it made none, by their folder; each folder is then looked up while the reader is already choosing. A finished picture whose originals are gone shows as a photo. When the list is short, names no panorama or names one in a way Maple cannot place, each possible folder is asked for as well, which takes minutes.

   The list is read twice, as DJI's own app can (`DJIListMode`). The first time the drone names one picture for each interval or burst shoot; the second time, after the panoramas are looked up, it names every file. Pictures that share a number, `DJI_<time>_0286_D_001`, `…_002` and on, become one item, tagged SERIES with their count. So do pictures that each have a number of their own, as a Mavic 4 Pro's brackets do: what the first list left out joins the picture beside it, by number and time, that stands for it there (`DJISeries.runs`). A shoot that shares a number is also followed by name on the file server to its last picture. Until the second list is read, a photo can be chosen but not copied, on whichever storage it is: it may stand for a shoot. If the drone refuses the second list, what the first one gave stays and the report says so. A video's record holds its length, its size and where in the file a picture of it lies, which is the tile's picture. The record's size starts over at 4 GB, so each video is measured on the file server. Videos sit behind a Photos and Videos switch, which is there when a storage holds both; "Select all new" and "Select day" choose only from the side that shows.

4. **Copy.** Files are copied byte for byte into the folder, the originals of a panorama or a series into a folder of their own. The picture the drone made of a panorama goes in with them when there is one: it lies among the camera's photos as `DCIM/DJI_001/DJI_<time>_0437_D.JPG`, with the panorama's number and the second its first original was taken. It is never handed to the stitcher. Each is checked for its size, and for being a whole image or video, before it counts and only then takes its name. A file that does not come is asked for once more in pieces of 16 MB, and if the drone still answers for the folder it is left out and the rest goes on, until three in a row do not come. A panorama that cannot be read is left out too. The list's connection stays open meanwhile, so the drone keeps hearing from this device. An import that ended early can be carried on: Maple joins the drone's Wi-Fi again, pairs again over Bluetooth if that fails, and checks the file server before it copies; the item the import ended in goes last. Why each import ended is kept beside the list's report as `last-imports.txt`, and "Copy details" hands it over. Before the first file, up to 60 previews that the grid has not shown yet are read; a tile that still has none takes its picture from the copy. A video comes in pieces of 64 MB and carries on from the last whole piece; until it is all here it waits in the app's caches (`DJIParts`), and a new import drops those it does not go on with. No file on the drone is ever changed or removed.

What was imported is remembered per drone, so it shows as "In Maple" the next time.

`DJIDroneSession` (`Packages/MapleDJI`) is the engine and knows nothing of Maple. `DroneImportModel` (`MapleDroneUI`) puts it into the panel's words. The app passes in the destination folder and `DroneImportHooks`: what to do when originals land, how to show them, how to choose another folder, and how to stitch. `AppShell+DroneImport.swift` is Maple's side of those hooks. macOS has no Import button: Bluetooth access was refused there in testing.

In a debug build the design-audit hook holds each moment without a drone: `{"folder": "…", "drone": "copying"}`, with a name from `DJIDroneSession.PretendScene`.

## Colour grading and curves

`MuiColorGradingPanel` draws the zone grid and its wheels, and `EditorColorGrading.swift` supplies `Blending` and the tonal-zone strip; edge drags are measured in the strip's own named coordinate space and mapped by `ColorGradeZoneEdge` (MapleCore, tested) so the pivot follows the pointer, not the 22pt handle. `ToneCurveSection` adds the parametric split diamonds and mode toggle (`ToneCurveSplits`), and `ColorCurvesRibbonView` is the `8-Band Mixer | Color Curves` switch with six pills, knots, Lock Skin and the eyedropper, whose model is `ColorCurvePicker` (MapleCore). The eyedropper calls `maple_sample_color_curve_oriented` through `ColorCurveSample`.

`WhiteBalancePad.swift` is the temperature × tint pad, composed from MapleUI's `MuiPad2D` and mapped by `WhiteBalancePadMath` (MapleCore, tested against the web pad's positions). It writes through `ToolValueMapping.apply`, the sliders' path, inside one `commit()` … `endGesture()` pair per drag or held arrow key. The tone-curve plot's drag is `precisionDrag` (`PrecisionDragGesture.swift`): on iOS a UIKit recognizer that reports each touch's type, on the Mac a `DragGesture`. `PrecisionInputKind.curveHitRadius` turns that type into the grab radius and `ToneCurveEditing.press` decides between grabbing a point and adding one; the hover preview (`ToneCurveHoverPreview`, and `MuiPad2D`'s own ghost puck) runs the same rule from `onContinuousHover`, which a hovering Apple Pencil drives on iPad.

## Panorama seam regions

The merge preview's **Edit Seam Regions** opens `PanoSeamEditor`, a scrollable editor using MapleUI
Select, Input and Button controls. Its reference image is always the complete uncropped preview,
even with Auto Crop enabled. Source frame numbers follow the session's execution order; the picker
shows one-based numbers and source paths, while requests use zero-based indices.
A constrained preview that changes this frame order invalidates the draft.
If Create Panorama is waiting for that preview, invalidation also fails the waiting stitch before
any constrained request is submitted; the rejected preview's alignment is not adopted.

Choose Include (use this frame) or Exclude (avoid it), then drag a rectangle or enter whole-pixel
X, Y, Width and Height and choose Add Region. Numbered, labeled overlays and the coordinate list
identify regions without relying on color. Each region can be removed, and Clear Regions removes
the draft. Invalid coordinates and constrained-preview failures remain visible and accessible.

Edits only update `PanoMergeSession.options.seamConstraints`. **Preview Regions** explicitly
re-renders through `maple_pano_preview_constrained` on device, retaining the proxy-only preview's
resource requirements rather than developing/refining full-resolution frames. Closing the editor
and choosing **Create Panorama** submits the same draft through the
on-device stitcher. `SeamConstraintsRequest` retains version, reference canvas
dimensions and regions; Rust scales that canvas to the output, not Swift. Geometry or input
changes invalidate authoring. Pending or stale geometry, Tile and Boundary Warp
show why authoring is unavailable.

`PanoSeamEditorUITests` exercises the real merge sheet and accessibility controls on macOS and iOS
with the first three `test-fixtures/raws/pano_01` frames. Missing default fixtures skip; an explicitly
configured missing fixture root fails. Run it with the Maple scheme on macOS and an iPhone/iPad
simulator, alongside MapleCore's seam request, merge-session and stitcher tests.

## Local packages

### MapleCore

`src/apple/Packages/MapleCore` — swift-tools-version 6.1, language mode pinned to Swift 5. One package, nine modules, each a SwiftPM target under `Sources/<Module>` with its own library product. Dependencies only point down this list:

| Module              | Holds                                                                                                                                                                                                                                                                                                                                                               | Depends on                                                          |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| `MapleEditModel`    | The edit values: `AdjustmentModel`, local adjustments, mask groups, crop, perspective, tone curves, retouch spots, culling state, the tool model, and `Generated/` (codegen output). Foundation and CoreGraphics only.                                                                                                                                              | nothing                                                             |
| `MapleFormats`      | XMP serialization and passthrough, the sidecar stores and paths, metadata and capture-date readers, Live Photo container parsers, the `.maple/` derivative layout and thumbnail disk cache, and the contracts shared by every layer above: `AssetRef`, `ImageRef`, `ImageSource`, `ThumbnailSource`.                                                                | `MapleEditModel`, `RawPipeline`                                     |
| `MapleRender`       | The editor core: FFI wrapper, pipeline renderer, render actor, GPU live path, `EditSession`, `Editor/`, `Cache/`, `Masks/`, `Panorama/`, the exporter and export recipes. Owns the bundled Metal blob and built-in presets.                                                                                                                                         | `MapleEditModel`, `MapleFormats`, `RawPipeline`                     |
| `MapleSources`      | Local sources: `FilesystemSource`, bookmarks, the folder watcher, the app-support sidecar store, local file operations, trash, RAW+JPEG stacks, collision resolving, Maple ID derivation.                                                                                                                                                                           | `MapleFormats`, `RawPipeline`                                       |
| `MapleSourceSMB`    | `SMBSource`, SMB file operations, `SMBSidecarStore`, credentials. The only module that links AMSMB2.                                                                                                                                                                                                                                                                | `MapleSources`, AMSMB2                                              |
| `MapleSourcePhotos` | `PhotoKitSource`, the catalog and library, `PhotoKitSidecarStore`.                                                                                                                                                                                                                                                                                                  | `MapleSources`                                                      |
| `MapleSourceImmich` | `ImmichSource`, its sidecar store, edit sync and server store; re-exports the `MapleImmichKit` HTTP client.                                                                                                                                                                                                                                                         | `MapleSources`, `MapleImmichKit`                                    |
| `MapleLibrary`      | The library without its views: grid items and filters, the browse session buffer, the browse, batch rename and batch metadata view models, the rename template engine, saved folders, the last-source record and its restore, deep-link parsing and drag-out staging. It sits on the render module and every backend, since browsing opens sessions on any of them. | `MapleRender`, `MapleSources`, the three backends, `MapleImmichKit` |
| `MapleCore`         | The umbrella. Re-exports every module above (`ModuleReexports.swift`), so `import MapleCore` still sees everything. Holds only `AgentBridge/` (the MCP edit service) and the agent's scope taps on the live GPU session.                                                                                                                                            | all of the above, MapleMCP's agent-bridge products                  |

`MapleRender` imports no source module, nothing but `MapleLibrary` and the umbrella imports both the render module and a backend, and no module imports SwiftUI or MapleUI. A source hands the editor its sidecar store through `SidecarStoreProtocol`; the render layer and the sources meet only in `MapleFormats`. Each module re-exports the ones beneath it, so a file needs no import for a lower module. Declarations another Maple module needs but the app does not are `package`, not `public`; tests that reach a module's internals add `@testable import <Module>` beside `@testable import MapleCore`.

`MapleEditModel/Generated/` holds codegen output committed to the repo — `AdjustmentModel+Generated.swift`, `FilmCatalog+Generated.swift`, `UITokens.swift` — produced from `raw-core` by `tools/codegen.sh` and gated in CI against drift. See [pipeline](pipeline.md).

### MapleUI

`src/apple/Packages/MapleUI` — the design system, swift-tools-version 5.10, **zero dependencies** (no MapleCore, no third-party SPM) so sibling apps can consume it standalone. Components are prefixed `Mui`. Each tier of the catalog is its own module under `Sources/<Module>`, with its own library product, and a module depends only on the tiers before it, so the compiler enforces the tier order:

| Module             | Holds                                                                                                                                                                                                                                    | Depends on                  |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| `MapleUIAtoms`     | `Generated/UITokens.swift` (the codegen'd token set shared with Web and Windows), `DesignTokens.swift`, `Atoms/` (`MuiButton`, `MuiText`, `MuiIcon`, `MuiToggle`, `MuiCanvasSurface`…), the icon registry and its Material Symbols fonts | nothing                     |
| `MapleUIMolecules` | `Molecules/` (`MuiSlider`, `MuiLivingSlider`, `MuiHistogram`, `MuiCurvePlot`, `MuiColorWheel`, `MuiRatingFlags`…) and `MoleculesL2/` (`MuiCard`, `MuiDialog`, `MuiSettingsRow`, `MuiFilmstripRow`…)                                      | atoms                       |
| `MapleUITemplates` | `Templates/` (`MuiOverlayShell`)                                                                                                                                                                                                         | atoms, molecules            |
| `MapleUIOrganisms` | `Organisms/` (`MuiToolDock`, `MuiHslPanel`, `MuiColorGradingPanel`, `MuiFilmPanel`, `MuiPresetsPanel`, `MuiScopesPanel`) and `OrganismsB/` (`MuiCropToolbar`, `MuiMoveToModal`)                                                          | atoms, molecules, templates |
| `MapleUIPages`     | No page compositions at present; the module keeps the tier's place                                                                                                                                                                       | the four tiers above        |
| `MapleUIGallery`   | The live specimen browser                                                                                                                                                                                                                | every tier and the pages    |
| `MapleUI`          | The umbrella: re-exports atoms, molecules, templates, organisms and pages, so `import MapleUI` sees every component. It does not carry the gallery; the Settings screen imports `MapleUIGallery`.                                        | every tier and the pages    |

Each module's `Internal/` folder holds the pure-math helpers its interactive components are tested against; a helper lives with the tier that uses it. Each module re-exports the tiers beneath it. A helper another tier needs is `package`, not `public`.

Adoption in the app is partial: roughly 91 of the 268 Swift files in the app target and its view modules import MapleUI today. The editor and library surfaces live in the view modules described below. Component contracts live in `docs/design/maple-ui/components/*.md`; the cross-platform catalog is [unified-component-catalog](unified-component-catalog.md).

### MapleEditorUI (the app's view modules)

For the module map and the code another app needs to present the editor and the library, see [apple-modules.md](apple-modules.md).

`src/apple/Packages/MapleEditorUI` — the Maple app's own views, outside the app target so other modules, and other apps, can import them. swift-tools-version 6.1, language mode Swift 5, iOS 26 and macOS 14 like the app. Five library targets, in dependency order:

- `MapleTheme` — the app's SwiftUI tokens: `MapleTokens` (bound to the generated `MapleUITokens`), the Pro palette, glass and motion tokens. Depends on `MapleEditModel` only. Every view module and the app read it.
- `MapleCanvasUI` — the image canvas and what the editor and the library both show around it: the canvas zoom host, the GPU and image canvas views, the native detail overlay, the paging hooks, the floating image header, the bottom sheet, the layout environment key, the thumbnail provider and its route, the async thumbnail, the editor's filmstrip rail binding (`AssetFilmstripRail`), the compact photo frame and the mini histogram. Depends on `MapleTheme`, `MapleUI`, `MapleRender` and, for the thumbnail provider's PhotoKit path, `MapleSourcePhotos`.
- `MapleEditorUI` — the editor. The editor screen itself (`EditorView`, `EditorSessionHost`, `EditorCanvasView`, `EditorSeed`), so another app can present a full editor by importing this module, and the views it is built from. Two kinds of view live here. Bindings connect a Maple UI component to the edit and pass the editor's palette and haptics: `EditorSlider` and `EditorRuler` (living slider and drag bar), `EditorCropControls`, `EditorToolDock`, `EditorHslMixer`, `EditorColorGrading`, `EditorFilmLooks` and `EditorPresets`. Editor-only components have no Maple UI counterpart because they draw or edit through the core: the crop overlay (drawn by the core overlay renderer), the tone curve panel (the core curve evaluator), and the mask and retouch panels and overlays. The stacked adjustment sections, the editor control bars and headers, the zoom menu commands and the helpers only they use (editor haptics, the command scope) are here too. Depends on `MapleTheme`, `MapleCanvasUI`, `MapleUI` and `MapleRender`. `\.editorArrangement` picks the controls over the photo: `.inspector`, the default, or `.rail`, the Transit 5.4 editor the Maple app uses (`RailEditorChrome`, whose `RailEditorLayout` chooses the arrangement from the window size; on the open Duo held sideways the rail stands in the trailing column, under the clock and network icons). The app hands in what the editor does not own: the export panel to present (`\.editorExportPanel`) and what to do when a session becomes the one on screen.
- `MapleLibraryUI` — the library: the sources tree, the browse grid with its head, path line and selecting bar, the narrow-window library grid, the detail and info panel, the fast preview and its pager, the batch metadata, rename and export UI, the drop, move and trash sheets, the panorama merge view, and the SMB and Immich connect sheets. Depends on `MapleTheme`, `MapleCanvasUI`, `MapleUI` and `MapleLibrary`, where the browse and batch view models live. It does not need the umbrella, so a second app's library does not pull in the agent bridge.
- `MapleDroneUI` — the drone import's screen (`DroneImportScreen`), which covers the folder it was opened from. Depends on `MapleLibraryUI` for the folder's head, path line and selecting bar, and on `MapleDJI`. See § Drone import.

`MapleEditorUI` and `MapleLibraryUI` do not import each other; what both need is in `MapleCanvasUI`. No app view duplicates a Maple UI component: `tools/check_duplicate_components.py` has an empty baseline (#6309).

**What stays in the app target** is the app itself, in three folders (`Maple/Shell`, `Maple/Navigation`, `Maple/Settings`) beside the app entry: the app entry (`MapleApp`), the app shell (`AppShell` and its parts, `PhoneShell`, `PhoneLibraryView`), navigation (`LibraryDestination`, `PreviewDestination`, `EditorDestination`, the stack back-swipes), deep links and document opening, the settings screen with its sections, and platform glue (background execution, memory pressure, panorama continued processing, build provenance, the GPU debug view). Shared modules hold components and screens' parts, never an app shell or a navigation container; a sheet that carries its own title bar is the one listed exception.

The app target links all four and imports them where it uses them. Nothing in MapleUI or MapleCore may import any of them, the package does not import the app, and each module imports only the ones beneath it; `tools/check_module_layers.py` enforces all of this, including that no module here holds an app shell or navigation container. `tools/check_app_target_views.py` keeps new SwiftUI views out of the app target: a view file there must be under a `Shell`, `Navigation` or `Settings` folder or be listed in `tools/app-target-views-baseline.txt`, which may only shrink. The list is empty: every view file in the app target is in `Shell/`, `Navigation/` or `Settings/`. Only what the app calls is `public`.

`tools/check_ui_tokens.py` counts the colours a view in a shared module states itself (literals, named colours such as `Color.white`, system colours) and not through the generated tokens or MapleTheme. `tools/ui-token-baseline.txt` holds each file's count; a count may only fall, and a new file may have none. `python3 tools/check_ui_tokens.py --totals` prints the totals per module.

### MapleMCP

`src/apple/Packages/MapleMCP` — the agent bridge: the wire types and, on macOS, the loopback HTTP transport behind the local MCP server (see [Local MCP server](#local-mcp-server-macos)).

## Building the Rust core

`src/apple/scripts/build-xcframework.sh` cross-compiles `raw-ffi` for four Rust triples — `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `aarch64-apple-darwin`, `x86_64-apple-darwin` — `lipo`s the two macOS slices into one universal archive, runs `cbindgen` to emit `RawPipeline.h`, writes a `module.modulemap` that declares `module RawPipeline`, and calls `xcodebuild -create-xcframework` to produce three slices: `ios-arm64`, `ios-arm64-simulator`, `macos-arm64_x86_64`. The `x86_64-apple-darwin` build assembles the AV1 encoder's x86_64 assembly with `nasm` (`brew install nasm`); the script stops early with that fix when it is missing. Header and modulemap are copied into `Packages/MapleCore/Sources/MapleCore/include/` as well, which is what makes `import RawPipeline` resolve for SwiftPM.

```bash
./src/apple/scripts/build-xcframework.sh            # release (default)
./src/apple/scripts/build-xcframework.sh --debug    # fast recompile only
./src/apple/scripts/build-xcframework.sh --force    # bypass the fast-path skip
```

Release is the default and the right choice: the script's own header records a 21-frame panorama stitch taking 353 s release versus 5785 s debug on an M4. Every slice is built `--features gpu` (wgpu/naga/metal linked everywhere, including iOS device) and iOS slices additionally get `--features pano-ios`, which links a static ONNX Runtime 1.22.0 provisioned by `scripts/fetch-ort-ios.sh` from the zip vendored at `src/apple/vendor/ort-ios/`. The crate build runs `--offline` against `src/raw-pipeline/vendor/`, so no network round-trip and no DNS flake.

Two guards make staleness loud rather than silent:

- **Content-hash fast path.** The script hashes every `.rs`, `.wgsl` and `.bin` under `raw-core/src`, `raw-ffi/src`, `raw-gpu/src` and `maple-pano/src`, plus `Cargo.lock`, the relevant `Cargo.toml`s, `cbindgen.toml`, and the iOS ORT fetch script. Each input's path relative to `src/raw-pipeline` and its content enter the digest, so moving a matching build between checkouts preserves the fingerprint while renames and content changes invalidate it. The build skips only when that hash matches the successful-build stamp at `Frameworks/.xcframework-stamp.<profile>` and every expected slice exists. Hashing content rather than mtimes is deliberate — a `git checkout` rewrites mtimes without changing content, which previously produced false skips that shipped slices missing new FFI symbols. Run `bash src/apple/scripts/tests/test_xcframework_fingerprint.sh` to check the two-root fingerprint contract.
- **Symbol-consistency guard.** After creating the xcframework it diffs every `maple_*` symbol declared in the generated header against `nm -gU` output for each slice, and refuses to write the stamp if any slice is missing one. If ΔE numbers don't move after a `raw-core` edit, the xcframework is stale — rerun with `--force`.

Xcode Cloud runs `src/apple/ci_scripts/ci_post_clone.sh`, which installs rustup via Homebrew (the `sh.rustup.rs` bootstrap does not resolve on those workers), adds the four Apple targets, installs `nasm` via Homebrew, installs `cbindgen` pinned to **0.29.2**, and invokes the same script in release. `.github/workflows/apple.yml` pins the identical cbindgen version so the two CIs cannot generate different headers.

### Xcode Cloud distribution

Stable tags use one macOS archive for both distribution channels. Xcode Cloud
compiles the production `.xcarchive` and prepares the TestFlight/App Store
export. The GitHub `release` workflow waits for the cloud build of the same
commit, downloads its original archive, and manually exports it with the
existing Developer ID certificate and provisioning profiles. It never
recompiles Swift or Rust. This avoids the cloud-managed Developer ID lookup
failure (error 7460, #5681).

Configure the tag-triggered Xcode Cloud Release workflow with one macOS archive
action for the `Maple` scheme, TestFlight/App Store deployment preparation, and
clean builds. Disable Direct Distribution preparation and remove its Notarize
post-action: GitHub now handles that distribution channel. Keep iOS and App
Store/TestFlight actions. `ci_post_xcodebuild.sh` returns immediately inside
Xcode Cloud; its packaging implementation is reused by GitHub after manual
export.

The GitHub Mac signing job uses the `apple-signing` environment and existing
`APPLE_TEAM_ID`, `MACOS_CERT_P12_BASE64`, `MACOS_CERT_PASSWORD`,
`MACOS_PROVISIONING_PROFILES_BASE64`, `APPSTORE_KEY_ID`, `APPSTORE_ISSUER_ID`, and
`APPSTORE_PRIVATE_KEY` secrets. The temporary signing keychain is removed on
exit. The job checks the tag commit and app version, both CPU architectures,
code signatures, app and DMG notarization/stapling, and Gatekeeper acceptance
of the app mounted from the final DMG. It uploads an artifact with read-only
repository permissions. The separate publication job waits for successful
Windows and Mac signing, adds their artifacts to the draft release, and retains
the Android asset gate before publication.

For a Mac signing dry run, manually dispatch `release` with `release_tag` set
to an existing release tag. Set `cloud_build_id` to select a specific completed
cloud build, or leave it empty to discover the latest Release-workflow build
of that commit. The verified DMG is saved as `recovered-mac-release`; a manual
run never publishes. Empty inputs retain the Windows dry run. Recovery can
reuse an archive from a failed distribution build, but rejects missing
archives, unfinished builds, mismatched commits, and ambiguous artifacts.

## The render path

An open image is an `EditSession` (`@MainActor`, `@Observable`) holding the `AdjustmentModel`, undo/redo ring, culling state and canvas math. Its behaviour is split across ~20 `EditSession+*.swift` extensions; the scheduler itself lives on `RenderActor`, which owns the decoded-image cache, the FFI decode coalescers, the fast/refine task handles, the debounce timers and a generation counter. A slider write on `session.model` schedules a render; the actor cancels the in-flight pass before spawning the new one. The **fast phase** runs immediately with no debounce (cancel-previous absorbs a drag); the **refine phase** debounces 150 ms, so a continuous drag only ever renders the tail.

Every committed editor action is one `EditTransaction` (`Editor/EditTransaction.swift`): a per-session id, the action class (`adjustment`, `auto`, `crop`, `paste`, `preset`, `reset`, plus `mask` / `repair` / `variant` reserved for the surfaces that ship them), a user-visible description, the semantic before/after model, a deterministic sidecar diff (canonical XMP attribute keys and values, omit-on-default on both platforms), and the render-invalidation scope that diff implies (`crop` / `develop` / `decode`). `EditSession.beginEdit(kind:description:)` opens one, the gesture's per-tick model writes are previews (render + coalesced sidecar write, no history), and `endEdit()` — reached from `EditorState.endGesture()`, from every discrete edit, or lazily at the next boundary (`beginEdit`, `undo`, `redo`, `flushPendingSidecarWrite`) — closes it: a no-op is dropped, anything else becomes exactly one entry on the 32-deep undo ring (`EditSession+UndoRedo.swift`), is handed to the sidecar store as `after`, and is spoken through `EditAnnouncer` (an accessibility announcement by default). Undo and redo swap `before`/`after` and announce "Undo …" / "Redo …". The web `EditorStateService` mirrors the same object by hand; `EditTransactionTests` and `EditSessionTransactionTests` pin the diff format, the one-entry-per-action rule per action class, the real-`.xmp` reload round-trip, and the stale-render guard.

`ImageEditPipeline` (an actor) has two entry points. `decodeSceneLinear…` runs the Rust capture decode (`maple_render_*_capture*_f32`, #5377) once per asset open and returns the capture result — the RAW developed through the capture stages into the fixed as-shot Rec.2020 basis, before white balance and the camera profile — with its creative stage, which `WbSliderFrame.creative` (`CaptureCreative`) carries beside the slider frame's as-shot pair; `processSceneLinear` then applies the per-tick chain on top of that cached decode — the creative stage at the model's absolute slider pair (white balance, camera profile, Oklab recovery, auto exposure) → scene tone controls → tone curves → vibrance → saturation → HSL → clarity → texture → dehaze → local adjustments → vignette → sharpen → luminance NR → color NR → AgX → split tone → grain — in a single FFI call, with display encode fused into the same round trip when the chain cache misses. A third entry, `processSceneLinearWindow`, runs the same chain windowed for the 100% native-detail patch (see [zoom](zoom.md)). `PipelineRenderer` is the thin Swift wrapper over the C API (`maple_render_file`, `maple_render_bytes`, `maple_free_buffer`, `maple_last_error`); it copies pixels out of the C buffer into value types so no unsafe lifetimes leak.

**There are no hand-written Apple render kernels.** `MetalKernels.swift` survives only as an accessor for the bundled `Metal/agx_lut.bin`, used as a parity oracle asserting the Apple-bundled AgX LUT byte-matches the Rust one. Render math exists in exactly two places: Rust CPU (`raw_core::pipeline::apply_scene_linear_chain_f32`) and WGSL on the GPU (`raw-gpu`). See [pipeline](pipeline.md).

Editor histograms reuse the **presented preview** (#3360), rather than independently decoding/developing the RAW. The Apple GPU present encoder bins a bounded grid (at most 256×256 samples) using the same display quantizer; its buffers and bind groups are created once per session, and only 768 `u32` counts (3 KB) are read back after the 350 ms UI debounce. Preview-cache/export readbacks cannot overwrite those statistics. The CPU canvas bins a small raster of its already-cropped `renderedPreview` in the selected canvas color space. `LiveHistogramState` coalesces the pill and inspector onto one request/result per presented-frame revision; new frames cancel obsolete work and invalidate that result. `DisplayedHistogramTests`, `LiveHistogramStateTests`, and the Rust display-histogram tests cover source-read avoidance, crop/color/exposure, shared requests, stale-result rejection, quantization parity, and bounded samples/readback timing.

The editor's scopes beyond the histogram — luma waveform, RGB parade, vectorscope (#3251) — ride on the vectorscope scope pass (#3272). While either scope surface is showing, the GPU-live present encodes, beside the 128×128 Cb/Cr histogram, a box-mean RGB8 snapshot of the display-encoded frame (long edge clamped to 512 px — `raw-gpu/src/scope_snapshot.wgsl`, twin of `raw_core::scope::snapshot`) into the same double-buffered staging slot, and `take_scope_stats` reports both one tick late without ever blocking a present; the CPU fallback (`EditSession+ScopeCpu.swift` → `maple_apply_chain_and_encode_display_scoped_f32`) produces the same pair synchronously after its 350 ms debounce. `MapleScopeStats` carries the snapshot through a host-owned `snapshot_ptr` buffer (`GpuLiveSession+Scope.swift`, `PipelineRenderer+Scoped.swift`) into `ScopeSample.snapshot`; `ScopePanelSample.reduce` turns it into the 64-column luma waveform, RGB parade and 64-bin histograms — the same reduction as the web's `scope-sample.ts` — in a detached task keyed on the sample's frame, so the reduction never runs on the present path. `EditorScopesPanel` mounts `MuiScopesPanel` over it (top-leading beside the filmstrip rail on regular width, pill "Scopes" toggle, `editor-scopes-panel`), drawing the vectorscope from the density bins rather than a dot sample; the skin-tone HUD (`VectorscopeHud`, pill "Scope" toggle) stays the compact-width and mask-workflow surface. `EditorView` arms `session.scopeEnabled` while either is showing. `ScopePanelSampleTests` pin the reduction and its 50 ms ceiling on a 512×512 snapshot; `ScopeCpuProducerTests` push real pixels through the CPU producer's snapshot; raw-gpu's `scope/tests.rs` gates the WGSL downsample against raw-core within 1 LSB.

Standalone `LocalHistogram.compute` and `computeNonRaw` still share one process-wide slot, acquired before source reads and held until synchronous native processing returns. Their cancellation regressions remain in `LocalHistogramCancellationTests`; the editor no longer calls those full-develop paths.

### GPU live vs CPU refine

GPU session replacement is bounded: waiting requests share the previous session's teardown, and only the newest uncancelled request materializes pixels after that teardown finishes. A superseded open is treated as a dropped frame, so it cannot start a CPU fallback. Memory-pressure eviction invalidates pending opens as well as clearing the current upload. `GpuSessionReplacementTests` covers queued replacements, cancellation, eviction, reuse, and recovery after a failed readback (#3360).

Both paths render the capture decode through its creative stage: `GpuLiveDriver` keeps the creative stage of the decode it uploaded and points every tick's `MapleGpuLiveParams.creative_ptr` at it, and the CPU chain, the scoped and windowed variants and the native-detail capture tile (`maple_render_handle_capture_tile_f32`) do the same through `MapleAdjustmentParams.creative_ptr`. A white-balance drag therefore re-runs no capture stage, and the live frame matches a fresh develop of the same model within one 8-bit step (see [pipeline](pipeline.md) § "The capture decode").

The wgpu live path is always compiled and on by default; `GpuLiveFlag` turns it off only when the process is launched with `MAPLE_GPU_LIVE=0`. It is a _parallel presentation path_, not a rewrite: `GpuLiveDriver` opens a `GpuLiveSession` actor (one render in flight), uploads the decoded buffer once per dimension change, and presents straight from an f32 storage buffer into the canvas `CAMetalLayer` with no CPU readback. When it handles a frame it returns `true` and the caller skips the CoreImage publish entirely. It declines — falling back to CPU + CoreImage byte-for-byte — when the flag is off, no layer is registered yet, the session open or readback fails, or the sensor is too large: `gpuLiveMaxSensorLongEdge` is 13000 px, which covers the ~100 MP class (DJI/Hasselblad ≈12288, GFX ≈11648) while keeping bigger sensors on the memory-safe CPU path. A sensor size of zero (not yet seeded, as for PhotoKit assets whose size resolves asynchronously) also declines, because taking the GPU path on an unknown-size RAW is what previously OOM-killed a 100 MP library photo.

### Resolution ceilings

- A fast-phase decode with no usable viewport target caps at a **1500 px long edge** (`fastPhaseFallbackLongEdge`, ≈2 MP).
- A refine decode escalates demosaic quality when the display genuinely needs more than half-res: `refineDecodeQuality` returns `.preview` while the target is at or below `nativeLongEdge / 2`, and `.amaze` (or `.full`) above it. `.preview` caps its own output at roughly half the native long edge regardless of what the caller asks for, so without the escalation the canvas would upscale 2× then immediately downscale again.
- `cappedToDelivered` is the downstream safety net, clamping the display target to the extent the decode actually returned.
- Local, uncropped RAWs at native zoom first attempt the bounded native-detail path; otherwise refine uses the whole-image sized FFI. (The legacy `TileManager` grid compositor was retired in #3288.) See [zoom](zoom.md).
- Masks are evaluated by the Rust core in full-frame normalized coordinates, and the CPU refine and export feed it the whole frame with the crop applied afterwards. The GPU-live present (cropped and straightened before upload) hands the chain a partial frame, so it re-expresses the layer stack in the buffer's space first (`MaskAffine` + `MaskRemap`, `EditSession+MaskRemap.swift`): linear and radial masks by an exact parameter rewrite under the crop's affine, bitmap masks as a resampled raster registered per affine (`MaskRemapRasterCache`, see [caching](caching.md)). The native-detail 1:1 patch instead runs the windowed chain, which is told where the patch sits and evaluates the unmapped stack in full-frame coordinates itself (#5169).

### Auto profile

`Profile::Auto` is a per-image, post-AgX display-space tail: a per-channel tone curve composed with a residual 3D LUT, both fit in f32 sRGB-encoded display space by one FFI call (`maple_compute_auto_profile_lut`) and applied on the CPU path as a `CIColorCubeWithColorSpace` tagged sRGB — the last op before the canvas raster, so CoreImage's own color management performs the encode. `AutoProfileLUT` caches the baked cube keyed on URL + mtime + quality. The fit is a cold operation (JPEG extract plus a full develop), so the CPU path only computes it after the GPU present has declined the frame; the GPU path does its own fit inside the session.

That sRGB cube applies only when the render encodes to sRGB. When the target is Display P3 (a P3 canvas, the native-detail patch on a P3 canvas, or a JPEG P3 / HEIC P3 export), `ImageEditPipeline.DisplayEncodePlan` takes the cube's RGB lattice, which `AutoProfileLUT` caches beside the cube bytes and hands to every filter minted from them, and the encode runs the tail itself (`maple_encode_display_p3_auto_f32`, or the fused `maple_apply_chain_and_encode_display_p3_auto_f32`), so Auto keeps the wide gamut the way the GPU-live P3 path does (#4741). An export encodes to its format's primaries (`ExportFileFormat.encodePrimaries`), not the canvas setting. An active film look still pins the encode to sRGB, since its lattice is baked in sRGB.

### Runtime flags

Panorama stitching is available in every build (#4567). The former
Panorama/early-feature rollout overrides are no longer read.

| Variable                                            | Effect                                                                                    |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `MAPLE_GPU_LIVE=0`                                  | kill-switch — forces the CPU + CoreImage path                                             |
| `MAPLE_GPU_HUD=1`                                   | on-screen frame-time HUD (`GpuFrameTimeHud`)                                              |
| `MAPLE_GPU_DEBUG=1`                                 | GPU debug view (`GpuDebugView`)                                                           |
| `MAPLE_AMAZE=1` / `=0`                              | force AMaZE demosaic on/off; otherwise the `useAmazeDemosaic` user default, defaulting on |
| `MAPLE_AUTO1` (or `-MapleAuto1 1`)                  | restore the older Auto-profile fit                                                        |
| `MAPLE_UITEST_FIXTURE`, `MAPLE_UITEST_FIXTURE_ROOT` | UI-test harness fixture selection                                                         |

### Measuring editor latency

`EditorWorkflowPerfTests` in `Packages/MapleCore/Tests/MapleCoreTests/Performance/` drives the production `EditSession` → `RenderActor` → `GpuLiveDriver` path on an isolated copy of the reference RAW. On macOS it mounts a visible Metal layer. It reports first CPU preview, first GPU submission acknowledgment and interactive develop readiness separately. Exposure, white-balance, contrast and point-curve drags target 60 Hz with rolling deadlines, resetting overdue schedules instead of replaying missed inputs. Actual delivered cadence and intervals are reported; this is not display-synchronized input. Each input captures its existing scheduling task; those tasks are joined after input delivery to obtain exact generations without making the input generator wait for scheduler admission. The reports include observed publication counts and latency percentiles; cancelled/coalesced requests remain visible in the counts. The same-session check calls `ensureRenderStarted()` again and verifies no new decode; it is not a view remount or image-switch timing. The separate NR-disabled arm is an attribution control, never the normal-quality acceptance result.

```bash
swift build -c release --build-tests -Xswiftc -enable-testing \
  --package-path src/apple/Packages/MapleCore
MAPLE_PERF=1 swift test -c release --skip-build -Xswiftc -enable-testing \
  --package-path src/apple/Packages/MapleCore --filter EditorWorkflowPerfTests
```

Build the release xcframework first and finish other builds before recording timing. These measurements start at model input and end at observed acknowledged submission: a 1 ms polling task adds observation latency and can miss publications if it is delayed. They exclude SwiftUI gesture dispatch and compositor scanout. Pair them with Instruments on the normal app: Time Profiler for CPU and actor work, SwiftUI for body invalidations, Metal System Trace for execution/drawable/vsync delays, and File Activity for deferred sidecar writes. `GpuPresentRequest`, `GpuPresentExecution`, and `GpuFrameReadback` Points of Interest separate a caller's wait from native execution and one-shot preview readback.

`MAPLE_GPU_HUD=1` measures host submission, not input-to-visible latency. `MAPLE_GPU_DEBUG=1` replaces the editor with a GPU proof screen; leave it unset for an editor audit. `MAPLE_GPU_LIVE=0` is a separate CPU fallback experiment. `MAPLE_PROFILE=1` enables existing stage timing; unset it to disable (the check is presence-based). Record hardware, thermal state, refresh rate, viewport pixels, profile, fixture, cache state and failed/missed-frame counts with each result. The package benchmark's correctness assertions do not certify a universal 16 ms display budget.

## Sources

Every photo origin implements the `ImageSource` protocol (`Sources/ImageSource.swift`); each concrete implementation is an `actor`, so calls are implicitly async.

| Adapter            | Backing                  | Notes                                                                                                                                                        |
| ------------------ | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `FilesystemSource` | local folder             | security-scoped bookmarks persisted via `BookmarkStore`; `NSOpenPanel` on macOS, `.fileImporter` on iOS                                                      |
| `SMBSource`        | SMB 2/3 share via AMSMB2 | recursive walk of the share root; sidecar writes retried with backoff                                                                                        |
| `PhotoKitSource`   | Apple Photos             | holds a live `PHFetchResult` rather than an eager array, so a 100k library opens in constant time; RAW bytes requested `.unadjusted` with network access off |

### Live Photo pairs

**Local folders and SMB shares (#5544)** list plain files, so the app pairs them itself with the rule the indexer uses (`LivePhotoPairing`; `library/live-photo-pairs.ts`): a still (`jpg`, `jpeg`, `heic`, `heif`) and a clip (`mov`) pair only when they share a folder, a case-folded stem and an Apple content identifier. The stem only nominates candidates, so a pair whose identifiers differ, a still renamed away from its clip's stem, and an orphan clip all stay independent files. **A file with no identifier is never paired by stem alone**: an edited export that lost its MakerNote, or a photo from another camera, shows as two unrelated tiles. A group that is not exactly one still and one clip (two stills, or two clips, carrying the same identifier) stays unpaired too. `test-fixtures/live-photo-pairing/cases.json` pins the rule; the indexer's Bun tests and `LivePhotoPairingTests` replay the same cases.

The identifier is read from metadata only (`LiveContentIdentifier`, the Swift counterpart of `indexer/live-photo/content-id.ts`): the still's MakerNote tag `0x0011` from the JPEG Exif APP1 segment or the HEIF `Exif` item, the clip's `com.apple.quicktime.content.identifier` `mdta` key, through a bounded reader (a 64 KB head, then at most 8 MB of range reads). Only a stem shared by a still and a clip is read at all, so a folder without Live Photos costs no reads. `BrowseViewModel.loadFolder(url:)` reads local files; `SMBSource.livePhotoLinks()` issues range reads over the connection, at most four files at a time. Links are derived on every listing and never stored, so renaming, moving or trashing one half unpairs it with no write to the other.

A pair travels on `AssetRef.livePhoto` and `GridCellOverlays.livePhoto` (#5448). The still and the clip stay two grid tiles. Both show a `LIVE` pill in the top-leading corner (stacked under `HIDDEN` when both apply) and VoiceOver announces the tile as ", Live Photo". The clip tile also has a centred Play button (`LivePhotoClipOverlay`) laid over the tile, beside its tap target, so pressing it never opens Full image. The tile player (`MotionClipPlayerView(isInline: true)`) is muted, has no controls, and exists only while playing: it stops when the clip ends, fails, is stopped with the same button, or the tile scrolls away. In Full image the clip opens as an ordinary video and a paired still offers "Play Live Photo". `LivePhotoClip.playbackURL` resolves where the clip plays from: the sibling file of a local folder or, for SMB, a copy staged in the temporary directory (AVPlayer cannot open an SMB location; the clip is a few seconds long, and copies older than an hour are swept on the next one).

### RAW+JPEG stacks

A RAW and a JPEG that share a stem read one XMP sidecar (`IMG_1.CR3` and `IMG_1.JPG` both read `IMG_1.xmp`), so two grid tiles would edit the same file (#5050). The Library grid shows the pair as one tile, the RAW. The JPEG leaves the grid list and rides on the RAW as `AssetRef.stack` (`RawJpegStack`), which names both files, their sizes and where the JPEG lives (a file URL or an SMB `ImageRef`).

**Pairing.** `RawJpegPairing` is the Swift counterpart of the API's `library/raw-jpeg-stack.ts`: within one folder, a stem (NFC-normalised, case-folded) pairs only when it holds exactly one RAW (`RAWExtensions`) and exactly one `.jpg`/`.jpeg`. Two JPEGs, two RAWs or a RAW beside a HEIC stay separate tiles. `BrowseViewModel.loadFolder(url:)`, `loadFolder(_:via:)` and `loadSource` (SMB) fold their listings through `RawJpegStacking`. Pairs are derived on every listing and never stored. A Live Photo link on the JPEG half stays on the tile.

**Info.** The Info pane's `StackFilesRow` lists both files, RAW first and marked Primary, each with its name, type and size. Any other asset shows only the filename row. The Library thumbnail carries no filename caption: the name lives in Info, where a double-click still renames. Enter and the context-menu Rename still rename on the tile, in an inline editor that appears only while a rename is under way (`GridCellRenameCaption`).

**Actions.** Move, rename and trash on a stacked tile act on both files; export reads the RAW; dragging a local tile to Finder hands over both files (SMB tiles still hand over the RAW only). The engines that do the work stay the ones a single file uses, so the shared sidecar follows the ownership rule in [xmp-canonical-format.md](xmp-canonical-format.md): copied, never taken, until the last same-stem file leaves.

**Collisions.** A stack is one tile but two file operations, so a collision choice is made per file, by name. The move/copy ask-flow (`StackCollisionAsk`) first probes with "detect, touch nothing"; a collision on the RAW's name prompts with the RAW's name, and one on the JPEG's name prompts with the JPEG's. Replace answered for the RAW never replaces the JPEG: the engines take the JPEG's policy separately (`companionCollision`, default fail) and throw `destinationExists` naming the JPEG when only its name is taken. Keep Both moves the pair to one stem that is free for the RAW, the JPEG and their sidecar. Batch rename reports a stack whose JPEG name is taken as skipped, with both files left under their old names.

| Source       | Move / rename / trash                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Local folder | `LocalFileOperations.relocate(…, companion:companionCollision:)` decides both names first, then plans the RAW and the JPEG (copy and verify, nothing deleted) before finalizing either. Any file a Replace displaces is backed up first and only discarded once both files are in place, so a pair that cannot finish puts the displaced files back. `trash(_:libraryRoot:companion:)` sends both to the same Trash, the JPEG first; on macOS a RAW the Trash then refuses (a locked file) brings the JPEG back before the error is reported (`trashStack`). The iOS `.maple/trash` fallback uses Keep Both, so one stem.                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| SMB          | `SMBSource` decides both names first, then moves the RAW and sends the JPEG straight to the RAW's final stem (`relocateAsset(_:to:newBasename:…)`); a move whose JPEG cannot follow puts the RAW back under its original name. The RAW's own relocation deletes what it replaced as soon as the RAW lands, so before either file moves every file a Replace would displace (the RAW's name, the JPEG's name, their sidecar) is copied, verified, to a hidden `.maple-stage-<uuid>` sibling in the same folder; the copies are dropped once both files are in place and moved back if the JPEG cannot follow. SMB has no atomic multi-file commit, so a residual window remains: if the connection drops between the RAW replacing an occupant and the JPEG landing, or the RAW cannot be moved back, the displaced files stay on the share under those hidden names rather than under their own (logged, never deleted). Trash moves the pair into `.maple/trash` the same way, under one stem free for the RAW, the JPEG and their sidecar, so a JPEG never lands beside an older trashed RAW. |

**Setting.** Settings → General → "Show one image for RAW+JPEG pairs" (default on, `RawJpegStackPreference`, a `UserDefaults` key like the other Apple preferences) covers local folders and SMB shares. Changing it posts `RawJpegStackPreference.didChange` and the open grids reload (`AppShell.reloadForRawJpegStackChange`). With the switch off both files show as separate tiles.

### Known limitations

- **Reconnecting one SMB connection to a different server could point earlier references at the wrong files (#5150).** `SMBSource.connect()` keeps `listingID` when only the host string changes (a hostname versus its IP, #4987), so references listed before the reconnect stay valid. Remembered renames and moves also survive a host-only change when the share and username stay the same. If one instance reconnected to a _different_ server exposing a share with the same name and username, those older references and remembered relocations would resolve there, and a rename, trash or sidecar write could touch an unrelated file at the same path. Nothing does that today: the app opens a fresh `SMBSource` for every connect (`connectSMB`, the trash view, the sources settings). Code that starts reusing one across hosts must first compare a stable server identity. The SMB2 server GUID is the candidate: libsmb2 parses it from the negotiate reply (`src/apple/third_party/AMSMB2/Dependencies/libsmb2/lib/smb2-cmd-negotiate.c`) but drops it in `negotiate_cb` (`.../libsmb2/lib/libsmb2.c`), so using it needs a small vendored patch recorded in `src/apple/third_party/AMSMB2/MAPLE-PATCH.md`. That patch would keep the GUID on the context, add `smb2_get_server_guid` beside the existing `smb2_get_client_guid` and surface it through AMSMB2, after which `connect()` keeps `listingID` across a host change only when the GUIDs match. The filesystem number AMSMB2 reports (`statvfs.f_fsid`) is never filled in by libsmb2, so it can't stand in.

### Preview display tier

A full-image Preview page (`PreviewCanvasPage`, #5762) paints a cached grid bitmap (seed), then the grid thumbnail, then the display tier (refine), through the editor's shared canvas zoom. The canvas writes nothing to the photo's session, and so decodes nothing, until the photo is zoomed past the still's resolution once the display tier has landed or failed once (`PreviewCanvasRender`); only then does it mount the GPU canvas and render the RAW. An editor pushed over Preview (a navigation push, or the iPhone hero fading it) makes it let go of the session again. Only the visible page fetches the display tier: a neighbouring page, drawn beside it as a plain still by `PreviewCanvasPager`, loads the thumbnail only, and keeps its still when it slides in. A failed fetch retries while the page stays visible (`PreviewRefinementBackoff`: 2, 4, 8, 16 s, then every 16 s); a not-found answer stops until the developed image changes. Leaving the page cancels a pending retry. Every display tier except PhotoKit is one fixed 1280 px artifact (`ThumbnailSource.hasFixedPreviewTier`), so a fixed-tier page never cancels or repeats its refinement just to ask for more pixels, and a late thumbnail never paints over a landed refinement. Each step logs one `PreviewLoadLog` line (Console category `preview-load`) with stage, event, a path-free asset id, source kind, target pixels, bytes, elapsed ms and the failure reason.

## Sidecars

`SidecarStoreProtocol` is what `EditSession` needs: `load()`, `loadIfPresent()`, `update(model:culling:)`, `flush()`, `errors()`. `discardLoaded()` makes the next load read the sidecar again after a host app wrote it; a store that keeps what it read implements it. `loadIfPresent()` returning `nil` is the signal to seed from as-shot white balance rather than honour stored edits, so it must distinguish "no sidecar" from "sidecar full of defaults".

- `XMPSidecarStore` — local files. Writes are debounced 750 ms and land atomically via temp file plus rename, at `<raw-basename>.xmp` beside the original.
- `SMBSidecarStore` — the same surface over SMB. `XMPSidecarStore`, `PhotoKitSidecarStore` and `SMBSidecarStore` merge a save onto a sidecar another writer changed and record the outside state as an `external` history entry instead of refusing it (#4983, #5828); the editor adopts the merge and rebuilds Undo/Redo from the persisted history, also after reopening.
- `PhotoKitSidecarStore` — same 750 ms debounce, but persists into `AppSupportSidecarStore` (`Sources/AppSupportSidecarStore.swift`) keyed by PHAsset local id, because a Photos asset has no stable on-disk path to put a `.xmp` next to.

A failed sidecar read records `sidecarError` and leaves the existing edit model intact instead of replacing it with defaults (#3357).

Normal export snapshots the live model before its full-quality decode, resolves the Auto Profile cube at that decode quality, and applies the saved crop and straighten angle before encoding. The crop applies even while the crop tool is open. The full RAW film render already crops in Rust and must not be cropped again. CPU and GPU Auto Profile fitting share a session-owned staged RAW file for byte-backed sources, so an SMB or Photos asset receives the same camera-preview fit as a local file (#3357).

Serialization lives in the `XMPSerialization+*.swift` family, with `XMPPassthrough` preserving unknown XML byte-for-byte. The schema and canonical byte form are in [xmp-canonical-format](xmp-canonical-format.md).

Resolving an imported name-only `crs:WhiteBalance="Auto"` gives the display model Auto provenance and the shared estimator's algorithm version, so relative white-balance copy/paste retains the estimated correction rather than treating it as As Shot. The sidecar still omits both numeric axes. Hydrating a single imported numeric axis does not replace its provenance. Web and Windows use the same rule; Android and Linux obtain it from the shared core's resolved render model.

Variant switching tolerates the imported Auto pair landing while the old preview
is persisted: freshness compares the captured model with that session target
overlaid. Real model edits, transaction changes and superseded selections still
invalidate the switch.

## Background tasks

A running panorama stitch uses a `BGContinuedProcessingTask` under `app.justmaple.aperture.pano.stitch` to keep running after the app is backgrounded and to show system progress with a stop control (`Maple/PanoContinuedProcessing.swift`, see `pano.md` § System progress and background continuation).

## Build and test

```bash
# One-time per clone/worktree: build the Rust static libs.
./src/apple/scripts/build-xcframework.sh

# macOS app
xcodebuild -project src/apple/Maple.xcodeproj -scheme "Maple" \
           -destination 'platform=macOS' build

# iOS simulator — name a specific arm64 simulator. The xcframework's
# simulator slice is arm64-only, so 'generic/platform=iOS Simulator'
# fails on the x86_64 link step.
xcodebuild -project src/apple/Maple.xcodeproj -scheme "Maple" \
           -destination 'platform=iOS Simulator,name=iPhone 17 Pro' build

# Package unit tests
cd src/apple/Packages/MapleCore && swift test
cd src/apple/Packages/MapleUI && swift test
```

[Apple CI](../.github/workflows/apple.yml) has three distinct gates:

- `swift-build` compiles MapleCore on `macos-15` with a generated header and stub archive. It does not link anything against RawPipeline or run tests.
- `swift-regressions` builds a real release host Rust archive with `gpu,pano`, verifies its FFI exports, stages isolated packages, and executes the classes in [the run list](../.github/swift-regressions/run.txt) serially on `macos-latest` with the newest installed Xcode. Missing classes, skipped tests, failures, or incomplete execution fail the job; logs and derived xUnit results are uploaded.
- `swift-regressions-coverage` checks that every MapleCore test class is listed as run or explicitly excluded. This is an inventory check, not execution or measured code coverage. An `untriaged` exclusion records unfinished classification, not evidence that a class cannot run.

These jobs trigger on Apple/Rust source changes and changes to the workflow, class lists or coverage checker. They do not build the Maple app, execute XCUITest, or establish device performance. Those require local runs or separately configured Xcode Cloud workflows. See [Testing and CI](testing.md#what-ci-actually-builds-for-apple) for the exact execution contract and fixture rules.

### UI test harnesses

All three live in `MapleUITests` and share `Helpers/MapleAppDriver.swift` (launch, wait for the `canvas-render-ready` accessibility identifier, screenshot the canvas), `Helpers/GoldenStore.swift` and the Swift CIEDE2000 port in `Helpers/CIEDE2000.swift`. Every one skip-passes when its fixtures are absent at the repo default, mirroring the Rust harness convention.

**Golden canvas** (`MapleUITests.testCanvasMatchesGolden`) launches with `test_0017.dng`, screenshots the canvas, and diffs against `MapleUITests/Goldens/test_0017-default.png` at mean ΔE ≤ 5, p95 ≤ 10, max ≤ 30, per-channel bias ≤ 0.05. Deleting the PNG re-records it; the run then fails with a "baseline written" message so a human eyeballs the new baseline before committing.

```bash
xcodebuild test -project src/apple/Maple.xcodeproj -scheme "Maple" \
  -destination 'platform=macOS' -only-testing:MapleUITests
```

The runner finds `test-fixtures/raws/` on its own (`Helpers/UITestFixtureRoot.swift`: the scheme's `TEST_RUNNER_MAPLE_UITEST_FIXTURE_ROOT`, else the repo root baked in at compile time — the path the iOS Simulator runner relies on). A trailing `MAPLE_UITEST_FIXTURE_ROOT=…` argument is a build setting and reaches nothing (#2366); to use fixtures elsewhere, prefix the variable with `TEST_RUNNER_` in `xcodebuild`'s environment — and then a missing fixture fails instead of skipping.

**Slider matrix** (`SliderMatrixUITests`) is retired: it compared canvas screenshots against ACR renders, and ACR comparisons left CI and the colour gates in #5000. The archived source is `test-fixtures/qualification/experiments/retired-acr/SliderMatrixUITests.swift.txt`.

**Synthetic grey** (`SyntheticGreyUITests`) renders a hand-rolled neutral DNG (`MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng`) through the full Apple path and asserts two things per case: every pixel is neutral (R == G == B within 2 LSB), and the canvas mean matches the Rust-rendered mean within 3 LSB. Expected means are integers in the test file, regenerated from the Rust `grey_adjustments` test.

`CIEDE2000Tests` cross-validates the Swift ΔE port against `src/scripts/compare_images.py` using the PNG pair under `MapleUITests/Goldens/.calibration/`. Other classes in the bundle cover launch screenshots, the film panel, tone-curve panel, iPad present seams, sidecar seams, phone empty states, and the pano ONNX Runtime self-test (the one class that also compiles for the iOS Simulator). The broader gate map is in [testing](testing.md).

**First run on a Mac** asks for keychain/TouchID authorization; the `xcodebuild test` invocation hangs for minutes and then fails with a `LocalAuthentication … BiometryType=1` error. Authorize once by running the test through Xcode's UI, and subsequent CLI runs reuse the cached credential. The screen must also be unlocked — a UI test cannot drive a locked Mac.

## Platform-gated code

The app target compiles for macOS, iOS and iPadOS from the same sources, so both builds must stay green. The codebase carries roughly 100 `#if os(iOS)` and 100 `#if os(macOS)` blocks plus ~30 `canImport(UIKit)` guards. A macOS build never type-checks the contents of an `#if os(iOS)` block, so a change inside one can merge green and break the iOS build silently — build both destinations before claiming an Apple change works.

The pattern shows up in test code too: `MapleUITests.swift` and `SyntheticGreyUITests.swift` both wrap themselves in `#if os(macOS)` because they drive AppKit, which lets the bundle still compile for the iOS Simulator where `PanoOrtSelftestUITests` runs.

### Local MCP server (macOS)

Enable Settings → General → AI Agents to serve MCP at `http://127.0.0.1:49157/mcp` from the running app. Choose **Copy setup prompt** and paste it into an AI tool to configure its connection. The prompt includes the actual URL, Keychain-backed bearer credential, Codex/Cursor configurations, and bundled Claude Desktop extension instructions. Settings shows connection status, startup errors and Retry.

The HTTP transport awaits the existing `AgentEditService`, preserving revision checks, undo, and XMP persistence. Its `maple_export_photo` tool reuses `MapleExporter` with default full-resolution JPEG sRGB settings and saves a uniquely named file in the app's Documents/Exports folder (inside its sandbox container), returning the absolute path. A stale revision, changed photo or cancelled render does not publish a file. Disable access to invalidate queued calls and close all listeners and clients. iOS does not link the HTTP product. See [MapleMCP](../src/apple/Packages/MapleMCP/README.md) for client setup, transport limits, and signed distribution qualification.
