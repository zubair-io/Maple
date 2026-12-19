// CanvasZoomHost.swift — reusable zoom/pan/gesture canvas host (#1099).
//
// The shared canvas capability extracted from the legacy `FullImageView` (spec §5.0): pixelScale
// zoom (0 = fit … 8.0 cap, or fit/fill if larger), clamped pan, pinch via `MagnifyGesture` with a start-captured scale,
// double-tap, Cmd+scroll-wheel zoom, wheel pan, and the always-visible zoom badge. Both the legacy
// full-image surface and the S5 `EditorView` embed this host; the S4 loupe adopts it under #577.
//
// The host owns the viewport: it reports the live size into the `CanvasZoomController` (which pushes
// `previewSize`/`pixelScale`/the visible tile rect into the `EditSession`), frames the consumer's
// canvas leaf at the resolved display frame, and clips overflow so a zoomed-in canvas pans inside a
// fixed window.
//
// Gesture arbitration (spec §5.0 — the editor's editing gestures keep working):
//
//   • Pinch                → zoom, anchored at the gesture location.
//   • Drag                 → pan when zoomed; INERT at fit (belongs to the editing surface/system
//                            gestures — via simultaneousGesture so nothing else is starved).
//   • Plain wheel (macOS)  → pan when zoomed; at fit routes to `onWheelEditing` (armed-tool
//                            nudge) or passes through when nil (legacy).
//   • Cmd+wheel (macOS)    → zoom anchored at the cursor.
//   • Double-tap / click   → per `doubleTapBehavior` (legacy: reset to fit; editor: toggle fit ↔ 100%).
//   • Zoom badge           → cycles fit → fill → 100% (#5710).
//
// Scene-level CanvasZoomCommands route ⌘0/⌘1 to the ready canvas's controller.

import MapleRender
import SwiftUI

#if os(iOS)
  import UIKit

  /// How long after a pinch release to ignore drag-pans — the second-finger
  /// lift-off window, during which the lingering finger would otherwise fire a
  /// one-finger pan that jumps the just-committed canvas (#1509).
  private let postPinchPanCooldown: TimeInterval = 0.3
#endif

public struct CanvasZoomHost<CanvasLeaf: View, Fallback: View>: View {
  /// Zoom state + EditSession plumbing. Owned by the consumer so
  /// toolbar / keyboard commands can drive the same state.
  let controller: CanvasZoomController
  /// Double-tap routing — `.resetToFit` (legacy) or
  /// `.toggleFitAnd100` (editor, spec §5.0).
  var doubleTapBehavior: CanvasZoomModel.DoubleTapBehavior = .resetToFit
  /// At-fit plain-wheel hook (macOS): the editor routes detents into the armed tool
  /// (steps, unit-per-step). `nil` (legacy) lets the event pass through unhandled.
  var onWheelEditing: ((Int, Double) -> Void)? = nil
  /// True when the consumer has pixels to show — the leaf renders framed + gestured; otherwise the fallback shows.
  let canvasReady: Bool
  /// Frame (host-local coordinate space) of the shared adjustments panel
  /// and dock. Their scroll views own wheel input above the canvas.
  /// `ScrollWheelCatcher` spans the canvas and has no SwiftUI z-order;
  /// excluding the reported control bounds lets those scroll views work.
  /// `nil` when no control surface covers the canvas.
  var wheelExcludedFrame: CGRect? = nil
  /// Keeps the zoom badge clear of the system bars and the editor's
  /// controls when the canvas runs full-bleed beneath them (#5710).
  var badgeInsets = EdgeInsets()
  /// Global frame of the region clear of the system bars, when the canvas
  /// runs beneath them; `nil` when it already sits inside it.
  var safeAreaFrame: CGRect? = nil
  /// Global frames of the chrome floating over the canvas (header,
  /// inspector, dock, filmstrip). With `safeAreaFrame` they define the
  /// visible area that fit, fill and the centred position resolve inside.
  var coverFrames: [CGRect] = []
  /// Global frames of the chrome that bounds where the photo may be panned
  /// and rest at any scale, when that differs from the fit area
  /// (`CanvasZoomContext.panInsets`); `nil` pans within the fit area.
  var panCoverFrames: [CGRect]? = nil
  /// False until the chrome has reported `coverFrames`, a layout pass after
  /// the canvas measured its viewport. The photo is drawn once the
  /// controller has them, so it is first drawn where it rests (#5769).
  var chromeMeasured = true
  /// Preview's pager: hears every drag, with the part the pan left over.
  var paging: CanvasPagingHooks? = nil
  /// The canvas leaf (CIImage raster / GPU layer). The host frames it to the resolved display frame.
  @ViewBuilder let canvasLeaf: () -> CanvasLeaf
  /// Shown while no frame can resolve (no preview yet / no native size). Gets the viewport's full size.
  @ViewBuilder let fallback: () -> Fallback

