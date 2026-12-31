// ColumnPinch.swift — the Photos-style column pinch both phone grids share.
//
// A `LazyVGrid` cannot be re-laid out continuously, so for the length of a
// pinch the lazy grid is hidden and the visible cells of the two tiers are
// drawn over it, fading from one to the other around the pinched photo. When the spring settles, the lazy grid takes the
// new tier and the scroll offset shifts by what the focal photo moved, so the
// swap is invisible.

#if os(iOS)
  import MapleLibrary
  import SwiftUI
  import UIKit

  @MainActor
  @Observable
  final class ColumnPinch {
    /// The pinch in progress, or springing to rest.
    private(set) var live: PinchSession?
    var scrollPosition = ScrollPosition()
    /// Written every scroll frame, so kept out of observation.
    @ObservationIgnored let scroll = ScrollGeometryBox()
    /// The scroll still owed once the lazy grid has laid out its new tier.
    @ObservationIgnored private var handBack: HandBack?
    /// Where the grid's top was when the hand-back began. The overlay stays
    /// there on screen while the scroll view re-lays out beneath it.
    private(set) var pinnedTop: CGFloat?
    /// How far the pinch has moved the photos; what is above them moves along.
    var shift: CGFloat {
      guard let live, !live.hasLanded else { return 0 }
      return live.overlayShift(at: live.interpolation)
    }

    static let storageKey = "cm.library.gridColumns"
    static let scrollSpace = "library-grid-scroll"
    /// Quick enough to read as a snap, soft enough that a re-flow of every
    /// visible cell never overshoots into the next tier.
    private static let settleSpring = Animation.spring(response: 0.42, dampingFraction: 0.86)
    /// A hand-back shift smaller than this is sub-pixel: not worth a scroll.
    private static let minimumShift: CGFloat = 0.5
    /// The photos can change mid-pinch, and then the awaited layout never comes.
    private static let handBackTimeout = Duration.milliseconds(250)
    /// Time for the grid's new cells to load their thumbnails under the overlay.
    private static let coverTime = Duration.milliseconds(120)

    func begin(at startLocation: CGPoint, count: Int, columns: Int) {
      let frame = scroll.gridFrame
      guard frame.width > 0, count > 0 else { return }
      let geometry = LibraryGridZoom.Geometry(width: frame.width, count: count)
      // The finger's point in grid coordinates, and the photo under it.
      let focal = CGPoint(x: startLocation.x - frame.minX, y: startLocation.y - frame.minY)
      guard let cell = geometry.focalCell(at: focal, columns: columns) else { return }
      let interpolation = LibraryGridZoom.interpolation(
        baseColumns: columns, magnification: 1, width: frame.width)
      live = PinchSession(
        baseColumns: columns,
        geometry: geometry,
        focalIndex: cell.index,
        focalFraction: cell.fraction,
        focalPoint: focal,
        // Two viewports, for a tier drawn at half its size.
        reach: 2 * scroll.geometry.containerSize.height,
        interpolation: interpolation,
        nearestColumns: columns,
        lastMagnification: 1,
        isSettling: false,
        startRoom: scroll.room(
          geometry: geometry, baseColumns: columns, targetColumns: interpolation.from),
        scrollRoom: scroll.room(
          geometry: geometry, baseColumns: columns, targetColumns: interpolation.to)
      )
    }

    func update(magnification: CGFloat) {
      guard var session = live, !session.isSettling else { return }
      session.lastMagnification = magnification
      session.interpolation = LibraryGridZoom.interpolation(
        baseColumns: session.baseColumns, magnification: magnification, width: session.width)
      session.startRoom = scroll.room(
        geometry: session.geometry, baseColumns: session.baseColumns,
        targetColumns: session.interpolation.from)
      session.scrollRoom = scroll.room(
        geometry: session.geometry, baseColumns: session.baseColumns,
        targetColumns: session.interpolation.to)
      let nearest = LibraryGridZoom.nearestColumns(
        cellWidth: LibraryGridZoom.cellSize(columns: session.baseColumns, width: session.width)
          * magnification,
        width: session.width)
      if nearest != session.nearestColumns {
        session.nearestColumns = nearest
        #if canImport(UIKit)
          UISelectionFeedbackGenerator().selectionChanged()
        #endif
      }
      // Gesture-driven: no implicit animation, the fingers are the clock.
      var transaction = Transaction()
      transaction.disablesAnimations = true
      withTransaction(transaction) { live = session }
    }

    func settle(magnification: CGFloat, columns: Binding<Int>) {
      guard var session = live, !session.isSettling else { return }
      session.lastMagnification = magnification
      let current = LibraryGridZoom.interpolation(
        baseColumns: session.baseColumns, magnification: magnification, width: session.width)
      let target = current.settledColumns
      session.isSettling = true
      // Spring the blend to the chosen tier (and any rubber-band back to
      // rest). `Interpolation` keeps `from`/`to` fixed for the spring;
      // only `progress`/`overscale` move, and the overlay's scale, offset
      // and opacity all animate from those.
      let rest = LibraryGridZoom.Interpolation(
        from: current.from, to: current.to,
        progress: target == current.to && current.to != current.from ? 1 : 0,
        overscale: 1)
      var start = session
      start.interpolation = current
      var end = session
      end.interpolation = rest
      var snap = Transaction()
      snap.disablesAnimations = true
      withTransaction(snap) { live = start }
      withAnimation(Self.settleSpring, completionCriteria: .logicallyComplete) {
        self.live = end
      } completion: {
        self.swapOut(end, columns: target, stored: columns)
      }
      #if canImport(UIKit)
        if target != session.baseColumns {
          UIImpactFeedbackGenerator(style: .light).impactOccurred()
        }
      #endif
    }

    /// Hand drawing back to the lazy grid at the settled tier. The grid's
    /// focal photo moves to its place in the new tier; shifting the scroll
    /// offset by that same amount puts it exactly where the overlay was
    /// showing it, so the swap is invisible. The scroll waits for the new
    /// tier's layout: made with the tier change it is lost, because the
    /// scroll view then holds its first laid-out cell in place instead.
    func swapOut(_ session: PinchSession, columns target: Int, stored: Binding<Int>) {
      guard let live, live.isSettling, !live.hasLanded, handBack == nil else { return }
      // The overlay is showing the focal photo `shift` points below where
      // the lazy grid will lay it out; scrolling up by that much puts the
      // real tile exactly there. (`shift` is already clamped to the room
      // the scroll view has, so this never asks for an offset it cannot
      // reach and then jumps.)
      let shift = session.overlayShift(at: session.interpolation)
      guard target != session.baseColumns else {
        withoutAnimation {
          if abs(shift) > Self.minimumShift {
            scrollPosition.scrollTo(y: scroll.position(movingPhotosBy: shift))
          }
          self.live = nil
        }
        return
      }
      let growth =
        session.geometry.gridHeight(columns: target)
        - session.geometry.gridHeight(columns: session.baseColumns)
      let owed = HandBack(
        contentHeight: scroll.geometry.contentSize.height + growth,
        position: scroll.position(movingPhotosBy: shift))
      handBack = owed
      withoutAnimation {
        pinnedTop = scroll.gridFrame.minY
        stored.wrappedValue = target
      }
      Task {
        try? await Task.sleep(for: Self.handBackTimeout)
        if handBack?.id == owed.id { land(at: owed.position) }
      }
    }

    func scrollGeometryChanged(to geometry: ScrollGeometry) {
      scroll.geometry = geometry
      if let handBack,
        abs(geometry.contentSize.height - handBack.contentHeight) < HandBack.tolerance
      {
        land(at: handBack.position)
      }
    }

    /// The scroll now does what the overlay's shift did, so the grid lies
    /// exactly under the overlay, which stays pinned until it is dropped.
    private func land(at position: CGFloat) {
      let id = handBack?.id
      handBack = nil
      withoutAnimation {
        scrollPosition.scrollTo(y: position)
        live?.landing = id
      }
      Task {
        try? await Task.sleep(for: Self.coverTime)
        if live?.landing == id { uncover() }
      }
    }

    /// The grid is in place: show it.
    func uncover() {
      guard live?.hasLanded == true else { return }
      withoutAnimation {
        pinnedTop = nil
        live = nil
      }
    }

    private func withoutAnimation(_ body: () -> Void) {
      var transaction = Transaction()
      transaction.disablesAnimations = true
      withTransaction(transaction, body)
    }

    /// Drop the overlay without a hand-back shift (the geometry it was
    /// computed against is gone): the lazy grid lays out at the tier the
    /// pinch was heading for.
    func abandon(_ session: PinchSession, stored: Binding<Int>) {
      handBack = nil
      withoutAnimation {
        pinnedTop = nil
        stored.wrappedValue = session.interpolation.settledColumns
        live = nil
      }
    }
  }

  private struct HandBack {
    let id = UUID()
    let contentHeight: CGFloat
    let position: CGFloat
    /// The lazy grid's reported height wobbles by a point between passes.
    static let tolerance: CGFloat = 3
  }

  /// The scroll view's half: the gesture and the scroll position it shifts.
  struct ColumnPinchScroll: ViewModifier {
    @Bindable var pinch: ColumnPinch
    @Binding var storedColumns: Int
    let count: Int
    var isEnabled = true
    /// Flips back when the gesture ends or the system cancels it; `onEnded`
    /// alone never fires for a cancellation, which would leave the overlay up.
    @GestureState private var isMagnifying = false

    func body(content: Content) -> some View {
      content
        .coordinateSpace(.named(ColumnPinch.scrollSpace))
        .scrollPosition($pinch.scrollPosition)
        .onScrollGeometryChange(for: ScrollGeometry.self, of: { $0 }) { _, geometry in
          pinch.scrollGeometryChanged(to: geometry)
        }
        .onScrollPhaseChange { _, phase in
          if phase == .interacting { pinch.uncover() }
        }
        .simultaneousGesture(magnifyGesture, including: isEnabled ? .all : .subviews)
        .onChange(of: isMagnifying) { _, active in
          if !active, let live = pinch.live, !live.isSettling {
            pinch.settle(magnification: live.lastMagnification, columns: $storedColumns)
          }
        }
    }

    private var magnifyGesture: some Gesture {
      MagnifyGesture(minimumScaleDelta: 0.01)
        .updating($isMagnifying) { _, state, _ in state = true }
        .onChanged { value in
          pinch.uncover()
          // Finish the old spring before reading live geometry for a new pinch.
          if let settling = pinch.live, settling.isSettling {
            pinch.swapOut(
              settling, columns: settling.interpolation.settledColumns, stored: $storedColumns)
            return
          }
          if pinch.live == nil {
            pinch.begin(
              at: value.startLocation, count: count,
              columns: LibraryGridZoom.validatedColumns(storedColumns))
          }
          pinch.update(magnification: value.magnification)
        }
        .onEnded { value in
          pinch.settle(magnification: value.magnification, columns: $storedColumns)
        }
    }
  }

  /// The grid's half: the lazy grid, and the cells a live pinch draws over it.
  struct ColumnPinchCells: View {
    let pinch: ColumnPinch
    @Binding var storedColumns: Int
    let cells: PhotoGrid<AssetRef>

    var body: some View {
      cells
        // The lazy grid keeps the content's size during a pinch, but its
        // cells sit at the old tier's places, so it takes no taps and
        // VoiceOver doesn't read it.
        .opacity(pinch.live == nil ? 1 : 0)
        .allowsHitTesting(pinch.live == nil)
        .accessibilityHidden(pinch.live != nil)
        .overlay(alignment: .topLeading) {
          if let live = pinch.live { overlay(live) }
        }
        .onGeometryChange(for: CGRect.self) {
          $0.frame(in: .named(ColumnPinch.scrollSpace))
        } action: { frame in
          pinch.scroll.gridFrame = frame
          // Drop stale overlay geometry after rotation or resize.
          if let live = pinch.live, abs(frame.width - live.width) > 0.5 {
            pinch.abandon(live, stored: $storedColumns)
          }
        }
    }

    @ViewBuilder
    private func overlay(_ session: PinchSession) -> some View {
      let interpolation = session.interpolation
      let focalNow = session.focalPoint(at: interpolation)
      let baseHeight = session.geometry.gridHeight(columns: session.baseColumns)
      ZStack(alignment: .topLeading) {
        ForEach(interpolation.tiers, id: \.self) { tier in
          tierLayer(tier, of: session)
        }
      }
      .frame(width: session.width, height: baseHeight, alignment: .topLeading)
      // Rubber-band past the end tiers: scale about the focal photo.
      .scaleEffect(
        interpolation.overscale,
        anchor: UnitPoint(x: focalNow.x / session.width, y: focalNow.y / max(1, baseHeight))
      )
      // The two tiers' tops only meet the header at the ends of a pinch.
      .clipShape(BelowHeader(depth: 2 * session.geometry.gridHeight(columns: 1)))
      // Keep the focal photo under the fingers as the tiers re-flow: the
      // overlay slides by exactly what that photo moved — within the room
      // the scroll view will have at the target tier, so the hand-back to
      // the lazy grid can always reproduce it (at the very top of the grid
      // the photo drifts instead, as it does in Photos).
      .offset(y: session.overlayShift(at: interpolation))
      .visualEffect { [pinnedTop = pinch.pinnedTop] content, proxy in
        content.offset(
          y: pinnedTop.map { $0 - proxy.frame(in: .named(ColumnPinch.scrollSpace)).minY } ?? 0)
      }
      .allowsHitTesting(false)
      .accessibilityHidden(true)
    }

    private func tierLayer(_ tier: Int, of session: PinchSession) -> some View {
      // Clamped: a PhotoKit page can land (or a folder reload shrink the
      // list) while the pinch is live. The layout's first index is the
      // clamped one so the cells it lays out are the ones iterated.
      let slice = session.geometry.overlaySlice(
        columns: tier, focalIndex: session.focalIndex, focalFraction: session.focalFraction,
        reach: session.reach
      ).clamped(to: cells.data.indices)
      let layer = session.geometry.layer(
        columns: tier, focalIndex: session.focalIndex, at: session.interpolation)
      return TierGridLayout(
        geometry: session.geometry, columns: tier, firstIndex: slice.lowerBound
      ) {
        ForEach(Array(cells.data[slice])) { asset in
          PhotoThumbnailCell(
            item: cells.makeItem(asset),
            provider: cells.provider,
            displayMode: cells.displayMode,
            isSelected: cells.selection.contains(asset.id),
            multiSelectChecked: cells.multiSelectChecked?(asset),
            onTap: { _ in }
          )
        }
      }
      .scaleEffect(layer.scale, anchor: .topLeading)
      .offset(x: layer.offset.x, y: layer.offset.y)
      .opacity(layer.opacity)
    }
  }

  /// Cuts a pinch's photos off at the grid's top edge and nowhere else: they
  /// may be wider and longer than the grid was when the pinch began.
  private struct BelowHeader: Shape {
    let depth: CGFloat

    func path(in rect: CGRect) -> Path {
      Path(
        CGRect(
          x: rect.minX - rect.width, y: rect.minY, width: 3 * rect.width,
          height: max(rect.height, depth)))
    }
  }

  /// What a grid shows above its photos: a pinch scrolls it with them, so the
  /// photos never slide over it.
  struct ColumnPinchHeader: ViewModifier {
    let pinch: ColumnPinch

    func body(content: Content) -> some View { content.offset(y: pinch.shift) }
  }
#endif
