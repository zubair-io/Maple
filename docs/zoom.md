# Zoom and tile rendering

Maple's canvas has one zoom number — `pixelScale`, real screen pixels per image pixel — shared by the Apple and Web editors. `0` means fit-to-viewport, `1.0` means pixel-perfect 100% (one image pixel on one _device_ pixel, so 100% is genuinely 1:1 on a Retina display), and the cap is `8.0`, raised to fit or fill when either exceeds it. The floor is half of fit, and a _fill_ stop covers the whole viewport (see [Zoom range and stops](#zoom-range-and-stops)). Everything downstream is a consequence of that number: at fit, both platforms render the whole image at viewport resolution and nothing more; zoomed in past 100%, rendering a full 100 MP frame would be wasteful and, on iOS, fatal, so Apple switches to developing **only the visible rectangle of source pixels** through a dedicated tile entry point in the Rust core. The Rust tile path pads the requested rectangle so filters that read neighbouring pixels still see context, then trims the pad away — the pad grows per render to the reach of the spatial stages the model engages, frame-anchored point ops are told where the tile sits, dehaze recovers from the frame's haze map measured once on a fixed proxy grid (#3287), and the few stages that still need a whole-frame product (BM3D deep denoise) or an unsupported opcode mapping are _refused_ so the caller falls back to a bounded whole-image render. Web CPU fallback uses the same single visible-patch approach at 100% and above; its sized whole-image preview remains underneath while native refinement runs.

Apple's tile consumer is `NativeDetailRenderer`: it develops a single viewport-sized patch and paints it as an overlay above the base preview. (The older 512²-grid `TileManager` compositor, once gated behind `EditSession.deepZoomEnabled = false`, was retired in #3288.)

## The zoom model

| Concept           | Apple                                                      | Web                                                                   | Android                                                       |
| ----------------- | ---------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------- |
| Zoom state        | `CanvasZoomModel` (FFI value)                              | `CanvasZoomEngine` slots; `ImageCanvasService.pixelScale` / `pan`     | `CanvasZoomState` slots (JNI value)                           |
| Fit sentinel      | `0`, resolved by `CanvasZoomContext.effectiveScale`        | `0`, resolved by the shared model (`canvas_zoom_effective_scale`)     | `0`, resolved by the shared model (`QUERY_EFFECTIVE_SCALE`)   |
| Maximum           | `max(8.0, fit, fill)` (`max_zoom`)                         | same                                                                  | same                                                          |
| Fill              | `CanvasMath.fillPixelScale` (larger axis ratio)            | same; reached by pinch detent (the editor hides the badge)            | same; the badge and a pinch detent                            |
| Floor             | `fit × 0.5` (`minFitFraction`); a pinch can rest below fit | same                                                                  | same                                                          |
| Detents           | within 4% of fit or fill (`detentTolerance`), on release   | same                                                                  | same                                                          |
| Keyboard commands | F / ⌘0 fit, Z / ⌘1 100%, ⌘= / ⌘- step                      | F / ⌘/Ctrl+0 fit, Z / ⌘/Ctrl+1 100%, ⌘/Ctrl+= / ⌘/Ctrl+- step         | F / ⌘/Ctrl+0 fit, Z / ⌘/Ctrl+1 100%, ⌘/Ctrl+= / ⌘/Ctrl+- step |
| Wheel zoom        | `exp2(deltaY × wheelZoomSensitivity)`, sensitivity `0.015` | same, with `-deltaY` (browser wheel sign); Cmd/Ctrl-wheel or trackpad | none                                                          |

The zoom model and the viewport ↔ image mapping live in the Rust core, in `src/raw-pipeline/raw-core/src/canvas/` (#5714): `zoom.rs` is the state machine, `zoom_rules.rs` the detents, steps, stops and anchored-pan formulas, `zoom_context.rs` the per-call geometry with the pan clamp, and `mapping.rs` the `CanvasMath` snapshot (fit and fill scales, display frame, render targets, visible source rect). Every function there is a total function of plain `Copy` values: no allocation, no panics, and NaN or negative sizes degrade to "unknown" instead of propagating. `raw-ffi` exposes them by value (`canvas_zoom.rs`, `canvas_math.rs`, `maple_canvas_*`): the host passes its `MapleCanvasZoomState` into each transition and keeps the state that comes back, so Rust holds nothing between gesture frames. Apple was the first adopter: `src/apple/Packages/MapleCore/Sources/MapleRender/Editor/CanvasZoomModel.swift` and `CanvasMath.swift` are thin wrappers that convert CoreGraphics values, and the Rust unit tests pin every rule the Swift tests check. Every other platform runs the same model: Linux links raw-core directly (`src/linux/src/app/zoom.rs`; see [Linux native canvas](#linux-native-canvas-4317)), Web loads it as a small WebAssembly module built from that source (see [Web](#web)), the Windows app links raw-core directly (`src/desktop/src/zoom.rs` and `src/desktop/src/editor/zoom.rs`; see [Desktop shell](#desktop-shell-gpui)), and Android reaches it through its JNI bridge (see [Android canvas](#android-canvas-5714)).

The same module holds the rest of the canvas's pure rules. `native_detail.rs` is deep-zoom tile selection: the 1:1 gate, the detail rect (the visible rect rounded outward and clamped), the pan-reuse margin (#2063), the decode halo with its texture-edge fallback (#5169), and the visible-region decision that keeps a published patch across a small pan. `render_schedule.rs` is the two-phase scheduling rules: generation advance and staleness, refusing a stale fast tail's refine (#3363), the native-detail-or-whole-image refine route, and the skip when the refine target is no larger than the fast one. `crop.rs` is the crop tool's geometry: the fit footprint (the canvas fit rule exactly — an image smaller than the viewport is upscaled to fit, as the canvas paints it, so the crop overlay lies on the photo), view ↔ normalized mapping, handle hit-testing, handle resizes with an aspect lock, moves and centred aspect presets. On Apple `NativeDetailLOD` (in `NativeDetailRenderer.swift`), `RenderActor`, `EditSession+RenderScheduling.swift`, `EditSession+DeepZoom.swift` and `Editor/CropGeometry.swift` read them through `canvas_native_detail.rs`, `canvas_render_schedule.rs` and `canvas_crop.rs` in `raw-ffi`. The crop tool's overlay itself — mask, frame, grid and corner dots — is drawn by the shared overlay renderer in `overlay.rs` onto its own upright layer above the rotated image, and Apple positions one accessible element per handle from `crop_handle_centers` (#5715, see [pipeline § the GPU path](pipeline.md#the-gpu-path)). There is no straighten-to-fit rule to share: straighten rotates the image under the crop rect with no corner fill on every platform, by design. Web, Windows, Android and Linux still carry their own copies of these rules, which later slices of #5714 move here.

The state machine is a value type holding scale, pan, and the pinch-start captures. It exists because `MagnifyGesture.magnification` is _cumulative_: multiplying it into the live scale every frame compounds exponentially, so each frame re-derives scale and pan from the values captured at pinch start rather than from the previous frame. The same model exposes gesture arbitration as intents rather than leaving each host to re-derive the rules: `dragIntent` is `.editing` at fit and `.pan` when zoomed; `wheelIntent(commandHeld:)` is `.zoom` with Cmd, otherwise `.pan` when zoomed and `.editing` at fit. Double-tap toggles fit ↔ 100% in both the editor and the full image view (Preview, #5762), because pixel-perfect is what you need to judge noise reduction and sharpening.

Web runs the same model, so every rule in this section and the next applies to the web canvas unchanged; only gesture recognition (pointer and wheel events) is web code. The web editor's scrub drag and armed-tool wheel nudge follow the model's routing too: they work at fit and below, and give way to panning once the image overflows the viewport.

The always-visible zoom percentage badge lives at the viewport's bottom-leading corner on Apple (`src/apple/Packages/MapleEditorUI/Sources/MapleCanvasUI/CanvasZoomHost.swift`, accessibility identifier `canvas-zoom-indicator`). Each click or tap advances it through the stops fit → fill → 100% → fit; from any other zoom it returns to fit and clears pan. Its accessibility label names the next stop. The header's More menu also has Zoom to Fit and Zoom to Fill. `View > Zoom` exposes Zoom to Fit (⌘0), Actual Size (⌘1), Zoom In (⌘=) and Zoom Out (⌘-); the same shortcuts work with an iPad hardware keyboard. Steps preserve the image point at the centre of the visible area and use the same floor and cap as pinch. Option+arrows pan 32 points (Shift: 128), clamped by the same pan model as pointer input. Bare F / Z also select fit / 100%; text fields own their keys. Commands follow the active scene's ready canvas and are disabled outside it. On iOS `pixelScale` is frozen during a pinch — the zoom is a compositor transform — so the badge reads a live scale value instead; macOS updates `pixelScale` continuously. Two fingers rarely lift at the same instant, and between the lifts iOS reports the pinch about the remaining finger, sometimes with a stepped scale; when the finger count changes the host re-anchors the gesture (`pinchRebased`, `CanvasZoomModel::pinch_rebased`) so the new input reproduces the frame on screen, the remaining finger pans it 1:1, and the release commits what was shown (#5732).

## Zoom range and stops

The editor canvas and the full image view both draw the photo edge to edge on iPad, the open Duo and the Mac — beneath the status bar, header and controls — and fit means the photo fits the part of that screen the chrome leaves visible (#5710, #5749; see Visible area below). A conventional landscape iPhone keeps its inset canvas, so the photo stays clear of the sensor housing and home indicator on its long edges. The open Duo can report a compact height in landscape, so the screen's shape decides instead of the size class: a phone screen wider than 1.6:1 keeps the inset (`FullBleedCanvas`). Every conventional iPhone is at least 16:9, and the open Duo's inner display is about 1.4:1. The crop tool keeps an inset canvas so its handles clear the controls.

- **Range.** Zoom runs continuously from `fit × 0.5` to the cap, `max(8.0, fit, fill)` (`max_zoom`, `CanvasZoomContext::max_scale`). On a normal photo that is 800%; a tiny image or crop can fit far above it — a 64×64 image in a 2000×1600 px viewport fits at 25× and fills at 31.25× — and there the cap rises to the larger of the two, so zooming in (⌘=, Cmd+wheel, pinch, double-tap) never shrinks the image and both stops stay reachable. A step or wheel at the cap, or at the floor, changes nothing. A step, wheel or double-tap that reaches fill's scale is a free scale, not the fill stop: only the badge, Zoom to Fill and a pinch released in fill's band select fill. A step or wheel that starts outside the range (100% on such an image sits below the floor) never moves the wrong way, and a pinch beginning there treats that scale as its floor; a geometry change mid-pinch holds the pinch to the new floor and cap. At rest a resize never changes a free scale, so one that ends up above a cap the resize lowered keeps its size; zooming in from there does nothing. A pinch below fit keeps the image point under the fingers, exactly as above fit, so crossing fit in either direction is continuous. A pinch let go below fit rests there, like ⌘- and the wheel (#6755). A pinch past the floor does not stop dead: it keeps shrinking the image with growing resistance, at most to `floor / 1.25` (UIScrollView's rubber band, `(1 − 1/(x·0.55/d + 1))·d`, on the log of the scale), and its release springs back to the floor with the same eased settle as any release (#6767). A pinch that starts inside that band (a settle grabbed mid-spring, or a pinch re-begun with another finger) is a stretch, not a new floor: it keeps the plain floor and continues the band's resistance, so its release springs back too (`is_stretched`, #6773); 100% is a stop and is never read as a stretch; at rest below fit the image is centred in the visible area and cannot be panned (unless the host names a pan area, below), and the move to the centre is animated (see Pinch release).
- **Fill.** `max(visiblePx.width / image.width, visiblePx.height / image.height)`, capped at `max(8.0, 8 × fit)` so a sliver image cannot ask for an unbounded zoom (a 20000×100 image's fill stays at 8×) while a tiny image keeps a fill that really covers the visible area: the image covers the visible area with no letterbox, whatever its aspect ratio, and only the overflowing axis pans. `CanvasZoomModel.fillsViewport` marks the stop so a rotation or window resize re-resolves it and the image keeps covering the new viewport.
- **Pinch detents.** A live pinch has no detent: every frame follows the fingers (`pinch_scale` only caps it and stretches it past the floor). Before #5749 the live frame snapped to fit or fill inside their 4% bands, so the picture jumped as the pinch entered a band, and below fit the anchor rule changed at the boundary — the snap the owner saw. The detents now act on release only: a release within 4% of fit (`detentTolerance`) settles on fit; a release within 4% of fill settles on fill; where the two bands overlap the nearer stop wins and fit wins a tie. The move to the detent is animated (see Pinch release).
- **Discrete zoom.** ⌘- from fit continues below fit down to the floor; ⌘= or Cmd+wheel from below fit stops once at fit before continuing. Wheel zoom has no fill detent, since each wheel event would otherwise re-enter it.
- **Deliberate stops.** The badge cycles fit → fill → 100% (`CanvasZoomModel.advanceStop`), skipping a stop that falls within the detent band of an earlier one — an image whose aspect matches the viewport has no separate fill. The cycle is a list of named views, not a zoom-in control: on an image that fits above 100% it still runs fit → fill → 100%, and the 100% stop shows true pixels, smaller than fit. The editor's double-tap stays fit ↔ 100% for every image that fits below 100%. Where the image fits at or above 100%, so 100% would shrink it, the double-tap zooms to the cap instead (an image that fits at 200% double-taps to 800%), and stays at fit if the cap is inside fit's detent band. Preview hosts the same canvas (`PreviewCanvasPage`, #5762) with the same stops, double-tap and badge; it shows its stills until the photo is zoomed past their resolution and only then renders the RAW (`PreviewCanvasRender`). Its drag follows Photos: at fit or below, sideways turns the page and down dismisses; zoomed in past fit it pans, and what the pan cannot take once the photo's edge reaches the screen's moves the page (`CanvasDragOverflow`).

### Visible area

Fit, fill and the centred position use the visible area: the canvas minus the safe-area insets (when the canvas runs beneath the system bars) and minus the chrome floating over it — the header pill, the inspector or dock, and the filmstrip. Each chrome surface reports its global frame (`.coversCanvas()`, `CanvasCoverFramesKey`), and `CanvasViewportInsets.covering` attributes each frame to the one edge whose inset removes it at the least cost, so a header becomes a top inset, a side inspector a side inset and a dock a bottom inset. The insets reach the core on the context (`Insets`, `CanvasZoomContext::with_insets`); `home_pan` is the pan that centres the image in the visible area. The pan convention is unchanged — image centre minus viewport centre — so readers and overlays need nothing new.

At rest, an axis where the image is larger than the visible area pans until its edge meets the visible edge; a smaller axis stays at home. During a pinch the clamp is the same width on both sides of fit (`pinch_clamped_pan`): the image may move anywhere it stays covering the visible area when larger, or inside it when smaller, so the anchor holds and the limit is continuous through fit.

A host can name a pan area apart from the fit area (`CanvasZoomContext::with_pan_insets`, `MapleCanvasZoomContext.pan_insets`, `CanvasZoomHost(panCoverFrames:)`). The Apple editor does, on every device (#6616, #6755): it fits the photo where Preview does, beneath its floating header, filmstrip and controls, and passes those controls' frames as the pan area, so Edit and Back never change the zoom. Fit, fill and the centred position still use the fit area. On each axis the photo may then rest anywhere it covers the pan area (when larger) or sits inside it (when smaller), and at its fitted home. That makes a fitted photo pannable, so a drag at fit moves it clear of the chrome (the zoom becomes a free scale at fit's size), and a photo pinched below fit can be moved anywhere inside the pan area. A photo moved or shrunk this way goes back to fit when the editor hands the canvas to Preview. Preview sets no pan area, so a drag at fit stays a page turn or a pull-down, and neither do Web, Windows, Linux and Android.

The chrome reports its frames a layout pass after the canvas measures its viewport, so the editor's canvas draws the photo only once they have reached the zoom (`CanvasZoomController.isChromeMeasured`): its first frame is where the photo rests. The chrome's first report places the photo; it never animates it (#5769). Canvases without such late chrome (Preview) draw as soon as they measure.

Showing or hiding chrome changes the insets. At fit the image re-fits and re-centres in the new visible area, and fill likewise re-resolves to cover it; at any other zoom the image stays exactly where it is, only its pan range changes. A chrome change during a pinch waits for the release on Apple. A viewport, display-density or image-size change mid-pinch carries the frame on screen into the new geometry and the pinch continues from it (see Continuity below).

### Pinch release (Apple)

Only finger motion moves the photo directly. Anything else that puts the zoom somewhere new — a release below fit moving to the centre, a detent, the resting pan range, a chrome change — commits the settled state at once and animates the picture from the frame that was on screen (`CanvasSettleAnimation`, a critically damped 0.35 s spring drawn as a compositor transform over the settled frame). The spring is the core's (`settle_frame`, `critically_damped` in `raw-core/src/canvas/settle.rs`, #6773): the scale eases geometrically and the pan linearly, so every host draws the same curve and owns only the clock. Windows, web (`canvas_settle_frame`) and Android (`maple_android_canvas_settle_frame`) call it; Apple's `CanvasSettleAnimation` still carries a Swift copy of the same curve. The animation is a function of time, so whatever interrupts it starts from what is showing (#5742). Deliberate zooms use the same animation: a double-tap, the badge, ⌘0 / ⌘1 / ⌘= / ⌘- and bare F / Z, Option+arrow pans, entering Crop or Mask (which fit) and the wheel landing on fit. The controller reports each as a `CanvasCommandedMove` carrying the frame shown before it, and the host animates from that frame (or from the running animation's current frame) to the new resting frame (#5741). An ordinary wheel zoom or wheel pan follows the wheel directly. A pinch or pan holds the frame on screen exactly as the resting state (`hold_shown`; ignored before the image size is known) and moves it from there. A frame caught mid-spring below the floor is held stretched; a pinch takes the stretch over, and any other input (`wheel_pan`, `wheel_zoom`) starts from the floor (`out_of_the_stretch`). A settle after a chrome change interpolates from the old geometry, so that frame can lie outside the new pan range: the gesture's clamp then widens to include its starting pan (`pinch_clamped_pan_from`, `clamped_pan_from`), so the fingers can bring the photo back in but never push it further out, and the release settles it into range, animated. A wheel zoom or wheel pan mid-animation also holds the shown frame first. A discrete command — double-tap, badge, a menu command — acts on where the zoom was heading, and the animation carries on from what is shown to the new target. During a live pinch a command is not animated: the fingers own the frame, and the pinch continues from the command's result.

### Overlays follow the photo (Apple)

Every canvas overlay — the mask tint and handles, the heal discs, the crop overlay, and the white-balance, colour-range and curve pickers — is placed through the exact transform the photo is drawn with, in the same frame (#5743, #5744). The controller holds what is drawn over the committed zoom (`CanvasZoomController.presentation`): the live iOS pinch (`livePinch`, published by `gestureTransform`) and the running settle animation (`showSettle`). The leaf's compositor transform is `presentedTransform(at:)` and overlays place themselves from `presentedGeometry(at:)`, its display frame and pan, so a live pinch, a drag, a settle and a commanded zoom move them with the photo instead of leaving them at the committed frame and snapping on release. Pickers read the presented geometry at the tap.

Zoom is held at fit with zero pan while the Crop tool is armed (`lockZoomAtFit`): the crop overlay is drawn once at the fit footprint by its own layer (#5715), and its handles must stay on the photo and within reach. Pinch, ⌘-wheel zoom, double-tap, the badge, ⌘0 / ⌘1 / ⌘= / ⌘-, bare F / Z and Option+arrow pans do nothing until another tool is armed (the plain wheel still nudges the armed tool); the menu items and the badge are disabled. A gesture that interrupts a settle while locked does not hold the in-between frame. Arming Crop mid-pinch ends the pinch at fit, and the rest of that gesture is ignored. Mask and Heal keep zoom live — zooming in is how you place a handle or a spot precisely — and their overlays follow it. Web holds all of these overlays at fit instead (see [Web](#web)).

The open Duo's group switcher (Light / Color / Effects / Detail) sits in the editor header's row instead of the system navigation bar, so the header and every top control share one level at the top safe area. The landscape vertical control bar is docked flush to the trailing screen edge.

The web canvas follows the same range, detents, pinch release and badge cycle (#5714), and its double-click is the editor's fit ↔ 100%. A pinch release eases onto where it landed along the core's spring (`image-canvas.zoom-settle.ts`, one frame per animation frame, #6773); a second finger landing mid-settle takes over from the frame on screen, and any other write to the view ends the settle where that write put it. Commands still draw their settled frame directly. The badge sits in the canvas component's own toolbar, which the web editor hides, so in the web editor fill is reached by a pinch detent; ⌘/Ctrl+0, ⌘/Ctrl+1, ⌘/Ctrl+= / - and double-click cover the other stops.

### Continuity (all platforms)

The rule the shared model enforces (`raw-core/src/canvas/zoom_continuity.rs`, #5717): only finger or pointer motion moves the image. Every other discontinuity continues from exactly what is on screen. A live gesture always continues from the frame a transition produced: the model keeps the live input (`pinch_last_magnification` with `pinch_last_centroid`, and `drag_last_translation`), and every transition that is not a gesture frame re-captures the live pinch and drag on its result. The next pinch or drag frame with the same cumulative input therefore reproduces that result, and later frames move on from it.

- **Pinch capture.** A pinch measures from a magnification baseline (`pinch_start_magnification`): the live scale is `start × magnification / baseline`. The capture frame takes its magnification as the baseline, so a capture never moves the image, whatever magnification the platform reports first. A re-capture keeps the shown pan exactly, even outside the range (the clamp widens to include it).
- **Zoom commands during a pinch or drag (#5737, #5738).** Fit, fill, 100%, the steps, the badge, double-tap, wheel zoom, wheel pan and keyboard pan all apply, and the live gesture continues from their result. A command no longer clears the pinch, and its result is not undone by the next pinch frame; a drag after a wheel step moves the photo by the new motion only.
- **Geometry changes (#5736, #5740).** `geometry_changed(previous, context)` carries the zoom from the previous viewport, insets, display scale and image extent to the new ones. Fit re-fits, fill re-resolves, and 100% or a free scale keeps its pixel scale. For a resize, an inset change or a density change, the image point at the viewport centre stays there: a resize or an inset change keeps the pan, and a move to a display of another density scales the pan by the change in points per image pixel. A different extent of the picture (a crop applied or cleared) keeps the pixel scale and the pan, which is measured from the new extent's centred position. A live pinch carries the frame it was showing the same way and continues from it. A host that draws the committed frame during a pinch (macOS, and any port that feeds every frame through `pinch_changed`) keeps drawing it, and a host that freezes it (iOS) keeps it frozen. `reclamp_pan` remains for a host that does not know the previous geometry: it re-resolves and re-captures, but cannot rescale for density.
- **Provisional extent (#5736).** Until a photo's real pixel size is known (a cloud RAW still downloading), the host gives the model a provisional extent: the seed thumbnail's aspect at a nominal size. When the real size lands, `image_extent_resolved(provisional, real)` keeps the photo's rect on screen exactly, so only the pixels change. Fit and fill re-resolve; 100% or a free scale becomes the scale that keeps the displayed size; a live pinch or drag continues from the frame on screen, and its release is measured from there. A host animation running at that moment carries into the new extent's scale (Apple: `nativeImageSizeChanged()` returns the factor, and `CanvasSettleAnimation.rescaled(by:to:)` applies it). Without a provisional extent, the zoom was measured against a stand-in fit of 1, so the first real extent opens at fit (a live pinch continues from fit) instead of committing the stand-in scale as a real one. On Apple the host passes it with `CanvasZoomController.setProvisionalImageSize(_:)`; the provisional extent lays out the canvas only and is never pushed to the session as a source region. The editor feeds it the seed thumbnail's aspect (#5755).
- **Canvas placeholder (#5758).** While the photo's first frame is pending, the GPU canvas draws the seed itself: the grid thumbnail, then the server or cached display preview, presented into the same surface, at the same layer frame and through the same present pass the render uses. Each swap, including the first render, changes only the pixels, so the on-screen rect never moves. The core owns the format and colour handling: `placeholder_surface_dims` sizes the surface by the fit rule the render's fast pass uses, and `encode_placeholder` re-encodes the 8-bit still (sRGB or Display P3) into the canvas's target primaries as the display-encoded f32 buffer the present shader already reads, so there is no new WGSL. One ordering rule keeps it safe: once the live chain's present is issued for a layer no placeholder may present into it, and an in-flight placeholder is cancelled (or, if it already holds the GPU lock, presents first). The layer scales the drawable to the photo's frame, so a still whose aspect differs from that frame by more than 1% is not drawn rather than stretched. On Apple this is `maple_gpu_present_placeholder`, driven by `GpuLiveDriver.showPlaceholder`; the chain's first successful present frees the still's GPU buffer. With the GPU canvas off (`MAPLE_GPU_LIVE=0`) or after a GPU present failure there is no placeholder, and the editor shows its empty-state frame until the CPU render lands.
- **Preview and the editor (#5764).** Opening the editor from Preview, and closing it back, hands over the canvas as shown: the zoom with the geometry it was resolved in, and the still on screen (`CanvasZoomHandoff`, left on the photo's `EditSession` and taken once). The receiving canvas lays the photo out in that geometry until it measures its own; its own viewport and insets then carry the zoom on by the geometry rule above, so a zoomed photo keeps its rect and a photo at fit re-fits the new visible area. Preview draws from that handed geometry at once. The editor fits the photo where Preview does on every device (#6755), so a photo at fit keeps its rect across Edit and Back. A provisional extent the session has since resolved keeps its rect too. The editor seeds its canvas placeholder with the handed still, so it presents without a fetch; Preview shows the editor's still until its own loads land. The handoff is a value, not a shared controller: on iPad and Mac the two surfaces replace each other.
- **iOS frozen frame.** The iOS host captures the pinch through `pinch_changed` and releases through it, but draws the finger frames itself over the frozen committed frame. It records their input with `pinch_tracked` before any other transition, so the other transitions know the frame on screen, and a command during the pinch first commits the live frame and then applies to it, as on a host that draws the committed frame.
- **Lost gesture ends (#5739).** A host calls `drag_began` when a new drag gesture starts: it commits what the previous drag left on screen, so a drag whose release never arrived cannot make the next one jump back. For a gesture the platform cancelled, `pinch_cancelled` ends a pinch at its last input and settles it as a release would (a drag still live continues from the result), and `drag_cancelled` commits a drag where it is without touching a live pinch. A zoom command during a live drag is not animated: the next drag frame would hold, and so undo, the animation. On Apple, the canvas drag tracks its own lifetime with `@GestureState`, because SwiftUI never calls `onEnded` for a cancelled drag.

## What actually renders, by zoom level

Both platforms run a **two-phase** scheduler: a fast pass at viewport resolution on every tick, then a debounced refine pass at higher resolution. The debounce is 150 ms on both (`RenderActor.refineDebounceMilliseconds`, `TwoPhaseRenderScheduler.REFINE_DEBOUNCE_MS`).

Render targets (`raw_core::canvas::CanvasMath`, read through `CanvasMath` on Apple; `image-canvas.draw2d.ts` on Web) are computed identically:

- **Fast target** = the viewport in real pixels (CSS size × `devicePixelRatio` on Web).
- **Refine target** = `native × min(pixelScale, 1.0)`, floored at the fast target so refine is never worse than fast, and capped. Upscaling past native adds no detail, so `pixelScale` is clamped to 1.0 in that product.

At fit, the refine target equals the fast target by construction, so refine is skipped and the image renders exactly once, at viewport size. Below fit `native × pixelScale` is smaller than the viewport, so the floor holds refine at the same fit-cost target and it is skipped too. At fill the product is the on-screen frame: one rendered pixel per screen pixel, larger than the viewport only along the axis that overflows it. The Apple cap is `min(2 × viewport long edge, 16384)`: the `16384` is `CanvasMath.metalMaxTextureEdge`, Metal's per-platform texture edge ceiling, and the `2×` headroom exists because an uncapped `native × pixelScale` approached the full sensor at high zoom — a roughly 1.4 GB f32 buffer that, alongside the concurrent auto-profile develop, got the app jetsam-killed on iOS with a 100 MP RAW.

Apple's refine dispatcher is `refineBody` in `src/apple/Packages/MapleCore/Sources/MapleRender/EditSession+RenderScheduling.swift`, and it picks a path in this order:

1. **A crop is applied** (crop tool disarmed, non-identity crop) → skip every fast path and re-render the whole frame through `decodeAndRender(.refine)`. The viewport rect is in cropped-image coordinates while the patch path works on full-frame geometry, so only the whole-frame render is crop-aware.
2. **Native detail** — RAW asset, a real file URL, and `pixelScale >= 1.0` with a non-empty visible rect → develop the visible patch (below). This is the production 100% path.
3. **Short-circuit** — refine target no bigger than the last fast target → just persist the current preview to cache.
4. **Fallback** — bounded whole-image refine at `refinedTargetSize`.

Native detail returns `false` when the Rust tile entry rejects the model, which drops through to step 4.

## The native-detail patch (Apple, live)

`src/apple/Packages/MapleCore/Sources/MapleRender/NativeDetailRenderer.swift` and `EditSession+NativeDetail.swift`. At 100% and above, one stripped-model RAW handle is opened, only the visible source rectangle is developed, and the resulting scene-linear pixels go through the normal Apple display chain. No full-sensor RGBAf buffer is ever created.

Three nested rectangles, all computed by `NativeDetailLOD`:

| Rect         | What it is                                          | Size                                                                                 |
| ------------ | --------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `detailRect` | the viewport, rounded outward, clamped to the image | visible region                                                                       |
| `patchRect`  | what is developed **and published**                 | `detailRect` grown by 25% of its longer dimension, capped at 512 px total            |
| `decodeRect` | what is asked of Rust                               | `patchRect` + the chain's reach per edge (at least 96 px), clamped to 16384 per edge |

The two margins do different jobs. The halo is unpublished context so the per-tick chain's spatial stages see neighbouring pixels; it is never displayed. It is the chain's own reach for the current model (`maple_scene_linear_chain_window_reach_px`, the same per-stage sum the Rust tile pad uses for those stages), floored at `filterHalo = 96`. The highlights/shadows mask blur scales with the frame, so on a 12288-px frame one of those sliders needs 276 px and both need 552 (#5169). `panMargin` grows the _published_ patch so an ordinary small pan's new viewport still lands inside what is already on screen — `updateTileVisibleRegion` and `refineNativeDetail` both check containment first and return immediately, avoiding a fresh 150 ms-debounced develop and avoiding a visible drop back to the blurry base preview mid-pan. On a square viewport, unclamped, the 25% margin raises developed area by about 1.56×.

The published patch is drawn by `NativeDetailOverlay` (`src/apple/Packages/MapleEditorUI/Sources/MapleCanvasUI/NativeDetailOverlay.swift`), which positions itself proportionally in _source_ coordinates against the image size, inside the same pan/zoom-transformed canvas frame as the base preview. That is why a pan inside the patch needs no re-render at all: the overlay tracks the transform on its own.

Three correctness details that the code is emphatic about:

- **f32, not fp16.** The renderer calls the f32 tile entry so the zoomed-in patch carries the same working precision as the whole-image scene-linear path. fp16 in the tile only could bias shadows or band the AgX shoulder specifically in the zoomed view.
- **A capture tile (#5377).** `maple_render_handle_capture_tile_f32` returns the patch's capture result in the fixed as-shot basis: no white balance, camera profile, Oklab recovery or exposure gain. The windowed chain renders it with the whole-image capture decode's creative stage, so the patch carries the same exposure gain — a tile's own histogram is not representative of the scene and is never measured — and matches the fit view at every white balance, with no anchor to thread through the tile.

The patch goes through the **windowed** chain (`processSceneLinearWindow` → `maple_apply_chain_and_encode_display_target_window_f32`), not the whole-buffer `processSceneLinear`. The window carries the patch's origin in the full frame and the frame's size, so the S/H mask is sized from the full frame and masks, vignette and grain are evaluated in full-frame coordinates; the mask stack is therefore passed unmapped. Before #5169 the whole-buffer chain sized the S/H mask from the patch and measured dehaze from the patch alone (up to ΔE2000 9–10 against the full frame). Dehaze (global or per-mask) recovers with the haze maps of the canvas buffer the patch overlays (#3287, #5215). While the GPU-live canvas is on glass, that is the buffer its session was uploaded with: `presentViaGpuLive` records the prescale target of each upload once `open` lands (`GpuLiveDriver.recordUploadedPrescale`), and `canvasHazeSource` rebuilds the same prescale of the snapshot's decoded base when the session still holds that decode, uncropped, at those dims — tone curves, clarity and texture do not commute with the prescale, so a map measured from the full-resolution base parts from the one the canvas recovers with. Otherwise the patch measures from the decoded base itself. `maple_scene_linear_chain_haze_map_f32` runs the per-tick chain up to dehaze on that buffer, returning an opaque `MapleHazeMap` the windowed entry samples at the patch's place in the frame (the map is resolution-independent, so a canvas-resolution map serves a native-resolution patch), and `NativeDetailHazeCache` keeps the handle per decoded frame, prescale target and haze key (see [caching](caching.md)), so a pan or a dehaze-slider move at 100% neither renders a frame copy nor reaches the Rust memo's whole-buffer digest. While the snapshot is a seeded preview or a decode for another model, the patch is refused and the bounded whole-image refine renders dehaze until the real decode lands. Perspective has no patch form, so `refineNativeDetail` returns false and the bounded whole-image refine renders it, as on every other platform.

Film look is baked here too (`FilmLookCube.apply`), after the display chain and before the crop to the local rect, because the chain's output is already in the gamma-encoded domain the `.mlut` lattice is baked in.

## The Rust tile entry points

Geometry is grouped in `raw_core::pipeline::TileRect { src_x, src_y, src_w, src_h, out_w, out_h }`. Source coordinates are **display-oriented** — the caller's canvas coordinates — and the core translates them to sensor space, develops, then rotates the result back so the returned tile lines up with what was asked for.

Core implementation: `src/raw-pipeline/raw-core/src/pipeline/tile/` (`mod.rs` geometry and guards, `region.rs` pad/clamp/trim helpers, `develop.rs` the stripped-down develop chain). The public entries differ only in output precision and in which optional anchors they accept:

| Function                                         | Output    | Anchors                   |
| ------------------------------------------------ | --------- | ------------------------- |
| `render_scene_linear_tile_from_raw_with_quality` | fp16 RGBA | none                      |
| `…_with_wb_anchor`                               | fp16 RGBA | WB delta anchor           |
| `…_f32` / `…_with_wb_anchor_f32`                 | f32 RGBA  | WB delta anchor           |
| `…_with_wb_anchor_and_ae_gain_f32`               | f32 RGBA  | WB delta anchor + AE gain |
| `render_capture_tile_cancellable_f32`            | f32 RGBA  | none (capture basis)      |

All of them funnel into one private `develop_tile_oriented_f32`, so the guard set and the geometry are single-sourced and only the final pack differs.

C-FFI wrappers live in two files. `src/raw-pipeline/raw-ffi/src/scene_linear/tile.rs` holds the path- and bytes-based entries (`maple_render_file_scene_linear_tile`, `maple_render_bytes_scene_linear_tile`), which decode the RAW on every call. `src/raw-pipeline/raw-ffi/src/handle.rs` holds the handle-based entries (`maple_render_handle_scene_linear_tile`, `…_f32`, `…_ae_f32`), which reuse an already-decoded mosaic — that is what makes interactive zoom viable, since rawler-decoding a 100 MP RAW per tile costs seconds.

FFI return codes beyond the shared render errors:

| Code | Meaning                                                                           |
| ---- | --------------------------------------------------------------------------------- |
| `9`  | bad tile geometry (a zero dimension; also a non-finite or non-positive `ae_gain`) |
| `10` | model not tile-compatible — fall back to the whole-image render                   |
| `11` | `out_w > src_w` or `out_h > src_h`; the tile path is downscale-only               |
| `12` | output aspect does not match source aspect                                        |

The aspect guard exists because the trim-then-downsample step drives a single long-edge scale, so a mismatched request would be silently fitted to a square. It refuses loudly instead.

### The overlap pad, and what still doesn't fit

The pad is computed per render (`tile/overlap.rs`): the sum of the stencil reaches of every spatial stage the model engages, on a `TILE_OVERLAP_PX = 48` floor. Stages cascade — each reads the previous one's output — so their reaches add. Each reach is the stage's own number, exported from the stage module so the table cannot drift from the kernel: clarity 40 (`CLARITY_GUIDED_REACH_PX`, a guided filter at radius 20 box-blurs a buffer that was itself box-blurred at radius 20), texture 4 (`TEXTURE_GUIDED_REACH_PX`), sharpen `⌈3σ⌉ + 1` at the clamped sigma (`sharpen::stencil_reach_px`, 10 px at σ = 3), luma NLM 4 (`LUMA_REACH_PX`), chroma NR 13 (`HALF_RES_CHROMA_REACH_PX`: chroma NLM runs on a 2×2 block grid anchored to frame coordinates, so the tile passes its trimmed buffer's frame origin and the reach is the half-res stencil in native pixels plus one block of bilinear support, #6018, plus one pixel for the despeckle clamp, which limits each pixel's fine chroma detail by its eight neighbours' detail), capture sharpening `iterations × 2 × ⌈3σ⌉` (`capture_sharpening::stencil_reach_px`, 96 px at the σ = 8 clamp), and the highlights/shadows detail mask one radius per engaged slider at σ = 15 px · longEdge/2000 (`sh_mask_reach_px`), anchored to the full frame's long edge at the tile's develop resolution (`apply_with_mask_anchor`) so a tile and the whole-image render compute the same radius. The per-mask spatial controls (#3407) add their own reaches on the same rule: every layer's engaged controls cascade on that layer's scratch buffer and the layers cascade on each other, so `local_spatial_reach_px` sums texture 4, clarity 40, sharpness `⌈3σ⌉ + 1` at the fixed local radius of 1 (4 px), luma NLM 4 and defringe 1 across the whole stack. Dehaze, global or per mask, adds nothing: given the frame's haze map it is a point operation (#3287). The fixed stencils that run before scene-linear space — demosaic 2, hot-pixel 2, chroma prefilter 4 — are a constant 8. A `Preview` develop measures every reach in developed pixels and doubles it back to mosaic pixels. A slider at zero contributes nothing; the floor keeps every existing render on at least the pad it had. A compile-time `const` assertion still ties the floor to `clarity::CLARITY_GUIDED_REACH_PX`.

Guided highlight recovery (#4378) adds 47 developed pixels (`3 × 16 − 1`) to the cascade so each requested pixel can gather complete neighbouring cells. Its 16-pixel cells and four-pixel regional sampling grid stay anchored to the full sensor; cropping a tile must not reset either phase. Padded crops also preserve the demosaic grid. The scene prior uses ActiveArea-relative, row-major eight-pixel sampling and the same even decimation of every eligible sample down to at most 4096, always at Preview (half-res) density whatever the tile's demosaic quality (#5049): the median of at most 4096 samples does not need a native-density demosaic of the whole frame, which made the first zoom tile on a 100 MP frame pay roughly one to nine extra seconds. A full-frame Bayer render at native density takes that same Preview-density prior, so a tile and the full frame still agree; a Preview render already samples it from its own buffer. The prior is sampled lazily, only when a tile actually defers a pixel to the scene tier (a clipped interior wider than the regional gather), so tiles without one never touch the rest of the frame. Sampling visits full-width half-res strips of 160 rows with 12 rows of prefix support each side, keeps only the eligible stride-8 samples (at most 1/64 of the region), computes the shared per-channel median, and releases the strip buffers; it retains no full-frame RGB copy, and a retained context samples once for all later pans. An owned immutable source and its prefix/quality identity keep this evidence valid across pans. Native detail prepares evidence (cell phase, the retained source and the lazily sampled prior) for its actual native `Auto` tiles separately from a sized Preview base. A full frame with auto lateral CA on keeps sampling its own buffer; tiles reject that model. Recovery runs before a supported lens warp, and the warp displacement reach adds to the recovery support.

Point ops whose field spans the frame do not need overlap; they need to know where the tile sits. `region::TileWindow` carries the padded crop's origin in the DefaultCrop'd frame (signed — a crop can start before the frame) and the frame's extent at the develop resolution, and `vignette::apply_windowed` / `local_adjustments::apply_windowed` reproduce the whole-frame ellipse and the frame-normalised mask coordinates exactly. The whole-frame entries (`apply`) are the `origin = (0, 0)` case of the same function.

The pad is why a tile render is fast rather than a full develop: the core linearizes **only** the padded crop. On a ~12288×8192 sensor a 512 px tile plus the floor pad is roughly 582×582 px — around 10 ms rather than the ~480 ms a full-sensor linearize costs, which is what turns a 23-tile view from ~10 minutes into ~10 seconds. The stages that scale with the frame widen that at deep zoom — a single highlights or shadows slider on that sensor at 100% pads 276 px per edge, both 552 — which is still a fraction of the whole-image fallback. Dehaze is the stage that takes the proxy-plane form of the stage-class plan (#3287): its haze map is measured once over the whole frame on the fixed 2048-texel proxy grid — from the same Preview-density develop sized to that grid that a native-resolution export measures it from, so tile and export agree bit for bit — and each tile samples it at its window. `DetailContext` measures the map once per edit with its base render and carries it to the next context while only the dehaze amount changes; a bare tile entry with dehaze engaged measures it on that call. The S/H mask and clarity keep exact overlap (#5185).

The following model conditions are rejected at the entry (`tile/guards.rs`) with an `Err`, which the FFI maps to code `10` and the Apple caller turns into a whole-image fallback:

| Rejected when                   | Why                                                                                                                                                                                                                                       |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `deep_denoise != 0`             | BM3D's reference-patch grid is frame-anchored; per-tile grids would seam                                                                                                                                                                  |
| unsupported `OpcodeList3`       | Only a single radial `WarpRectilinear` with identical finite per-plane coefficients and no tangential distortion is supported. GainMap, unknown or multiple opcodes, and differing lateral-CA planes fall back to the whole-image render. |
| automatic lateral CA is enabled | Its estimator requires the full sensor; a tile cannot substitute its local estimate.                                                                                                                                                      |

Two format conditions are rejected the same way: LinearRaw DNGs and Fuji X-Trans RAFs both go to the whole-image entry.

Each predicate deliberately mirrors the corresponding stage's own engage condition, so a model the full chain would skip the stage for is never needlessly pushed off the fast path.

### Chain order inside a tile

`develop.rs` runs the full develop chain minus the rejected stages, stage-traced with `tile_`-prefixed names: linearize region → hot-pixel → demosaic → baseline exposure → WB pre-gain → highlight recovery → supported windowed lens warp → DCP profile resolve and apply → highlight recovery in Oklab → profile gain-table map → chroma prefilter → capture sharpening → auto-exposure (threaded gain only) → white balance (delta or absolute) → scene tone controls → tone curves → vibrance → saturation → HSL → clarity → texture → dehaze (frame haze map) → defringe → local adjustments (windowed) → vignette (windowed) → sharpen → luminance NR → colour NR. Then the pad is trimmed, the result is downsampled to the requested output size, NaN/Inf is scrubbed, and EXIF orientation is applied.

For `RenderQuality::Preview` the demosaic is a half-res quad, so the trim coordinates halve too; `Full` and `Amaze` preserve dimensions.

## Caches

| Cache                         | Where                                   | Keyed on                                    | Scope                                                |
| ----------------------------- | --------------------------------------- | ------------------------------------------- | ---------------------------------------------------- |
| `RawImageCache`               | `MapleRender/Cache/RawImageCache.swift` | `(URL, mtime)`                              | single entry, process-wide `.shared`, in-memory only |
| `NativeDetailRenderer` handle | `NativeDetailRenderer.swift`            | `(URL, source mtime, stripped baked model)` | one handle per session                               |

`RawImageCache` holds the opaque `MapleRawHandle` from the rawler decode. It cannot be persisted to disk — the handle is a pointer to a heap-allocated decode result. Its most important property is the `pendingDecodes` map: without it, N concurrent tile requests each start their own decode, which on iPad meant 20 visible tiles triggering 20 parallel decodes of a 100 MP RAW at 7–22 s each under memory contention. Second-through-Nth callers now await the first caller's task.

`NativeDetailRenderer`'s handle key uses only decode-baked fields, so ordinary slider changes reuse the decoded mosaic and only baked-field edits (highlight recovery, for instance) reopen it. On reopen the old handle is released _before_ the new one opens, so the two decoded mosaics (30–300 MB each) never coexist.

## The retired grid compositor (`TileManager`, #3288)

Before native detail, the 100% path was `TileManager` (`MapleCore/Cache/TileManager.swift`, since deleted): a 512²-tile grid compositor gated behind `EditSession.deepZoomEnabled`, which defaulted to `false` and was never flipped in the shipping app. It published scene-linear tiles directly and ran each filter chain independently per tile, so local-context stages saw different context at tile boundaries — faint seams or per-tile colour shifts. Native detail superseded it entirely, developing one patch instead of a grid, so the compositor, its `TileKey`/`viewTransformVersion` machinery, the flag, and their tests were retired.

Kept here in case the grid is ever revived for pan-while-zoomed incremental refine: tiles were 512² in oriented full-image source pixels; zoom was quantized to buckets `{1, 2, 4, 8}` clamped at 8×. `update(asset:viewportSourceRect:zoom:totalSourceSize:)` returned immediately with a composite of cached tiles anchored to the full canvas extent and fired one background `Task` per missing tile (deduplicated by an in-flight map); callers subscribed to `events()`, an `AsyncStream<TileKey>` yielding once per insert, and `EditSession` rescheduled a refine per insert so the composite progressively filled in. Missing regions were covered by `compositeWithPreviewUnderlay`, which placed the composite over an upscaled copy of the existing preview. Two subtleties: the composite was anchored to a `CIImage(color: .clear)` cropped to the canvas rect (using `CIImage.empty()` left the extent as the placed-tiles bounding box, which SwiftUI's `aspectRatio(.fit)` then stretched into the frame like a wrong zoom), and tiles were placed with an explicit Y-flip (`height - (tileY+1) × tileSize`) because grid rows run top-down while CoreImage's Y runs up.

## Web

Web uses the same zoom model as Apple. Gestures need an answer inside the pointer or wheel event, so the model cannot ride the render worker's message queue, which is busy for a whole develop; it runs on the main thread instead, as its own WebAssembly module. `src/raw-pipeline/raw-wasm-canvas` compiles raw-core's `canvas` source directly (the module has no other dependencies) behind scalar `canvas_zoom_*` exports. `raw-wasm/build.sh` builds it next to the pipeline bundle into `pkg/canvas/`, without the pipeline's threading: about 60 KB, with an ordinary unshared memory, so it loads in one small fetch and costs nothing like a second instance of the 15 MB pipeline bundle and its shared 4 GiB memory reservation. Until it has loaded (a few milliseconds after the canvas mounts), gestures do nothing except ⌘/Ctrl+0 / 1, which set fit or a centred 100% directly; a failed load is retried on the next gesture.

Each call carries scalars only: the host writes its viewport, image size, display scale and zoom state into a fixed scratch block in the module's memory (laid out by the `CanvasSlot` enum), makes one call, and reads the next state back, so nothing is allocated on either side. A gesture frame is one transition call; the zoom label, and the badge's next stop and the editing-routing flag when the zoom changes, each add one query call, so a frame costs a handful of calls of well under a microsecond each. A scrub drag or tool-nudge wheel at fit or below reads the memoised routing flag and never reaches the module, and slider ticks never call it.

Only pointer motion moves the photo; anything else continues from what is on screen (#5746). The model and the 2D draw size the photo by one extent and one fit rule: the display-oriented native size, cropped by an applied crop (the crop tool renders the full frame), with the asset's stored size standing in until the decode publishes the native one, and the model's fit, which scales a small image up to the viewport. A stored size whose shape is a quarter turn from the painted bitmap is read as unoriented and turned. The painted bitmap is only the pixels stretched into that extent, so a fast or refine landing never resizes the photo; its own size is used only before any size is known, and while its shape still disagrees with the extent (a crop change whose render has not landed) only that shape is kept, at the extent's long edge. The crop, mask and retouch overlays' fit footprint uses the same fit rule (they still size by the asset's stored size).

The zoom host carries the zoom across every geometry change through `canvas_zoom_geometry_changed` and `canvas_zoom_image_extent_resolved` (#5736, #5740): a resize, a crop, the window moving to a display of another density (a media-query watcher re-reads `devicePixelRatio` on each change) and the photo's real size landing over the stored one. The gesture controller remembers the geometry the zoom was last resolved against and passes it to the module, so the image point at the viewport centre stays there instead of the photo resizing or shifting under still fingers.

The canvas holds at fit with zero pan while a crop, mask, heal or guided-geometry session is active (#5743), because those web overlays are drawn at the fit footprint and their handles must stay on the photo. `ImageCanvasService.holdsAtFit` is the one gate: each overlay registers through `setFitFootprintOverlay`, and the gesture controller (pinch, drag, ctrl/⌘-wheel, double-click, badge, ⌘0 / ⌘1 / ⌘= / ⌘-, Z) and the 100% control consult it. Entering a session snaps to fit and ends any pinch or drag in flight; a held zoom chord is still swallowed so the browser does not page-zoom mid-edit, a plain wheel still nudges the armed tool, Fit, the viewport reclamp and other programmatic fits still run, and the other zoom controls are dimmed. The canvas stays at fit when the session ends. Apple holds only for crop, because its mask overlay follows the zoom; dropping a web overlay from `FitFootprintOverlay` once it does the same is the whole change.

Each layer that starts a gesture owns its pointer stream to the end (#5745). The canvas wrap captures every pointer it tracks, except a press an overlay already took (a crop, mask or retouch handle calls `preventDefault` as it captures) and interactive or `[data-owns-pointer]` descendants. The editor shell's scrub never captures: it follows its one primary pointer through window listeners, and a second pointer landing mid-scrub puts the value back and hands the gesture to the pinch. The scrub claims its pointer on the canvas service at pointer-down and releases it when the scrub ends, so a zoom change mid-scrub (a key, the badge, the wheel) never makes that pointer pan the photo. A pointer whose capture is lost without a release (`lostpointercapture`), or that is still tracked when a new primary contact begins, ends the drag or pinch it was part of.

The CPU fallback keeps a sized whole-image base and, at `pixelScale >= 1`, develops one visible source patch through the retained `NativeDetailSession` WASM handle (#1107):

- `image-canvas.zoom-gestures.ts` — gesture recognition: pinch, drag, wheel, double-click, badge and keyboard events become model transitions.
- `image-canvas.zoom-wasm.ts` — loads `pkg/canvas/raw_wasm_canvas.js` on the main thread and holds one canvas's zoom state (`CanvasZoomEngine`).
- `image-canvas.service.ts` — the `pixelScale` / `pan` signals and the Fit / 100% buttons.
- `image-canvas.two-phase.ts` — the fast/refine scheduler. Fast renders coalesce latest-wins: at most one render in the worker and one tick waiting behind it, with superseded results dropped by generation counter, because a WASM render cannot be interrupted mid-flight (so "cancel" means "discard the result").
- `image-canvas.draw2d.ts` — the target formulas and the 2D paint path.
- `image-canvas.native-detail.ts` — the single patch, source-rect containment, and stale-result guards. Its published rectangle has the same 25% pan margin (512 px total cap) as the Apple patch; raw-core adds the exact filter overlap internally.

On the GPU live path the persistent session holds resident buffers, so a tick is uniforms plus dispatch and the refine pass is skipped entirely (`gpuActive`).

The handle retains the decoded mosaic across pans. On the first patch for a completed CPU base, it repeats that bounded reference render at the base's actual quality and cap, retaining its AE gain and exact Auto curve/residual pair. Every subsequent patch reuses those anchors and the base's resolved film LUT; no patch-local histogram is used to fit exposure or Auto. Grain and quantization noise use full-source coordinates. The reference render is an initial cost, not a per-pan full-image develop.

Patch coordinates are display-oriented and relative to DNG DefaultCrop, matching the zoom service's native dimensions. The binding translates them to the shared tile core's oriented full-sensor coordinates, then runs the common display tail. The overlay uses the base canvas's pan/zoom transform, with the sized image always beneath it.

The patch's padded develop is capped at 8,388,608 pixels. This is a working-pixel limit, not a byte limit: the retained RAW, source bytes, reference render, and multiple intermediate RGB buffers also consume memory. After the large-radius stages finish, the core trims their consumed overlap before the sharpening/noise-reduction tail, retaining the exact remaining stencil reach. The reference render also obeys the existing WASM CPU develop cap for sensors above 32 MP. A new base decode, asset change, or canvas destruction releases the retained handle before another mosaic opens. Refine work has one in-flight request and one latest waiting view; synchronous WASM work finishes, but a superseded result is discarded.

GPU live rendering continues to skip CPU refinement. Non-RAW images, applied crops, the active crop tool, before/after comparison, X-Trans, LinearRaw, BM3D, OpcodeList3, and patches exceeding the memory cap use the existing sized-render fallback. Dehaze tiles from the haze map the retained `DetailContext` measured with its reference render (#3287). The native-detail path does not enable the old grid compositor. See [web](web.md) for the render worker and WASM/WebGPU details.

## Tools and tests

The Web native-detail browser check uses real production WASM and canvas pixels,
with WebGPU disabled to select the CPU fallback. Generate a small Bayer fixture,
build/sync WASM and the Hosted production app, then serve it with the existing
COOP/COEP server:

```bash
cd src/raw-pipeline
cargo run --release -p raw-core --features test-support --example gen-synthetic-dng -- \
  --width 2048 --height 1366 --out /tmp/native-detail-ui.dng
cd ../web
DIST="$PWD/dist/maple-syrup/browser" PORT=4417 bun scripts/serve-dist-coep.mjs
# In another terminal, from src/web:
node scripts/check-native-detail-browser.mjs http://127.0.0.1:4417 /tmp/native-detail-ui.dng
```

It checks actual 1:1 patch placement, a new pan rectangle without retransferring
the RAW, immediate base painting before async refinement, retained-handle close,
and an actual old worker result arriving after a photo switch without painting
on the new photo. The output reports base-paint and refinement times separately.

For a repeatable native stage profile, generate the default 12288×8192 fixture
with the same generator (omit `--width`/`--height`), then run:

```bash
MAPLE_PROFILE=1 RAYON_NUM_THREADS=8 cargo run --release -p raw-core \
  --example native-detail-profile -- /tmp/native-detail-100mp.dng
```

### Synthetic Web qualification, 2026-09-06

Windows, Chrome 152, eight real Rayon workers, canonical release WASM, generated
12288×8192 Bayer DNG without embedded JPEG or OpcodeList3. Model: exposure +0.4,
contrast +15, highlights −20, shadows +20, clarity +10, texture +5, remaining
defaults. The reference cap was 1600 px; native patches were 1600×1040, panned
400 source pixels each time.

| Actual WASM session operation                    | Measured time        |
| ------------------------------------------------ | -------------------- |
| Cold retained-handle open (bytes already loaded) | 1.55 s               |
| First patch, including reference anchors         | 16.34 s              |
| Three subsequent pans                            | 7.57 / 7.36 / 8.13 s |
| Reject oversized 3000×3000 patch                 | 1.38 ms              |
| Reopen after disposal                            | 0.41 s               |

All overlapping patch pixels were identical (maximum 0 code values). The
production Chromium heap guard reserved 3712 MiB before thread startup; the
WASM heap stayed at 3,892,772,864 bytes throughout the run and a second
open/render/dispose cycle, with freed handles and zero heap growth. That is
reserved heap capacity, not a measurement of live allocations or browser RSS.

This generated image exercises memory, geometry, and filter overlap. It cannot
qualify real-camera color or an embedded-JPEG Auto fit. Background native
refinement remains seconds long on this machine; these measurements do not
establish the 16 ms slider target or real-camera reference-scene performance.

The separate 2048×1366 production UI check measured 1.30 ms from the captured
browser wheel event to the base canvas draw, followed by native refinement at
3.56 s. This excludes automation-driver overhead; it does not measure the
display compositor's presentation time or a slider render.

Render one tile to a viewable PNG, without any UI, to sanity-check the tile math:

```bash
cd src/raw-pipeline
cargo run --release --bin maple-cli -- tile <RAW> \
  --src-x 2048 --src-y 1024 --src-w 512 --src-h 512 \
  --out-w 512 --out-h 512 --out /tmp/tile.png \
  --quality full            # preview | full | amaze
```

`--params <XMP>` applies a sidecar. The output is run through the CPU view tail (AgX, Rec.2020→sRGB) so it opens directly in Preview.app. This is a sanity check, not a gate.

The gates that do run in CI:

```bash
cd src/raw-pipeline
cargo test -p raw-core --lib                     # includes the tile geometry + guard tests
cargo test -p raw-core --lib canvas              # zoom, mapping, tiles, scheduling, crop (#5714)
cargo test -p raw-core --features test-support   # adds the live-vs-tile parity sweep
cargo test -p raw-core --features test-support --lib pipeline::render::detail
```

The parity sweep (`pipeline/tile/tests_live_parity.rs`, plus `tests_live_parity_gaps.rs`) is the important one. It renders the same fixture and `AdjustmentModel` through both the live/refine chain and the tile develop and diffs them, which is precisely the comparison that was missing when a white-balance mismatch shipped as a visible horizontal band where refined tiles met the live canvas. The two paths express the same edit through different algebras — the live chain applies a Rec.2020 delta on top of an already-developed buffer, while the tile chain applies white balance in camera space before the DCP and retargets the profile — so the sweep is what proves they agree, and the gaps file pins the identity case (parked at the decode anchor, both must reproduce the decode buffer itself). `tests_full_parity.rs` is the other half: the tile against the whole-image develop, which is the oracle for the stages the live chain cannot exercise — vignette and local adjustments (bit-exact, given the window), global and per-mask dehaze (bit-exact, from the frame's haze map, #3287), capture sharpening, and a case with every spatial slider engaged (within a float-ordering ceiling). It is fixture-free by construction, built on a synthesised Bayer chart, so it runs on every CI machine. Fixture-gated tile-vs-full comparisons live in `tests_render_anchors.rs`.

Apple-side coverage is in `src/apple/Packages/MapleCore/Tests/MapleCoreTests/`: `NativeDetailLODTests` (the three-rect geometry), `NativeDetailAEGainTests` (that `aeGain: 1.0` through the new FFI binding is bit-identical to the old entry, and that a raised gain actually brightens), `NativeDetailExitForcesFreshRenderTests`, and `DeepZoomTileRenderingTests` (tile FFI, `RawImageCache`, visible-region math and wiring).

See [pipeline](pipeline.md) for the develop chain the tile path is a subset of, [caching](caching.md) for the rest of the cache hierarchy, and [testing](testing.md) for the full gate list.

## Android canvas (#5714)

Android's Preview and Editor canvases follow the same zoom rules as Apple's editor. Zoom runs from half of fit to 800%, raised to fit or fill when that is larger. A live pinch follows the fingers with no detent; its release rests where it was let go (centred below fit, springing back from a stretch past half of fit) and settles on fit or fill when it ends within 4% of either, easing there along the core's spring (`CanvasZoomSettle`, #6773; a press pauses it, a pinch takes over from the frame on screen, anything else lets it finish), and the badge in the bottom corner cycles fit → fill → 100%, skipping a stop that coincides with an earlier one; its accessibility label names the stop a tap moves to. Double-tap toggles fit and 100% anchored at the tap, in both Preview and Edit. A drag pans only while the photo overflows the viewport. A viewport change (rotation, split screen, a fold opening or a posture change) keeps the zoom: 100% and a free scale stay as they are (a free scale rises to the new floor if it is below it), fill re-resolves, and the image point at the viewport centre stays at the centre as far as the pan limit allows (#5748). A pinch still in progress is carried the same way but not pulled into the resting range: below fit and off-centre too it stays where it is, held only to the pinch's floor and cap, until its release settles; a drag in progress continues without a jump. The zoom is saved with the activity, so a rotation that recreates it continues from what was on screen, and it belongs to the photo, mode and crop tool rather than to one canvas instance, so a fold posture that places the canvas elsewhere keeps it; opening another photo, switching Preview and Edit or entering the crop tool returns to fit. A crop or straighten changed while zoomed (by undo, redo or a reset) keeps the zoom too: 100% stays 1:1, a free scale keeps the photo's pixels the same size on screen, and fill re-resolves for the new extent. For a crop, the source pixel at the viewport centre stays there; a straighten keeps the scale and pan while the photo turns about the centre of its uncropped frame, so the centred pixel moves with that rotation. Until the original's dimensions are known the canvas zooms against a placeholder size and the badge only returns to fit; when the dimensions land, a free zoom keeps its size on screen, 100% stays 1:1, fill re-resolves, the point under the last gesture stays put as far as the pan limit allows, and a pinch or drag in progress continues without a jump.

The rules run in Rust. `src/android/native/src/canvas_zoom.rs` exposes the shared `CanvasZoomModel` as two C functions, one for transitions and one for queries, and `bridge.cpp` wraps them as `NativeBridge.canvasZoom` / `canvasZoomQuery`. `CanvasZoomState` keeps the model (including the live gesture's latest pinch magnification and drag translation, which the model re-captures from) and the previous call's viewport and image size as a 26-slot `DoubleArray` that crosses JNI as a stack copy, so the crossing itself allocates nothing, and it mirrors the scale and pan into Compose state. Units are Compose pixels with a display scale of 1. Gesture recognition stays in Kotlin (`detectCanvasZoomPanAndSwipe`): `PinchTracker` takes the pinch magnification from only the fingers held down across each event and the focal point from the true centroid of the fingers pressed now, the loop sums per-event pan into the drag translation, and it keeps the 300 ms post-pinch pan cooldown, during which drag movement only moves the model's baseline.

One rule governs every discontinuity that is not finger motion: a change of viewport or image size (rotation, a fold opening, the original's dimensions replacing a placeholder) and a change in which fingers take part in a pinch each re-capture the live gesture through the shared model's continuity rules (`canvas_zoom_live.rs` picks the transition), so the next frame with the same finger input shows exactly what is on screen and the gesture continues from there. A geometry change is detected in Rust against the stored geometry, whether it arrives as an explicit reclamp or with the next gesture frame; a finger landing or lifting reaches Rust as `rebasePinch` about the new centroid. A crop change reaches Rust as `OP_REFRAME_IMAGE` with the new extent placed in the previous image's pixels (`CanvasZoomFrame.extentOf`, from the two crop rectangles), and `canvas_zoom_reframe.rs` carries the centred point across it and across a viewport change. A gesture cancelled before it ended (its canvas left the screen, or the activity was recreated mid-pinch) is ended by `OP_SETTLE` at the next touch down, so the next gesture starts from what is on screen. `canvas_zoom_rebase_tests.rs` checks that property for each event against every kind of live gesture (free, at the cap, at the floor, at the pan limit, after the post-pinch cooldown).

A hardware keyboard drives the same model (#5945): F or ⌘/Ctrl+0 zooms to fit, Z or ⌘/Ctrl+1 to 100%, and ⌘/Ctrl+= (or +) and ⌘/Ctrl+- step in and out about the visible centre, through the model's `reset_to_fit`, `zoom_to_scale`, `step_zoom_in` and `step_zoom_out` (`OP_ZOOM_TO_FIT`, `OP_ZOOM_TO_SCALE`, `OP_STEP_ZOOM_IN`, `OP_STEP_ZOOM_OUT`). A step stops once at fit, a live pinch or drag continues from the result, and the keys do nothing while the crop tool holds the canvas at fit. `MainActivity` sees only keys that no focused view consumed, so a focused text field keeps F and Z as text and a focused slider keeps its arrow keys; the canvas offers its zoom to the activity through `PhotoKeyTargets` (`CanvasZoomKeys` in `ui/PhotoKeyCommands.kt`).

The state length, op codes, query codes and stop codes have one definition, `src/android/native/src/canvas_zoom_abi.rs`; `tools/codegen.sh` (`android-codegen`) emits them as `generated/CanvasZoomAbi.kt` and `cpp/generated/canvas_zoom_abi.h`, and the codegen-drift job keeps those current. The state tests that call the model run on a device (`CanvasZoomGestureTest`, `CanvasZoomContinuityGestureTest`, and `CanvasKeyCommandsTest`, which presses the zoom keys through the window); `CanvasZoomContinuityTest` and `CanvasZoomKeysTest` check on the JVM what the state saves and which transition each change or key sends; the Rust binding is covered by `cargo test --lib canvas_zoom` in `src/android/native`. `bridge.cpp` checks the slot count against the library at every call and turns a failed transition or query into an `IllegalStateException`.

## Linux native canvas (#4317)

Linux follows the same zoom rules as Apple's editor, with no chrome insets:
the visible area is the whole canvas. Zoom runs from half of fit to 800% (raised to fit or fill when that is larger), with
stops at fit, fill and 100%: the Fit, Fill and 100% controls and the F / Z keys
select them, and double-click toggles fit and 100% anchored at the click.
Ctrl-wheel and trackpad pinch zoom around the pointer. Both are wheel zooms in
the model, so a pinch follows the wheel's rules rather than Apple's pinch
release: it can rest below fit and has no fill detent. Zooming out continues
below fit, where the photo stays centred and cannot be panned; zooming back in
stops once at fit, and any zoom toward fit that lands within 4% of it settles
there. Fill covers the viewport, only the overflowing axis pans, and a window
resize re-resolves it: each frame carries the zoom from the previous frame's
geometry into the laid-out one (`geometry_changed`), so a resize or a change of
display density (another monitor, egui's own UI zoom) keeps the image point at
the viewport centre there. Fit is resolved from the native
DefaultCrop/EXIF-oriented dimensions, and 100% is one source pixel per physical
pixel. Focused text fields retain their keyboard input.

The rules are the shared `raw_core::canvas::CanvasZoomModel` (#5714), called
natively from `src/linux/src/app/zoom.rs`. Each frame builds a
`CanvasZoomContext` from the viewport in egui points, the cropped source extent
and egui's points-to-pixels factor. egui smooths a Ctrl+wheel notch over
several frames in `zoom_delta()`, and the tail of a smoothed notch would carry
the photo past the fit stop, so the canvas reads the raw wheel and pinch events
and applies one model step per wheel or pinch event (#5747). Each step becomes
the model's wheel zoom (so it has no fill detent). egui reports per-frame drag
deltas, which the canvas sums into the drag translation the model measures from
the drag start. Below both fit and 100% the fit preview
already holds more pixels than the screen shows, so no native detail is
requested there.

At 100% and above a 150ms idle interval requests one source-coordinate native
patch through the shared
`render_detail_base` / `render_detail_tile` API. The matching bounded CPU base
stays beneath that patch, sharing its exposure and Auto-profile anchors and film
resource. A 25% total pan margin (512 source-pixel total cap) avoids repeated
work while the view stays inside the existing patch.

The preview/I/O worker and an independent CPU detail worker share one immutable
decoded RAW/source snapshot. The detail worker retains one anchor reference and
one latest pending request; GPU previews and XMP saves do not wait behind a
patch. Source identity, rather than only a numeric session ID, invalidates its
anchors on reopen. Canvas image/edit and detail-request
generations guard publication; Fit invalidates old results. Core filter overlap
counts toward the 8,388,608 working-pixel cap. Crops and rotations use the core's window mapping for native RAW/raster patches.
Orthogonal rotations map integer source pixels; off-axis straighten uses the
canonical bilinear sampler with full-image coordinates and bounded source windows.
Filters, masks, grain and dither remain anchored to the full image; geometry
runs after the normal display tail. RAW tiles retain sensor witnesses through
demosaic and highlight recovery, then clip to DefaultCrop before spatial color
filters. Dehaze, global or per mask, tiles from the frame's haze maps (#3287);
perspective requests bounded whole-image refinement through the existing renderer. Other native tile rejections attempt a bounded whole-image fallback,
releasing patch-only anchors/source buffers first. The result preserves the
originating viewport request identity but paints the full cropped canvas.
Source/session/request guards remain in force. Pans reuse a successful fallback;
edits, Fit and source changes reset that decision. Failure of both paths retains
the base and an explicit error.
Raster patches retain one oriented, colour-managed linear Rec.2020 source and
use the shared non-RAW window chain without AgX. Their source decode limits are
separate from the patch cap; the source is replaced on reopen.

Below 100%, an explicit zoom instead requests a debounced whole-image CPU render
at the physical display resolution. Crop-relative scale determines its pre-crop
develop size, bounded to 8,388,608 pixels. The same whole-frame path handles
perspective at native zoom; large sources receive a
scaled refinement at the cap, including pixels hidden by a crop. RAW refinement
uses export-quality demosaicing to avoid enlarging a half-resolution preview.
At native zoom, the canvas labels a capped refinement with its actual source
resolution percentage. The existing renderer applies crop and
perspective; a scaled whole-image result cannot satisfy a later native patch
request. Fit releases the refinement textures and cancels outstanding requests.
Request cancellation reaches supported RAW develop kernels; raster renders
check between f32 stages and within supported sharpening and luminance/chroma
NR kernels. Container decode and remaining display/geometry kernels still check
at boundaries. Remaining kernel cancellation/latency, full memory and
CPU contention qualification, full-resolution corrected windows,
and physical-GPU/reference-corpus acceptance remain part of #4317. This does
not establish the 16ms slider target.

## Desktop shell (GPUI)

The GPUI desktop editor (`src/desktop/src/editor/zoom.rs`) runs the shared zoom model in Preview's frame, the whole window less the Info pane, with the chrome floating over the photo. Its frames develop the whole photo on the GPU at the size it is drawn, held to what one storage binding carries (8 MP on a device at wgpu's 128 MiB floor). From 100% up, `src/desktop/src/editor/detail.rs` draws the native-detail patch over that frame: `native_detail_should_render`, `detail_rect`, `patch_rect` and `published_patch_covers` pick the part and decide when a pan has left it, and `render_detail_base_cancellable` with `render_detail_tile_cancellable` develop it on the CPU, 150 ms after the zoom, the pan and the edit rest. The patch is dropped as soon as the edit changes, so a slider drag shows the GPU frame alone. A JPEG or TIFF takes the same patch from `RasterDetailImage`, decoded once per photo and kept while it stays open. A model the tile entry refuses keeps the bounded frame.