  public init(
    controller: CanvasZoomController,
    doubleTapBehavior: CanvasZoomModel.DoubleTapBehavior = .resetToFit,
    onWheelEditing: ((Int, Double) -> Void)? = nil,
    canvasReady: Bool,
    wheelExcludedFrame: CGRect? = nil,
    badgeInsets: EdgeInsets = EdgeInsets(),
    safeAreaFrame: CGRect? = nil,
    coverFrames: [CGRect] = [],
    panCoverFrames: [CGRect]? = nil,
    chromeMeasured: Bool = true,
    paging: CanvasPagingHooks? = nil,
    @ViewBuilder canvasLeaf: @escaping () -> CanvasLeaf,
    @ViewBuilder fallback: @escaping () -> Fallback
  ) {
    self.controller = controller
    self.doubleTapBehavior = doubleTapBehavior
    self.onWheelEditing = onWheelEditing
    self.canvasReady = canvasReady
    self.wheelExcludedFrame = wheelExcludedFrame
    self.badgeInsets = badgeInsets
    self.safeAreaFrame = safeAreaFrame
    self.coverFrames = coverFrames
    self.panCoverFrames = panCoverFrames
    self.chromeMeasured = chromeMeasured
    self.paging = paging
    self.canvasLeaf = canvasLeaf
    self.fallback = fallback
  }

