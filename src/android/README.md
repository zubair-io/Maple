# Maple for Android

Native Kotlin / Jetpack Compose phone and tablet application over the shared
`raw-core` / `raw-gpu` pipeline. Development is tracked by
[#4623](https://github.com/zubair-io/Maple/issues/4623).

This is an **incremental port, not full iOS feature parity**. The implemented
surface opens local photos and writable document-tree folders, browses nested
folders, previews images, rates/picks, develops the shared scalar adjustments,
selects Auto/Neutral, supports undo/redo, persists XMP, and exports JPEG/XMP.
The adjustment inspector lists the existing iOS controls explicitly; loose
parametric curve and per-band HSL rows are excluded (#4662).
Slider and phone drag-bar palettes are generated from the
same Rust catalog as iOS; vertical swipes over tracks scroll the inspector.
Phone navigation is Library / Timeline / Search / Settings with a sources drawer.
Tablets use a sources column, image area, and controls or Info inspector, with a vertical
filmstrip. Connected Timeline and Search query the selected server (see Cloud
connections); without a server Search filters names in the open folder.
Maple Cloud/self-hosted connections support the iPad server-domain sign-in flow,
registered libraries, nested folders, remote previews, and conditional XMP saves.
Device-library backup, server map/admin, brush and person masks, and remaining
specialized editor surfaces are not implemented; the per-surface status is
the audit on #4623, which remains open. Android delegates
SMB access to OS document providers through the existing folder picker; a direct
SMB client and credential manager are outside the Android scope.

## Tone curves

Light → Tone Curve edits both point-curve families from the iPad section: Scene
(`papp:SceneLinearToneCurve*`, with the Per-Channel / Ratio-Preserving mode) and
Display (`crs:ToneCurvePV2012*`), each with Luma (Master)/R/G/B channel chips that
mark modified channels. Dragging empty plot space adds a knot; dragging a knot moves
it, with the endpoints pinned to x = 0 and 1 and interior knots kept 1/256 apart
(`ToneCurveEditing`, mirroring Apple's rules). The selected knot shows its input/output
and can be deleted, and Reset curve returns the channel to the empty identity. A drag,
delete, reset or mode change is one undo entry; Reset Light clears all eight tone curves
and the mode together with the Light sliders, also as one undo entry, and keeps any Oklab
colour curves (pasted or authored elsewhere). The plot is sampled by
raw-core's own Fritsch–Carlson evaluator over JNI (`point_curve_preview`), so it draws
the rendered shape; the Scene family also shows the parametric curve and its split
markers above the region sliders. The XMP writer replaces only changed curve elements
that are direct children of the primary subject's descriptions, as an `rdf:Seq` of
`"x, y"` leaves in the [0, 255] wire domain, and writes nothing for an identity curve.
The primary subject is raw-core's (#4690): `rdf:about=""`, then anonymous, then any
other subject, ranked next by how many develop keys a description carries
(`generated/XmpSubject.kt`, emitted from raw-core). Scalar edits read and write only
that subject too; other subjects' descriptions are never read or touched. As in
raw-core's import, only `rdf:`/`crs:`/`papp:` leaves inside a curve are knots: a
foreign or `papp:Workflow` element is opaque with everything inside it. Curves nested
in a Lightroom `crs:Look` and all other foreign bytes are kept, and restoring the loaded
knots leaves the saved bytes untouched (`docs/xmp-canonical-format.md` § "Tone curves").

## Copy / Paste settings

More photo actions → Copy settings keeps the open photo's sidecar as the serializer
writes it, so implied values (the Auto profile, the white-balance scale) travel
explicitly. In the editor, Paste settings… opens a group picker with raw-core's six
groups (White Balance, Tone, Color, Detail, Effects, Geometry); each checked group lists
the fields the paste changes on this photo as current → incoming. Paste writes the
checked groups as one undo entry. Copy is absolute: each field's XMP attributes and
knot curves come from the generated transfer table (`generated/AdjustmentTransfer.kt`,
emitted by `tools/codegen.sh` from `raw-core`'s `transfer_mode`,
`TRANSFER_XMP_ATTRIBUTES` and `TRANSFER_XMP_ELEMENTS`), and a key the source omits is
removed from the target. White balance also carries `crs:WhiteBalance`. Relative
white balance is not offered, because it needs each target's As Shot baseline. Fields
marked Unsupported never move, so local adjustments, repair spots, inpaint removals and
white-balance sample coordinates stay as the target had them. Every other attribute and
element, foreign bytes included, is kept. On a JPEG/PNG/TIFF/WebP target the RAW-only
fields raw-core rejects for rasters (`AdjustmentFields.rasterRestricted`) are skipped.
After a paste the slider values come from the native model for the pasted XMP
(`PreviewRenderer.modelValues`), so white balance reads on the target camera's scale.
Browse supports long-press selection on phones and tablets, tap-to-toggle, Select all
of the filtered photos, Clear, and Cancel. Its selection bar offers Paste settings
when settings have been copied in the editor. The same group picker reviews the
selection's current → incoming values, marking mixed values explicitly. Selection
survives layout changes, excludes photos hidden by filters, and resets on a folder
change. Back cancels selection without opening a photo.

Batch paste uses `BatchSettingsTransfer` and the same conditional `PhotoLibrary.save`
sidecar path as the editor. Its durable per-photo ledger stores the exact selected-field
patch and prior values before writing; a resumed write recognizes its already-written
result, preserves unrelated changes, and refuses to replace a newer selected-field edit.
Progress counts confirmed writes and lists named per-photo failures. Cancel stops after the in-flight write; Resume
continues pending photos and Retry failed touches only failures. The ledger survives
activity/process recreation and is visible in Browse independently of selection.
Dismiss batch explicitly abandons unfinished entries after confirmation, without
undoing confirmed saves. Original photo bytes are never modified.
Photos cannot be opened until a running batch finishes or is cancelled, so an editor
cannot retain the pre-paste document and an obsolete conditional-save baseline.
Each confirmed photo write also changes that photo's Browse thumbnail revision,
so visible previews reload the saved sidecar without leaving the folder.

## Hardware keyboard

With a photo open in Preview or Edit, `0`–`5` (top row or numpad) set the star
rating (`0` clears it), `P` picks, `X` rejects and `U` unflags, as on Apple, web and
Windows. `F` or ⌘/Ctrl+0 zooms the canvas to fit, `Z` or ⌘/Ctrl+1 to 100%, and
⌘/Ctrl+= (or +) and ⌘/Ctrl+- step the zoom in and out through the shared zoom model
(`docs/zoom.md`, #5945); the crop tool holds the canvas at fit and ignores them. In the
editor ⌘/Ctrl+Z undoes, ⌘/Ctrl+Shift+Z redoes, and `R` or ⌘/Ctrl+Shift+R resets the
visible group as one undo step, as Apple's Reset Visible Group and web's `R` do. `MainActivity` handles
unconsumed keys through `onKeyDown` and modified shortcuts through `onKeyShortcut`,
after focused views, so text fields and sliders keep their input
(`ui/PhotoKeyCommands.kt`, #5944). The canvas and the editor offer their zoom and
visible group through the activity's `PhotoKeyTargets`. Browse selections do not route
these editor keyboard commands.

## Masks

Detail → Mask authors linear and radial local adjustments
(`docs/design/maple-ui/components/mask-panel.md` and `mask-overlay.md`). The panel lists
the layers with Add linear / Add radial, select and delete; the selected layer shows its
ordered composition (Add / Subtract / Intersect a linear or radial component, then select,
combine, invert or delete components, the last one going only with its layer), group
opacity and inversion, feather, a radial layer's Invert, the seventeen local controls, Reset
and the colour range: an enable toggle, the band centre, an eyedropper and the five range
sliders. The eyedropper samples the open RAW through raw-core's `sample_mask_range`; a
refused pick only replaces the panel's message line. Tablets mount the panel in the
scrolling inspector and phones in the bottom control bar.

While the tool is armed the canvas snaps to fit and `MaskOverlay` draws the selected
layer's (or selected component's) handles: gradient start, end and body; radial centre,
both radii and rotation. A handle press consumes its touch, so the canvas zoom gesture
yields to the drag, and zoom stays live: the overlay sits in the zoomed image box and
counter-scales its pins. The red weight tint (peak opacity 0.55) is raw-core's own
evaluator over JNI. Handles, tint, drags and the eyedropper's sample point all cross one
projective map (`mask_frame`): the crop's inverse, then the manual geometry's (offset,
keystone, rotation, scale, aspect), as the preview samples the frame, so a mask on a
cropped, straightened or Geometry-corrected photo is drawn and picked where it renders.
The map retains the crop-only intermediate frame bounds: empty straightened corners stay
unpickable and untinted even when inverse Geometry maps them inside the source. A drag is one undo
entry opened on its first movement; every panel command is one entry and selection adds
none.

Reading and writing go through raw-core in the native crate (`mask_document.rs`,
`mask_write.rs`, `mask_order.rs`). `XmpDocument` hands raw-core the source text of each
mask container and splices its replacements back in place, appending new containers to
the last primary description. An unchanged layer keeps its source bytes; an edited or new
layer is raw-core's canonical XML, carrying the unknown attributes and child nodes of the
correction it came from. Brush, person and whole-image layers from other hosts, and groups
holding them, are not listed and stay in the sidecar untouched, as do all foreign bytes.
Writing masks migrates the legacy `papp:LocalAdjustments` attribute into containers and
drops it; when the attribute holds an entry or field raw-core does not read, or a layer
Android does not author, the write is refused so nothing is lost. The slider ranges come
from raw-core's `types/local_adjustment/controls.rs` through `tools/codegen.sh`
(`generated/LocalMaskControls.kt`).

## Clone / heal

Detail → Heal (offered for RAW photos only, because raw-core rejects repair spots on a
raster, `AdjustmentFields.rasterRestricted`) places clone / heal spots as on Web and Apple
(`docs/features.md` § "Clone / heal brush"). The panel has the Heal / Clone toggle, size
(0.2–20 % of the frame width), feather and opacity, which seed the next spot and rewrite
the selected one; the spot list with select and delete; and Reset, which removes every
listed spot. Selecting a spot loads its shape into those controls.

While the tool is armed the canvas snaps to fit and `HealOverlay` draws every destination
disc, plus the selected spot's dashed source disc and the line joining them. Spots cross
the same projective frame map (crop, then the manual geometry's inverse, `mask_frame`) and
zoomed image box as the mask overlay (`rememberFrameMaps`), because repairs, like masks, run
ahead of the Geometry warp; each disc is drawn and hit-tested as its frame-space boundary
projected through that map, so under a non-uniform stretch or keystone the outline is the
footprint that actually renders rather than a screen-space circle. Tapping empty
canvas places a spot with the brush, its source 1.5 radii to the right; dragging on from
that tap aims the source. A press on a spot selects it and drags it (the destination
carries its source with it) or the selected spot's source alone. A second finger before
the tap lands leaves the gesture to canvas zoom. A placement, a mode change, a delete
and Reset are one undo entry each; a drag is one entry opened on its first movement;
selection adds none. The overlay handles, list rows and panel controls carry accessibility
labels and `editor-heal-*` test tags.

Spots are read and written through raw-core in the native crate (`retouch_document.rs`).
Each `crs:RetouchAreas` entry is read through raw-core's own parser, so the list is exactly
what renders. An unchanged entry keeps its bytes; an edited or new spot is raw-core's
canonical entry (`serialize_retouch_areas`), carrying the unknown attributes and child
nodes of the entry it came from and Lightroom's own `crs:Seed`, `crs:MaskValue`,
`crs:Flow` and `crs:CenterWeight`. Entries raw-core does not model (Lightroom brush heals)
are not listed and stay in place. A list held only in Lightroom's legacy
`crs:RetouchInfo` strings converts to `crs:RetouchAreas` on the first edit; each converted
entry carries the unknown attributes and child nodes of the legacy `rdf:li` it was decoded
from, on its description. Any edit
retires the entries raw-core decodes from a legacy list (`retouch_legacy.rs`), so they never
render again once the structured list empties; its other content keeps its bytes. A written
list carries `papp:RetouchFrameVersion="2"` while the codec reports that the written
containers still render a spot, entries Android does not list included, and an unrelated
save stamps an unstamped Lightroom list, because the Maple markup the save adds would
otherwise make every reader treat it as the legacy sensor frame. An unstamped Maple list is
that sensor frame: Android lists it upright, converted with the RAW's EXIF orientation as
the inverse of raw-core's `orient_spots_to_sensor`, rewrites every listed entry upright on
the first edit, and refuses the edit when the list holds spots it cannot rewrite
(`docs/xmp-canonical-format.md` § "Repair spots").
Repair runs in raw-core's decode product: a spot change reloads the native model, whose
preparation re-decodes the capture. Copy / Paste settings never moves spots.

## Build and verification

Requires JDK 21, Android SDK 36, Build Tools 36.0.0, NDK 28.2.13676358,
CMake 3.22.1 and Rust's `aarch64-linux-android` target. Set `ANDROID_HOME`.
Building the `x86_64` emulator ABI also needs `nasm` 2.15+ for the AV1
encoder's assembly.

```sh
./gradlew --no-daemon -PmapleAbis=arm64-v8a assembleDebug assembleDebugAndroidTest testDebugUnitTest lintDebug
scripts/with-cloud-api.sh ./gradlew --no-daemon connectedDebugAndroidTest
cargo test --manifest-path native/Cargo.toml --lib
```

See [build and distribution](DISTRIBUTION.md) for ABI packaging, signing,
Play publication, CI device configuration and release qualification boundaries.

Before instrumentation, CI requires launcher focus, a running SystemUI process and
five consecutive samples without an executing SystemUI service. An observed
pre-test ANR permits one recovery reboot; other unhealthy boots fail the job.
Watching every SystemUI service closes the Keyguard-only guard gap (#4984), but
the guard does not prevent an Android service ANR. The AVD therefore boots a native
1280×800 mdpi panel (`scripts/configure-ci-panel.sh`) instead of shrinking the
2560×1600 `pixel_tablet` panel with `wm size`/`wm density` after boot: in the
retained ANRs SurfaceFlinger's RenderEngine used over half of the two guest CPUs
while first-boot SystemUI services starved. The device script asserts the native
panel and refuses any override.
Timestamped host uptime, CPU count and CPU/memory/I/O pressure snapshots are retained
in `ci-artifacts/host-before-emulator.txt` and `host-after-boot-guard.txt` to compare
runner contention with boot ANR evidence. Collection is best-effort and does not
change boot qualification, recovery or test gates.

Device tests open a committed RAW and a real raster, render with Vulkan,
change exposure/white balance, save and undo actual XMP files, recreate the
activity, export JPEG, and check that original bytes are unchanged. They also
cover supplementary Unicode and rejection of exports targeting an original,
including MediaStore/DocumentsUI aliases in both directions. Exports open a
non-truncating read/write descriptor, compare device/inode identity, and only then
truncate/write through that same descriptor. Providers without regular seekable
descriptors are rejected before writing; JPEG rendering finishes before the
export destination is touched. See Android’s [file-descriptor API](<https://developer.android.com/reference/android/content/ContentResolver#openFileDescriptor(android.net.Uri,%20java.lang.String)>).
Editor screenshots are written to `Download/MapleVerification` on the test device.
Compose device tests create their rule with `mainThreadComposeRule`, which queues
effect resumptions on the test clock (`StandardTestDispatcher`). The rule's default
unconfined dispatcher would continue an effect on the worker that finished its
`withContext` and recompose and lay out there while the UI thread draws (#4975);
`ComposeMainThreadTest` keeps effects, composition and measurement on the main thread.
Device color tests compare every OS-decoded channel and its source color profile to the staged float TIFF,
including wide-gamut and 10-bit AVIF fixtures. Cloud persistence tests retain a
late edit through model teardown and round-trip a 17 MiB opaque sidecar.
Host native tests check RAW and raster GPU output against the CPU reference
(maximum two byte levels), generated field access, and stable GPU pool
allocation. The serial renderer worker retains one GPU device and its shader
caches across photo sessions, then closes photo resources and the device before
its thread shuts down. Native tests render a replacement image through that
same warm context and compare it with the CPU reference. These are functional
gates, not physical-device performance
qualification. The 16 ms / 100 MP release requirement remains unqualified.

## Timing on an emulator

The `scripts/timing-*.sh` scripts and the `@TimingBenchmark` device tests measure start-up, scrolling, the
editor, JNI calls, export, folder listing, thumbnail caching and a cloud tile on an **Android emulator**. They
print one line per number (minimum, median, maximum and every round) and set no thresholds; they are not a CI
gate.

- **Emulators only.** The scripts install over the app, replace its saved sources and cloud sign-ins while they
  run (and put them back afterwards, also when a run fails), and clear its caches. They refuse any serial that
  is not `emulator-<port>` unless `TIMING_ALLOW_DEVICE=1` is set. Do not point them at a phone you use.
- **Not phone numbers.** An emulator renders in software (or through the host GPU) on a shared CPU, so its
  times say how the code behaves relative to itself, not how long a phone takes. Say which AVD (device profile,
  RAM, cores, `-gpu` mode) a number came from, run on an otherwise idle host, and give each number its own run.
- **Run one.** Build both APKs, boot an emulator, then call a script with its serial:

```sh
./gradlew -PmapleAbis=arm64-v8a assembleDebug assembleDebugAndroidTest
APP=app/build/outputs/apk/debug/app-debug.apk TEST=app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
MAPLE_TIMING_GPU=swiftshader_indirect scripts/timing-emulator.sh start MaplePerfW2 5580   # prints emulator-5580 and its PID
scripts/timing-device.sh emulator-5580 $APP $TEST sources
scripts/timing-emulator.sh stop 5580
```

`app/build.gradle.kts` excludes `@TimingBenchmark` from the default `connectedDebugAndroidTest` run
(`notAnnotation` instrumentation argument); the scripts select it. Every adb call names its device with `-s`.

| Number                                    | Command (`S=emulator-5580`)                                                             | What it prints                                                                                                                                                                                                                                                                                                                         |
| ----------------------------------------- | --------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cold launch                               | `scripts/timing-launch.sh $S $APP $TEST zero` (also `one-local`, `one-local-one-cloud`) | `TotalTime` and `WaitTime` of `am start -W` after `am force-stop`, which end at the first drawn frame, not when the grid has content; the first launch is discarded                                                                                                                                                                    |
| D01, library sources on the main thread   | `scripts/timing-device.sh $S $APP $TEST sources`                                        | one `PhotoLibrary.sources` evaluation, with zero, one and three local folders, with and without a cloud server; first call and steady state                                                                                                                                                                                            |
| D13, editor open and slider tick          | `MAPLE_TIMING_RAW=<raw> scripts/timing-device.sh $S $APP $TEST editor`                  | open to first presented frame (with and without the original already staged), the first round reported apart from the later ones because it pays the one-time pipeline creation, and `EditorRenderer.draw` per tick on a real `SurfaceView`                                                                                            |
| D16, JNI boundary                         | `MAPLE_TIMING_RAW=<raw> scripts/timing-device.sh $S $APP $TEST jni`                     | microseconds per call of a no-argument native call, `setField` (alternating two values), a descriptor call and a path call, after 20,000 warm-up calls                                                                                                                                                                                 |
| D14, export                               | `MAPLE_TIMING_RAW=<raw> scripts/timing-device.sh $S $APP $TEST export`                  | default JPEG export through `PhotoExport` to a document destination: render, total, and the copy to the destination timed directly                                                                                                                                                                                                     |
| Grid tiles and badges                     | `scripts/timing-device.sh $S $APP $TEST grid`                                           | the real `BrowseGrid` over a warm folder of 2,000 rated photos: time until every visible tile shows its image and its rating badge on first view and on returning to the grid, and for tiles that scroll back in (measured after the scroll call returns, which waits for idle); the first round is reported apart from the later ones |
| Decision 10, warm tile and folder listing | `scripts/timing-device.sh $S $APP $TEST folder`                                         | minimum and maximum over all rounds of provider listings, rows and document queries per warm tile, and tile and 30-tile times, in folders of 200 and 2,000 photos                                                                                                                                                                      |
| Decision 11, cache eviction               | `scripts/timing-device.sh $S $APP $TEST cache`                                          | `trimCache` on a synthetic 64 MiB folder of 1,600 thumbnails (3,200 files) in a private directory under the app's cache directory, over and within its budget; the app's own thumbnail cache is not touched                                                                                                                            |
| D11, tile decode                          | `MAPLE_TIMING_RAW=<raw> scripts/timing-device.sh $S $APP $TEST decode`                  | 512 px tile decoded at full size and with `inSampleSize = 2`, time and bitmap bytes                                                                                                                                                                                                                                                    |
| Decision 12, cloud tile on API 30 and 36  | `MAPLE_TIMING_RAW=<raw> scripts/timing-device.sh $S $APP $TEST cloud`                   | one cloud tile through the thumbnail route (a private PNG below API 31), with the response bytes the server sent for it; the server is a loopback one on the device, so network time is not included                                                                                                                                   |
| Scroll frames                             | `scripts/timing-scroll.sh $S $APP $TEST 2000`                                           | `dumpsys gfxinfo` janky-frame share and frame-time percentiles while swiping a folder of 2,000 photos, started once the app has drawn and then gone quiet for three seconds (at most 60 s; that shows rendering settled, not that every thumbnail is loaded)                                                                           |

`MAPLE_TIMING_RAW` pushes one RAW into the app's private files (`run-as`, debug builds only); without it the
benchmarks use the committed 96 x 64 fixture, whose numbers say little about a real photo. `MAPLE_TIMING_ROUNDS`
sets the rounds (default 7) and `MAPLE_TIMING_TICKS` the slider ticks per round of the editor benchmark
(default 40). The live editor preview runs on the GPU only, so there is no CPU number for a slider tick, and
the editor benchmark checks that a frame was presented and the surface stayed valid, because ticks publish no
per-frame event. On an Apple-silicon Mac the emulator's `-gpu host` mode loses the Vulkan device while the
renderer creates its compute pipelines, so use `swiftshader_indirect` (software Vulkan, as CI does); editor
numbers then measure a CPU-rendered surface.

## Shared design and persistence

`tools/codegen.sh` emits Kotlin tokens, XML colors, adjustment ranges/defaults,
XMP attribute names, and Rust scalar access from the canonical Rust schemas.
`bun src/android/scripts/sync-tool-glyphs.ts` copies the exact Apple/Web tool
paths into Android vectors. The launcher icon is the existing Maple artwork.

Original URIs are opened for reading only. Folder grants persist through the Storage Access
Framework. Folder edits use adjacent stem-swapped XMP files; single-file/share intents use private
sidecars with an explicit XMP export. Single-file opens stream a fresh read into an atomic cache
snapshot and SHA-256 digest before choosing pixels or edits, with import progress and cancellation
checks. Private sidecars include that digest, the source URI, size and modification time in their
identity, so a reused URI with different bytes gets separate edits even when provider metadata is
absent or unchanged. Rendering uses the hashed snapshot; if it is evicted, the user must reopen
instead of reading new bytes under an old identity. Earlier URI/metadata-only private sidecars are
retained and are not automatically assigned to a photo whose identity cannot be verified.
Folder-adjacent sidecars are unaffected. The XMP writer patches owned attributes in the original
XML, retaining untouched foreign bytes, resolves RDF and owned attributes by namespace, and rejects
external-write conflicts. Legacy Maple namespace aliases are read and owned edits remove their older
spelling. If a canonical prefix belongs to a foreign namespace, writes reuse an owned alias or
declare a nonconflicting prefix without rebinding the foreign XML. A shared-core namespace-aware
event reader feeds every native preview/editor/validation/export entry without a DOM or
full-document normalization copy; persisted XML remains lexical. Opaque subtrees are validated as a
borrowed stream and never retained by the adjustment reader. Loading validates the immutable source
and its RDF description without serializing a throwaway document; serialization occurs only for a
real consumer. Each immutable source is parsed once, and scalar/metadata revisions share its
namespace-resolved attributes, so UI lookups do not scan opaque XML on slider ticks. Unstamped
imported temperature/tint keep their foreign or legacy Maple scale when unrelated edits add Maple
metadata, so rating or picking cannot change color. Local sidecar reads detect BOM/XML-declared
encodings, retain the source byte order on save/recovery/XMP export, and reject malformed or
unrepresentable metadata before publication. The byte order is made explicit in the XML declaration;
unknown child text stays verbatim. Cloud responses are decoded by their XML encoding and cloud
writes follow the server’s UTF-8 text API. Existing servers still require stored sidecars to be
UTF-8. See the [XML encoding detection rules](https://www.w3.org/TR/xml/#sec-guessing). Cloud folder
browsing follows bounded cursor pages, including empty media pages, filters before retaining
entries, deduplicates returned addresses and rejects repeated cursors. Cloud derivatives use
persistent identity/edge/pipeline indexes and conditional ETag validation; unchanged loads reuse
their image body, and missing cache files are rebuilt. Back clears a pending open’s loading state
before returning to Browse. The stop-time flush remains active through ViewModel teardown, including
waits behind an earlier save. Cloud XMP responses use the server’s 128 MiB body limit; other JSON
responses remain bounded at 16 MiB. UTF-8 validation uses a fixed-size scratch buffer. Incoming
Open/Share navigation changes only after pending edits save successfully; a conflict retains the
current folder, filmstrip and document. HTTP responses transfer their bounded byte buffer without
cloning it; XML, JSON, hashing and derivative publication consume only its received range. Oversized
declared lengths fail before body allocation. Requests count UTF-8 bytes before streaming through a
bounded character encoder, including supplementary characters split across encoder buffers.

RAW white-balance resets omit the authored pair and provenance and restore the
camera's as-shot controls from the shared core, as one Undo entry. Group resets
also clear their Black & white or Film selector in that same transaction. Thumbnail
identity hashes stream their prefix and XMP through bounded UTF-8 buffers.
HEIF/AVIF live previews set the requested edge inside the OS decoder before
bitmap allocation, and cache separate source-gamut TIFFs by edge. The compressed
source is reused, and full-resolution staging is deferred to export. Local
thumbnail version 4 invalidates previews from the earlier full-image path.
Cache readers open a descriptor atomically with publication/eviction and keep it
through bitmap decoding, including conditional revalidation and cancellation.
Eviction can unlink a path without invalidating an active reader; network and
decoding work remain concurrent. Original-cache leases also span library instances.

Slider ticks replay the resident GPU image (up to 2048 pixels) without CPU
preparation. HSL, B&W, defringe, parametric splits and present geometry are GPU
owned, so their controls do not re-develop the sensor or apply a stage twice.
The resident image is the capture decode (#5380): the capture stages run once
in the fixed as-shot basis, and every tick renders it through the decode's
creative stage (white balance, camera profile, highlight recovery, exposure
gain), so a white-balance drag matches the refined render within one 8-bit
step and never re-develops. The GPU never re-runs a capture stage over that
image; a capture-stage edit keeps the current image until its refine lands,
and GPU capture-stage feedback is the capture refine of #5381.
CPU prefix changes such as capture sharpening and lens corrections refine after
150 ms of quiet on a separate serial CPU worker. Preparation holds immutable
source Arcs, shares the host cancellation signal with the core, and transfers
only a completed current result back to the GPU owner. New edits, navigation
and teardown cancel refinement; source identity, model and revision guards
reject stale uploads. Live GPU requests keep their own cancellation signal,
so a new frame cannot clear an older CPU job's cancellation. Physical frame-time
qualification remains tracked under #4623.

As documented for the shared editor in `docs/pipeline.md`, transparency and CMYK
inputs are rejected before output creation; the editor does not flatten them.

The live canvas negotiates managed wide-color display support and Vulkan's float
surface capability. On that path the shared chain targets Display P3 and the
present pass transports it as unclipped linear scRGB in an RGBA16F surface with a
matching Android dataspace; generated core matrices and numeric CPU/GPU gates
cover the conversion. Other surfaces use sRGB. Physical display and performance
qualification remain under #4623.
Failed sidecar loads block metadata, editing and export
until a successful reload confirms that photo’s save baseline. SAF replacement writes a
temporary sibling before publishing and retains the previous sidecar until the
replacement succeeds. Provider rename semantics still need qualification on
real external/SMB document providers before a release.
Canonical folder sidecars match names case-insensitively, retaining an existing
file's casing through save and recovery. Ambiguous duplicate names stop edits.

At 100% and above, Preview and Edit request a source-pixel window from the
shared core rather than magnifying the 2048px preview. Original dimensions are
read from metadata; a gesture made while those dimensions load retains its
anchor. A separate CPU worker owns immutable decoded source data, the retained
full-frame Auto context, and cancellation through JNI completion. Each request
uses the cropped presentation coordinates and the current sRGB/P3 target;
stale edits or navigation cannot publish a completed window. A bounded pan
margin avoids rendering again for small movements. The GPU worker continues
ordinary preview rendering independently.
Name-only imported Auto white balance adopts its background estimate without
waiting for an in-flight native-detail render's mutex. Each later editor detail
request re-borrows the retained source after the previous render and refreshes
its cached pair before use, so deferred adoption cannot leave it rendering As Shot.
The same estimate check runs after later presented frames, so pasting or restoring
name-only Auto into an already-open RAW starts its estimate without reopening.

Native windows admit at most 8 megapixels of working pixels. Raster decoding
reserves encoded bytes plus 44 bytes per pixel for the simultaneous RGB-f32 and
two RGBA-f32 buffers against a 320 MiB decode budget. Headers and encoded size
are checked before reading the full raster file. HEIC, HEIF and AVIF additionally
preflight their dimensions before platform decoding, including the RGB32F TIFF's
12 bytes per pixel and reserved header space in that same Rust-owned budget.
Raster tile admission separately charges the retained full RGBA source and
encoded bytes, then reserves 96 bytes per working pixel for window input,
chain/scratch, display/quantized output and the JNI bitmap. The shared core
checks that derived limit against both the requested tile and its expanded halo
before allocating either window. Large viewports can therefore fall back to
Preview only even when the source decode fits. Larger raster images,
including typical 12 MP JPEGs, retain preview-only zoom rather than risking a
native allocation failure. Unsupported RAW modes or edits (including Dehaze
and Deep Denoise) also show an explicit preview-only message.
They do not report a magnified preview as resolved native detail. Device tests
check one-pixel texture and window placement in both Preview and Edit, RAW
ownership after GPU teardown, cancellation, and sRGB/P3 bitmap tags.

Native editor calls and surface ownership are serialized on one worker.
`ANativeWindow` is retained until its wgpu surface is dropped. Only one decoded
image is resident. Slider draws coalesce, and undo commits at gesture boundaries.
Saves debounce for 750 ms and flush on navigation/backgrounding.

App-private caches are reconstructible and bounded: staged originals use
512 MiB plus the currently leased file; thumbnails/previews share 64 MiB and, when full, drop to
90% of it. A staging lease prevents eviction during decode/export. Derived keys include
original URI, size, mtime, requested edge, and the complete current sidecar.
An unedited thumbnail extracts the embedded JPEG, with real develop as fallback;
an edited thumbnail/preview uses the canonical develop chain. No derivative is
written into the user's photo folder.

Saved sources are read once, off the main thread, and the grid shows nothing until they arrive.
Decoded grid tiles are kept in memory up to an eighth of the app's memory class and dropped on
memory pressure or when that photo is saved; every tile still runs its normal load and freshness check.
Sidecar reads share a lock, at most four at a time, while a save or a repair of an interrupted save
excludes everything and goes first. The badge scan re-reads only sidecars whose listing stamp changed,
and always re-reads when the provider reports no modified time.

## Cloud connections

Use **Add Maple Cloud server** in Sources or Settings → Cloud for hosted and self-hosted servers;
they use the same connection protocol. Maple opens the server’s HTTPS domain in the system browser
for passkey sign-in. Choose **Open Maple** on the browser confirmation page if it blocks the
automatic callback. Android does not poll with state and verifier alone. A one-time PKCE code
returns through `maple-app://auth-success`; tokens never appear in callback URLs. Access/refresh
tokens and pending verifier/state are encrypted with an Android Keystore key, and expired access
tokens refresh once before retrying. Loopback HTTP is supported for development. Disconnect revokes
the server session when reachable and always removes this device’s credentials.

On the server's own network, data requests skip the public URL. Before the first request of a
server, Maple reads its public `GET /api/network/local-address` (3 s timeout) and probes the
advertised addresses strictly in order, the managed HTTPS hostname first and the legacy ip:port
second (1.5 s each). An address is used only if it answers with a report that lists that same
address, scheme and port. A server registered over HTTPS never uses a cleartext address, so tokens
and photos stay under TLS and the certificate is checked normally. The first request waits at most
5 s for this; after any failure the registered URL is used and the failure is remembered. The
registered URL stays the identity of the connection: sign-in, token refresh, logout, stored
credentials, document ids and cache keys never use the local route. A change of the default network
(`ACCESS_NETWORK_STATE`) re-checks after 1 s: a working route is confirmed with the same probe and
kept, and only a route that no longer answers falls back to a full resolve. The same re-check
re-resolves a server that has no route. A GET or HEAD that fails over the local route before any HTTP
status is read is sent once more to the registered URL; that fallback never retries on an HTTP
status, and any other method is never resent. The token refresh after a 401 and the second ask for a
first folder page after a 409 are unchanged and use the routed address. A route that fails is
dropped and a re-check follows after about one second. Servers on this
device or the emulator host alias (`localhost`, `127.0.0.0/8`, `::1`, `10.0.2.2`) are not routed.
There is no setting and no re-check when the app returns to the foreground; the operator can
override the advertised address on the server. The app's cleartext policy only allows loopback
and the emulator alias, so an HTTP address on a real LAN never passes the probe and the registered
URL is used.

Library reads use the unified folder/image/thumb/preview routes. Server derivatives are
freshness-checked by the server; Android 10/11 convert the server thumbnail to a private PNG because
the OS has no AVIF decoder. Listings carry a thumbnail token that rides each tile request as `?v=`; a
cached tile with that token is shown without a request, except a photo this app saved since the
listing, which always asks. XMP writes require `content-etag-v1`, a strong `If-Match` or create-only
`If-None-Match: *`. A conflict retains unsaved edits; **Reload saved edits** asks before discarding
them. Older servers without conditional saves must be upgraded before editing. The cloud device test
exercises real HTTP, Keystore persistence, PKCE/state checks, cancellation during redemption,
refresh/disconnect ordering, nested Unicode paths, real XMP saves/conflicts, and original-byte
preservation against a temporary fixture server. Live account/passkey-provider and physical-device
qualification remains outstanding.

**Search** queries the selected server through `/api/search` and `/api/search/facets`. Free text
uses `placeQuery`, Apple's natural-language ranked field; `q` only matches filenames. Today / Last 7
days / Last 30 days / This year use iPad's date ranges; People and Places are multi-select facets,
retaining removable missing selections. Typing debounces 350 ms; filters run immediately. Results
retain server order, with Search order / Name / Rating choices and open-ended ranked counts
("5,000+"). **Show more** follows `nextCursor` or `page` with `rankPin`; `409 rank_engine_changed`
restarts without the pin. Loading/error states replace empty-library chrome. A failed new search
clears old results; facet failures retain the page. Unaddressable and non-photo rows are omitted
(`CloudSearch.kt`, `CloudSearchPanel.kt`). **Timeline** lists dated photos newest first, grouped
under month/year headers with server bucket counts (`/api/search/buckets`). Show more pages to the
end. Its owner menu offers All owners, Only my uploads and server owner facets; failed facets have
Retry owners. Refresh reloads the active owner; Retry preserves loaded pages. A dedicated
`CloudTimelineViewModel` clears stale results on account/server changes and sign-out. Loading, empty
and error states remain distinct (`CloudTimelinePanel.kt`). Both tabs open Preview/Edit with their
loaded results as the filmstrip and save via conditional cloud XMP writes above.
`CloudTimelineIntegrationTest` runs against the real API through `scripts/with-cloud-api.sh`.

### Panoramas

Select two or more photos in a connected server's folder and choose **Merge to panorama…**: the
server previews and stitches, Android follows the jobs and opens the output in Preview. Include and
Exclude seam regions can be drawn or typed on the preview where the server supports them. See
[pano.md § Android client](../../docs/pano.md#android-client-5994) and `PanoramaIntegrationTest`.

### RAW+JPEG pairs

Browse, Timeline and Search send `stack=1` only when `/api/display/config` advertises
`stack_pair_ops_supported: true` and the user's `stack_raw_jpeg` display setting is on (default on).
`CloudStackPolicy` caches the config per server for 30 seconds and clears it on sign-in/disconnect.
Older servers keep two tiles. A folded `Photo` retains the RAW and JPEG's server IDs and locations;
its thumbnail shows `RAW+JPEG`, without a filename caption. Accessible names still identify the
photo.

Write-path audit:

- `CloudPairOperations` renames, moves, copies or trashes a folded photo with one
  server request carrying `companion_id` or `companion`; collisions skip both files.
  Missing capability or an unindexed/missing member refuses the operation with a
  clear message instead of changing only the RAW. The app currently has no
  original-file rename/move/copy/trash controls.
- Editor saves, ratings/picks and batch Paste settings use the shared stem's one
  conditional XMP sidecar. A folded batch selection therefore writes it once.
- Photo export renders the RAW only; XMP export copies the shared sidecar. Neither
  changes either original. Incoming share/open intents retain their single-file behavior.
- The system DocumentsProvider is a file-system view, not a photo grid: it never
  folds, keeps both names occupied for create/upload, and renames/trashes only the
  explicitly selected document. It never silently changes a hidden companion.

`CloudStackPairIntegrationTest` proves one real-API tile, pair rename and pair trash,
checking both originals' hashes before trash. Run it through `scripts/with-cloud-api.sh`
with a built API native library and `-Pandroid.testInstrumentationRunnerArguments.class=app.justmaple.aperture.CloudStackPairIntegrationTest`.

Connected servers also appear in the system Files app and every app's document
picker as **Maple Cloud** (`MapleDocumentsProvider`): browse, on-demand
downloads, server thumbnails, create/upload, rename and trash where the server
allows, with change-feed refresh. Originals and existing sidecars stay
read-only there. See [Android documents provider](../../docs/android-documents-provider.md).
Its device tests need a real Maple API: run them through
`scripts/with-cloud-api.sh ./gradlew connectedDebugAndroidTest`.

Numeric raster availability is generated from the Rust raster validator and cross-checked by the
native test. RAW-only sliders are hidden for raster inputs and rejected by the native boundary.
**Reset RAW-only sliders** recovers an incompatible numeric sidecar from the initial build after
confirmation, only when the shared Rust validator accepts the full candidate. Sidecars with
unsupported structured or enum edits keep their original XMP and error; numeric recovery is
unavailable rather than saving a partial reset. AVIF originals are converted through the OS decoder
on Android 12+; older versions do not advertise AVIF originals. HEIC/HEIF use the same staging path:
the OS retains the source gamut and native RGBA8, packed 10-bit or F16 output. JNI transports those
channels into a float32 TIFF with a matching input ICC profile, without a forced sRGB or 8-bit
conversion. Profile colorants and parametric transfer curves come from the [OS RGB color-space
metadata](https://developer.android.com/reference/android/graphics/ColorSpace.Rgb). The shared core
converts it to scene-linear Rec.2020. Non-parametric HDR transfer curves fail explicitly rather than
being reinterpreted as SDR. Older PNG stages are excluded by the versioned stage identity.

Tablet editing now uses a floating capsule header, centered collapsible filmstrip, a translucent
trailing inspector and tool dock over a bounded full canvas. Phone controls use the compact bottom
surface; the same editor state survives panel changes and activity recreation. The header RGB
histogram samples the presented surface after 300 ms idle through Android PixelCopy, with one
reusable 256×128 bitmap, outside the Rust render loop. See
[PixelCopy](https://developer.android.com/reference/android/view/PixelCopy). The inspector can be
hidden, and resetting its current slider group creates one undo step. Auto/Neutral profiles remain
available under More photo actions.

Library uses floating source/action controls and a page title. Folder browsing
matches Maple’s 180×64 tiles (4 dp radius, Maple’s rounded primary folder glyph, 14 dp
side padding and single-line Lato labels) in a separate wrapping block above
the photo grid. Tile sizes stay fixed when photo thumbnail sizes change. The
Folders navigation section uses lazy nested rows with 16 dp indentation,
independent disclosure controls, active-row fill/2 dp primary border, and
auto-reveals the selected folder after grid navigation. Parent navigation uses
actual provider-listing ancestry, including providers with opaque document IDs.
Hidden dot folders stay out of Browse and navigation. Local folders and cloud
libraries share the tree; failed listings expose retry. The canonical rounded
folder/chevron paths are exported from MapleUI’s bundled font by
`scripts/sync-navigation-glyphs.py` (Python fontTools). Lato and icon licenses
are bundled in the APK.

Settings is a
centered grouped sheet with working General, Cloud, Sources and About panes.
The walkthrough captures Library, Preview, Edit, Settings and Cloud Settings;
it verifies capsule/inspector separation, panel collapse/reopen, real histogram
readiness, ratings (including authored decimals), reset/undo and nested navigation.
`FolderNavigationTest` opens a real OS document folder, creates nested/hidden
folders and long names, and verifies tile layout, selection/reveal, independent
disclosure, parent/back navigation and original bytes.
Advanced editor tools, remaining Settings destinations, canvas gestures and exact
platform glass treatment remain tracked in #4623.

The Crop tool's overlay comes from the shared Rust overlay surface (#5715), as on
Apple: raw-core's `crop_overlay` (mask outside the crop, frame with the dragged
handle's edges emphasised, rule-of-thirds grid, corner dots) is rasterized over JNI
(`crop_overlay.rs`) into its own bitmap layer, overscanned past the viewport so edge
dots draw whole, above the photo surface, so a handle drag never re-renders the
photo. Each of the eight handles is an accessible element placed at raw-core's
`crop_handle_centers`. The native test checks the Android entry against the shared
reference bytes.

Portrait canvases fit both viewport axes, including when error banners change the available height.
`PortraitCanvasTest` checks the real oriented RAW surface bounds and captures its frames.
`SafSidecarTest` grants access through the system folder picker, creates/replaces adjacent XMP,
replays interruption before/after publication through a fresh library instance, rejects stale
baselines and verifies original RAW bytes. A synced app-private transaction journal records the
staged, backup and canonical names before any replacement rename. Recovery restores old edits or
adopts the completed publication, preserving provider-assigned names and changed document IDs.
Providers must support create, rename and delete. Failures identify the operation and exception and
retain a stack trace in logcat. Sidecar reads, recovery and saves share one persistence mutex across
library instances in the app process. `SafRecoveryConcurrencyTest` pauses a real provider read at
each recovery boundary and verifies that a second library waits, keeps the original bytes, and
rejects a later external sidecar edit (#4771).

A single batched folder query populates local names/URIs/metadata. Thumbnail sidecar lookups reuse
that snapshot; open/save/list/recovery refresh or invalidate it, while XMP contents are always read
fresh. The tile pipeline shares a listing for each of the last few folders (the photo folder, `.maple/`
and `.maple/thumbs/`), held softly so the system can reclaim it, for up to a second; this app's own
saves, exports and cache publication, and a folder refresh, drop it. Only lookups use it: a shared derivative is made visible after fresh listings of the photo folder and its sidecar, so a sidecar another app adds within that second stops the publication instead of being published over. Metadata-only RAW sidecars keep
the embedded-preview fast path. The local thumbnail cache key
includes Android thumbnail version 2 to retire earlier unnecessarily developed culling previews.
Incoming Open/Share MIME filters advertise supported formats only, with an Android 12+ AVIF alias;
file-picker inputs are validated before opening.

## Shared folder caches

Folder libraries reuse and populate the portable `.maple/` cache through Android document providers.
Thumbnails use `.maple/thumbs/<filename.ext>.avif` at 512 pixels / quality 55; previews use
`.maple/previews/<filename.ext>.avif` at 1280 pixels / quality 70. Neither name carries a pipeline
version (#4793, #5007). Warm shared reads do not stage or develop the original. Hosted preview
descriptors allow JPEG/WebP/PNG reuse, with newer canonical AVIFs taking precedence.

Reads validate actual format, dimensions, original/XMP freshness and source identity. Writes use
complete synced siblings and safe provider rename, with original/sidecar descriptor checks and
source revalidation. Transparent raster inputs retain the core's explicit rejection before any
derivative is created; they cannot publish opaque substitutes into the shared cache. Private
read-through copies remain bounded by the 64 MiB derivative budget. Read-only or unsupported
providers fall back privately; single-file imports and authenticated cloud caches retain their
existing behavior. Android 10/11 decode shared AVIFs to private lossless PNGs for display; shared
files always remain AVIF. See [caching](../../docs/caching.md).