  @Environment(\.displayScale) private var displayScale
  /// The move from the frame last shown to a settled zoom (a release below
  /// fit, a detent, a chrome change), drawn as a compositor transform over
  /// the settled frame. `nil` at rest. Held by the controller so overlays
  /// follow it in the same frame (#5744).
  var settle: CanvasSettleAnimation? {
    get { controller.presentation.settle }
    nonmutating set { controller.showSettle(newValue) }
  }
  /// Chrome insets that changed mid-pinch; applied on release so the photo
  /// never moves under still fingers.
  @State var pendingChrome: CanvasChrome?
  /// True from a drag's first frame to its end. SwiftUI never calls
  /// `onEnded` for a cancelled drag; `dragGestureLive` resetting does.
  @State var dragInProgress = false
  /// The live drag's travel the pan did not take, for `paging`.
  @State private var dragOverflow = CanvasDragOverflow()
  @GestureState private var dragGestureLive = false
  #if os(macOS)
    @State private var nudgeAccumulator = CanvasWheelNudgeAccumulator()
    /// The trackpad pinch's lifetime, as for the drag: a cancelled
    /// `MagnifyGesture` never calls `onEnded`.
    @State private var magnifyInProgress = false
    @GestureState private var magnifyGestureLive = false
  #endif
  #if os(iOS)
    // Live pinch renders as a compositor `.scaleEffect` about the viewport CENTRE — `pixelScale`
    // stays untouched until release, so the frame never grows mid-gesture and never re-decodes
    // per frame (#1493). Focal-anchoring lives entirely in the live pinch's pan (the would-be
    // committed pan), so the live visual equals the committed geometry. The controller holds
    // that frame (`presentation.livePinch`) so overlays draw it too (#5744).
    @State var pinchActive = false
    // A pinch that began, or was overtaken, while zoom was held at fit is
    // ignored to its end: resuming mid-gesture would jump by the scale the
    // recognizer had already accumulated.
    @State private var pinchIgnored = false
    @State var pinchLastCentroid: CGPoint = .zero
    // Magnification of the LAST rendered frame — the commit uses this (not the gesture-end
    // recognizer scale, which differs as fingers lift), so committed scale/pan exactly matches.
    @State var pinchLastMag: CGFloat = 1
    // Fingers in the last pinch frame. Two fingers rarely lift together: in
    // between, the recognizer reports the remaining finger as the centroid
    // (and its scale can step), so a change re-anchors the pinch rather than
    // jumping the image by half the finger spread (#5732).
    @State private var pinchTouchCount = 0
    // Live effective scale shown in the zoom badge during a pinch — `pixelScale` is frozen
    // mid-gesture (a compositor transform), so the badge would otherwise read the pre-pinch
    // value. nil → not pinching → badge reads the committed `effectivePixelScale`.
    @State var liveZoomScale: CGFloat?
    // When a pinch was released. Two fingers never lift in the same instant, so the lingering
    // finger fires a one-finger drag the moment the pinch ends, which would pan/jump the
    // just-committed canvas — ignore drag-pans for a short window after release (absorbing the
    // movement into the baseline so a deliberate continued pan resumes smoothly). Self-clearing.
    @State private var lastPinchEnd: Date?
  #endif
  public var body: some View {
    GeometryReader { geo in
      ZStack {
        if canvasReady, controller.isChromeMeasured, let frame = controller.displayFrameInPoints {
          // Live pinch (iOS): scale the frozen frame about its centre in the
          // compositor (cheap, no re-decode), offset by the live pan (the
          // focal anchor). A settle adds its own transform over the settled
          // frame. Both are identity at rest; overlays read the same
          // transform (`presentedGeometry(at:)`).
          canvasLeaf()
            .frame(width: frame.width, height: frame.height)
            .modifier(CanvasSettleTransform(controller: controller))
          // #2288 — 0×0 marker carrying the photo's rect as text; see imageRectAccessibilityValue's doc.
          // The rect the photo rests at: the body is not redrawn per settle frame.
          let shown = controller.settledGeometry
          Color.clear.frame(width: 0, height: 0)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Editor canvas image rect")
            .accessibilityIdentifier("canvas-image-rect")
            .accessibilityValue(
              FullImageViewVM.imageRectAccessibilityValue(
                containerSize: geo.size, imageSize: shown?.displayFrame ?? frame,
                panOffset: shown?.panOffset ?? controller.panOffset))
        } else if controller.isChromeMeasured {
          fallback()
        }
      }
      .frame(width: geo.size.width, height: geo.size.height)
      .clipped()
      .contentShape(Rectangle())
      #if os(iOS)
        // UIKit pinch — its `location(in:)` reports the exact two-finger
        // centroid (the focal point), which SwiftUI's `MagnifyGesture` did
        // not anchor on dependably. During the gesture we DON'T grow the
        // frame (that re-decodes every frame, the lag); instead we scale the
        // committed frame in the compositor and commit `pixelScale` once on
        // release — see `pinchChangedLive` / `pinchEndedLive`.
        .gesture(
          CanvasPinchGesture(
            onChanged: { scale, location, touchCount in
              pinchChangedLive(scale: scale, location: location, touchCount: touchCount)
            },
            onEnded: { scale in
              pinchEndedLive(scale: scale)
            }
          )
        )
      #else
        .gesture(magnifyGesture(viewport: geo.size))
      #endif
      .simultaneousGesture(dragGesture(viewport: geo.size))
      .onTapGesture(count: 2) { location in
        controller.doubleTap(at: location, behavior: doubleTapBehavior)
      }
      .background(wheelCatcher)
      .overlay(alignment: .bottomLeading) { zoomBadge(clearing: visibleInsets(geo)) }
      .focusedSceneValue(\.canvasZoomController, canvasReady ? controller : nil)
      .onAppear {
        controller.panInsetsChanged(visibleChrome(geo).panInsets)
        controller.viewportChanged(
          points: geo.size, displayScale: displayScale, insets: visibleInsets(geo),
          chromeMeasured: chromeMeasured)
      }
      .onChange(of: geo.size) { _, newSize in
        settle = nil
        let insets = visibleInsets(geo)
        if isPinching {
          pendingChrome = visibleChrome(geo)
        } else {
          controller.panInsetsChanged(visibleChrome(geo).panInsets)
        }
        controller.viewportChanged(
          points: newSize, displayScale: displayScale,
          insets: isPinching ? controller.viewportInsets : insets, chromeMeasured: chromeMeasured)
        refreshLivePinch()
      }
      .onChange(of: visibleChrome(geo)) { _, chrome in
        insetsChanged(chrome)
      }
      .onChange(of: controller.restingFrame) { _, settled in
        retargetSettle(to: settled)
      }
      .onChange(of: controller.commandedMove) { _, move in
        animateCommand(move)
      }
      #if os(iOS)
        .onChange(of: controller.isZoomLocked) { _, locked in
          if locked { zoomLockEngaged() }
        }
        .onDisappear {
          // The live pinch is the controller's now; a host torn down
          // mid-pinch must not leave it drawn over the next one.
          guard pinchActive else { return }
          controller.pinchCancelled()
          resetPinchState()
        }
      #endif
      #if os(macOS)
        .onChange(of: magnifyGestureLive) { _, live in
          guard !live, magnifyInProgress else { return }
          magnifyInProgress = false
          let shown = controller.restingFrame
          settleRelease(from: shown) { controller.pinchCancelled() }
        }
      #endif
      .onChange(of: dragGestureLive) { _, live in
        // The drag was cancelled (a system gesture took over, the view
        // changed): commit it where it is, as its release would have. A
        // live pinch is not the drag's and carries on.
        guard !live, dragInProgress else { return }
        dragInProgress = false
        paging?.cancelled()
        let shown = controller.restingFrame
        controller.dragCancelled()
        if settle == nil, !isPinching { beginSettle(from: shown) }
      }
      .onChange(of: ObjectIdentifier(controller)) { _, _ in
        // The host kept its identity but was handed a different controller
        // (the editor rebuilt its state for the same asset). `.onAppear` will
        // not fire again, and a controller that never learns the viewport
        // resolves fit to 1 — the image frames at 100% and cannot zoom out
        // (#3540). Report the live viewport to the newcomer.
        controller.viewportChanged(
          points: geo.size, displayScale: displayScale, insets: visibleInsets(geo),
          chromeMeasured: chromeMeasured)
      }
      .onChange(of: displayScale) { _, newScale in
        // Window dragged to a display with a different backing
        // scale — same points, different real pixels. Re-resolve
        // so 100% stays pixel-perfect on the new screen.
        controller.viewportChanged(
          points: geo.size, displayScale: newScale, insets: visibleInsets(geo),
          chromeMeasured: chromeMeasured)
        refreshLivePinch()
      }
      .onChange(of: controller.session.effectiveImageSize) { _, _ in
        // Pre-decode, fit mode guesses; recompute once the real
        // size lands so the idle refine stays at viewport
        // resolution (legacy FullImageView did the same).
        //
        // #638: keyed on `effectiveImageSize` (not raw
        // `nativeImageSize`) so applying / changing / clearing a
        // crop — which changes the displayed extent without touching
        // the sensor dims — re-resolves fit and re-frames the canvas
        // onto the cropped image.
        // A provisional extent resolving keeps the photo's rect, so a
        // running settle carries into the new extent's scale.
        let rescale = controller.nativeImageSizeChanged()
        if rescale != 1, let running = settle {
          startSettle(running.rescaled(by: rescale, to: controller.restingFrame))
        }
        refreshLivePinch()
      }
      .onChange(of: controller.session.asset.id) { _, _ in
        // Asset switched under a reused view — reset to fit so a
        // stale pixelScale doesn't retarget the new image's
        // refine at full native.
        settle = nil
        controller.assetChanged()
      }
    }
  }

  // MARK: - Gestures

  #if os(macOS)
    private func magnifyGesture(viewport: CGSize) -> some Gesture {
      MagnifyGesture()
        .updating($magnifyGestureLive) { _, live, _ in live = true }
        .onChanged { value in
          if !magnifyInProgress {
            magnifyInProgress = true
            // A pinch whose end never arrived must not carry into this one.
            if controller.model.pinchStartScale != nil { controller.pinchCancelled() }
          }
          // The controller captures the start scale/pan/anchor on
          // the first frame — `magnification` is cumulative, so
          // anchoring against the live scale would compound.
          if controller.model.pinchStartScale == nil { interruptSettle() }
          let anchor = CGPoint(
            x: value.startAnchor.x * viewport.width,
            y: value.startAnchor.y * viewport.height
          )
          controller.pinchChanged(
            magnification: value.magnification,
            location: anchor
          )
        }
        .onEnded { value in
          magnifyInProgress = false
          let shown = controller.restingFrame
          settleRelease(from: shown) {
            controller.pinchEnded(magnification: value.magnification)
          }
        }
    }
  #endif

  #if os(iOS)
    /// Live pinch frame: track the focal and scale the committed frame in the
    /// compositor. On the first frame we capture the gesture's start state in
    /// the model (magnification 1 → no change) so the release commit anchors at
    /// this focal + the start scale/pan; subsequent frames only update the cheap
    /// `.scaleEffect` (no `pixelScale` write → no frame growth → no per-frame
    /// re-decode, which was the lag).
    private func pinchChangedLive(scale: CGFloat, location: CGPoint, touchCount: Int) {
      guard !pinchIgnored, !controller.isZoomLocked else {
        pinchIgnored = true
        return
      }
      if !pinchActive {
        interruptSettle()
        pinchActive = true
        // Capture the start state in the model (magnification 1 → no change)
        // so the release commit + the live `gestureTransform` both anchor at
        // this focal + the start scale/pan.
        controller.pinchChanged(magnification: 1.0, location: location)
      } else if touchCount != pinchTouchCount {
        controller.pinchRebased(
          shownMagnification: pinchLastMag, shownLocation: pinchLastCentroid,
          magnification: scale, location: location)
      }
      pinchTouchCount = touchCount
      pinchLastCentroid = location
      pinchLastMag = scale
      // The would-be committed scale + pan, clamped to the same legal region
      // the release will use. The pan carries the focal anchor, so scaling the
      // frozen frame about its centre and offsetting by this pan reproduces the
      // committed geometry exactly — the live visual == the commit, no jump.
      let transform = controller.gestureTransform(magnification: scale, liveCentroid: location)
      // `effectivePixelScale` is frozen at the pre-pinch scale mid-gesture, and
      // `zoom` is relative to it, so their product is the live scale for the badge.
      liveZoomScale = controller.effectivePixelScale * transform.zoom
    }

    /// Pinch release: commit the final scale + focal-anchored pan to the model
    /// (one re-render at the new size) and reset the compositor transform.
    /// Because the committed frame at the new scale is geometrically identical
    /// to the old frame under the live pinch's `.scaleEffect`, clearing the
    /// transform in the same update is pop-free — the canvas just sharpens as
    /// the re-render lands.
    private func pinchEndedLive(scale: CGFloat) {
      guard !pinchIgnored else {
        pinchIgnored = false
        return
      }
      guard pinchActive else {
        controller.pinchEnded(magnification: scale)
        return
      }
      // Commit the LAST displayed frame's magnification + centroid (not the
      // gesture-end scale, which drifts as the fingers lift). The release may
      // settle elsewhere (back to fit from below it, a detent, the resting
      // pan range), so the settle animates from exactly this shown frame.
      let live = controller.presentation.livePinch
      let shown = CanvasShownFrame(
        scale: controller.effectivePixelScale * (live?.zoom ?? 1),
        pan: live?.pan ?? controller.panOffset)
      settleRelease(from: shown) {
        controller.pinchChanged(magnification: pinchLastMag, location: pinchLastCentroid)
        controller.pinchEnded(magnification: pinchLastMag)
        resetPinchState()
      }
      lastPinchEnd = Date()  // open the cooldown for the lingering finger
    }

    /// Zoom was held at fit under a live pinch (Crop armed): the controller
    /// ended it, so drop the host's side and ignore the rest of the gesture.
    private func zoomLockEngaged() {
      guard pinchActive else { return }
      resetPinchState()
      pinchIgnored = true
      if let pending = pendingChrome { insetsChanged(pending) }
    }

    /// Clear the per-gesture pinch bookkeeping so a release can't leave state
    /// set for the next pinch.
    private func resetPinchState() {
      pinchActive = false
      pinchLastMag = 1
      pinchTouchCount = 0
      liveZoomScale = nil
    }
  #endif

  /// A pager's drags read in global space: Preview's pull-down moves and
  /// scales the canvas under the finger, which would feed back into a local
  /// translation.
  private func dragGesture(viewport: CGSize) -> some Gesture {
    DragGesture(
      minimumDistance: 1, coordinateSpace: paging == nil ? CoordinateSpace.local : .global
    )
    .updating($dragGestureLive) { _, live, _ in live = true }
    .onChanged { value in
      if !dragInProgress {
        dragInProgress = true
        dragOverflow = CanvasDragOverflow()
        controller.dragBegan()
      }
      #if os(iOS)
        // Within the post-pinch cooldown this is the lingering finger
        // from the lift, not a deliberate pan — absorb it into the
        // baseline (so a pan that continues past the window resumes with
        // no jump) and don't move the canvas.
        if let end = lastPinchEnd {
          if Date().timeIntervalSince(end) < postPinchPanCooldown {
            controller.rebaseDrag(translation: value.translation)
            dragOverflow.track(translation: value.translation.width, panMoved: 0, counts: false)
            return
          }
          lastPinchEnd = nil  // window elapsed — resume normal panning
        }
      #endif
      // A pan that takes over a settle starts from what is on screen.
      if settle != nil, controller.dragIntent == .pan { interruptSettle() }
      controller.dragChanged(translation: value.translation, tracking: &dragOverflow)
      paging?.changed(pagingFrame(value.translation))
    }
    .onEnded { value in
      dragInProgress = false
      #if os(iOS)
        lastPinchEnd = nil
      #endif
      let frame = pagingFrame(value.translation)
      paging?.ended(
        CanvasPagingHooks.Release(
          frame: frame,
          predictedUnabsorbed: frame.unabsorbed + value.predictedEndTranslation.width
            - value.translation.width,
          velocity: value.velocity,
          shownRect: controller.shownRect(inViewport: CGRect(origin: .zero, size: viewport))))
      let shown = controller.restingFrame
      controller.dragEnded()
      if settle == nil { beginSettle(from: shown) }
    }
  }

  private func pagingFrame(_ translation: CGSize) -> CanvasPagingHooks.Frame {
    CanvasPagingHooks.Frame(
      translation: translation,
      unabsorbed: dragOverflow.horizontal,
      isZoomedIn: controller.effectivePixelScale > controller.context.fitScale,
      isPinching: isPinching)
  }
  // MARK: - Scroll wheel (macOS)

  /// Transparent wheel-event catcher behind the canvas. Compiles to
  /// nothing off macOS (no scroll wheel there; pinch covers zoom).
  @ViewBuilder
  private var wheelCatcher: some View {
    #if os(macOS)
      ScrollWheelCatcher { event in
        handleWheel(event)
      }
    #else
      Color.clear
    #endif
  }

  #if os(macOS)
    /// Wheel routing per the spec §5.0 table. Returns true when the
    /// event was consumed.
    private func handleWheel(_ event: ScrollWheelCatcher.WheelEvent) -> Bool {
      // The event location falls under a floating chrome panel (e.g. the
      // Film catalog list) rather than the canvas itself — let it pass
      // through unhandled so AppKit's normal responder chain can deliver
      // it to the panel's own `ScrollView`, instead of stealing it for
      // wheel-nudge / pan / zoom (#2683).
      if let excluded = wheelExcludedFrame, excluded.contains(event.location) {
        return false
      }
      switch controller.wheelIntent(commandHeld: event.commandHeld) {
      case .zoom:
        // Momentum tails from a previous flick shouldn't keep
        // zooming once Cmd goes down mid-coast.
        guard !event.isMomentum else { return true }
        let normalized = event.precise ? event.deltaY : event.deltaY * 8
        guard normalized != 0 else { return true }
        interruptSettle()
        controller.wheelZoom(normalizedDeltaY: normalized, location: event.location)
        return true
      case .pan:
        interruptSettle()
        let factor: CGFloat = event.precise ? 1 : 8
        controller.wheelPan(
          delta: CGSize(width: event.deltaX * factor, height: event.deltaY * factor)
        )
        return true
      case .editing:
        // At fit the wheel belongs to the editing surface: the
        // editor nudges the armed tool ±1 per detent (±10 shift,
        // ±0.1 option — S5 desktop contract). Consumers without a
        // handler (legacy full image) pass the event through.
        guard let onWheelEditing else { return false }
        guard !event.isMomentum else { return true }
        let steps = nudgeAccumulator.steps(deltaY: event.deltaY, precise: event.precise)
        guard steps != 0 else { return true }
        let unit: Double = event.shiftHeld ? 10 : (event.optionHeld ? 0.1 : 1)
        onWheelEditing(steps, unit)
        return true
      }
    }
  #endif
}
