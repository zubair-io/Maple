import MapleCanvasUI
import MapleLibrary
import MapleUI
import SwiftUI

// The seam editor's preview: the uncropped panorama with its regions, drawn on
// by dragging. The preview zooms (pinch) and pans (two-finger pinch movement on
// iOS, scroll wheel on macOS) so a rectangle can be drawn precisely; a pointer
// location is mapped through the zoom before it becomes a canvas point.
extension PanoSeamEditor {
  static let previewHeight: CGFloat = 240

  func previewCanvas(_ preview: PanoPreview) -> some View {
    GeometryReader { geometry in
      let aspect = CGFloat(preview.image.width) / CGFloat(preview.image.height)
      let imageWidth = min(geometry.size.width, Self.previewHeight * aspect)
      let size = CGSize(width: imageWidth, height: imageWidth / aspect)
      let shown = CGSize(width: size.width * zoom.scale, height: size.height * zoom.scale)
      ZStack(alignment: .topLeading) {
        Image(decorative: preview.image, scale: 1)
          .resizable()
          .frame(width: shown.width, height: shown.height)
        ForEach(Array(regions.enumerated()), id: \.offset) { index, region in
          regionOverlay(
            region.rect, kind: region.kind,
            label:
              "\(index + 1): \(region.kind == .include ? "Include" : "Exclude") \(region.frame + 1)",
            size: shown)
        }
        if let drag, !multiTouchDrag, let rect = dragRect(drag) {
          regionOverlay(rect, kind: drag.kind, label: "New region", size: shown)
        }
      }
      .offset(x: zoom.offset.x, y: zoom.offset.y)
      .frame(width: size.width, height: size.height, alignment: .topLeading)
      .clipped()
      .contentShape(Rectangle())
      .simultaneousGesture(drawGesture(size: size))
      .modifier(PreviewZoomInput(editor: self, size: size))
      .accessibilityElement(children: .ignore)
      .accessibilityLabel(
        "Uncropped panorama seam canvas, \(canvas.width) by \(canvas.height) pixels"
      )
      .accessibilityHint(
        "Drag to add a rectangle, pinch to zoom, or use the labeled numeric coordinate fields below"
      )
      .accessibilityIdentifier("pano-seam-canvas")
      .opacity(session.seamAuthoringAvailable ? 1 : 0.45)
      .overlay(alignment: .topTrailing) { zoomControls }
      .frame(width: geometry.size.width, height: Self.previewHeight)
      .onChange(of: size) { _, _ in resetZoom() }
      .onChange(of: ObjectIdentifier(preview.image)) { _, _ in resetZoom() }
      // The drag state resets when a drag ends or is cancelled; a new drag
      // then starts without the last one's second finger.
      .onChange(of: drag == nil) { _, _ in multiTouchDrag = false }
    }
    .frame(height: Self.previewHeight)
  }

  /// The zoom readout and the way back to fit, shown only while zoomed.
  @ViewBuilder
  private var zoomControls: some View {
    if zoom.isZoomed {
      HStack(spacing: MuiTokens.spacingXs) {
        Text("\(zoom.percent)%")
          .font(.caption2.bold())
          .foregroundStyle(MuiTokens.textMain)
          .padding(2)
          .background(MuiTokens.surface)
          .accessibilityLabel("Seam canvas zoom \(zoom.percent) percent")
          .accessibilityIdentifier("pano-seam-zoom-level")
        MuiButton(label: "Fit", variant: .ghost) { resetZoom() }
          .accessibilityLabel("Fit seam canvas to view")
          .accessibilityIdentifier("pano-seam-zoom-fit")
      }
      // Its own width: the preview's corner would otherwise clip the button's label.
      .fixedSize()
      .padding(MuiTokens.spacingXs)
    }
  }

  func resetZoom() {
    zoom = PanoPreviewZoom()
    pinchStart = nil
  }

  /// A pinch: `magnification` is cumulative since it began and `centroid` is
  /// where the fingers are now, in the preview frame. When a finger lands or
  /// lifts the centroid jumps, so the pinch re-anchors on the current zoom.
  func pinchChanged(magnification: CGFloat, centroid: CGPoint, touchCount: Int, size: CGSize) {
    guard session.seamAuthoringAvailable else { return }
    if touchCount >= 2 { multiTouchDrag = true }
    var start = pinchStart
    if start == nil || start?.touchCount != touchCount {
      start = PinchStart(
        zoom: zoom, centroid: centroid, magnification: magnification, touchCount: touchCount)
      pinchStart = start
    }
    guard let start else { return }
    zoom = zoom.pinched(
      from: start.zoom, magnification: magnification / max(0.01, start.magnification),
      startCentroid: start.centroid, centroid: centroid, in: size)
  }

  func pinchEnded() {
    zoom = zoom.snapped()
    pinchStart = nil
  }

  /// A scroll wheel or two-finger trackpad scroll pans a zoomed preview; at
  /// fit, or once it hits an edge, the scroll goes on to the page.
  func wheelPan(by delta: CGSize, size: CGSize) -> Bool {
    guard zoom.isZoomed else { return false }
    let panned = zoom.panned(by: delta, in: size)
    guard panned != zoom else { return false }
    zoom = panned
    return true
  }

  func regionOverlay(
    _ rect: SeamConstraintsRequest.Rect,
    kind: SeamConstraintsRequest.Kind, label: String, size: CGSize
  ) -> some View {
    let scaleX = size.width / CGFloat(max(1, canvas.width))
    let scaleY = size.height / CGFloat(max(1, canvas.height))
    let color = kind == .include ? MuiTokens.primary : MuiTokens.warn
    return Rectangle()
      .fill(color.opacity(0.15))
      .overlay(
        Rectangle().stroke(
          color, style: StrokeStyle(lineWidth: 2, dash: kind == .exclude ? [5, 3] : []))
      )
      .overlay(alignment: .topLeading) {
        Text(label).font(.caption2.bold())
          .foregroundStyle(MuiTokens.textMain)
          .padding(2)
          .background(MuiTokens.surface)
          .fixedSize()
      }
      .frame(width: CGFloat(rect.width) * scaleX, height: CGFloat(rect.height) * scaleY)
      .offset(x: CGFloat(rect.x) * scaleX, y: CGFloat(rect.y) * scaleY)
      .allowsHitTesting(false)
      .accessibilityHidden(true)
  }

  func drawGesture(size: CGSize) -> some Gesture {
    DragGesture(minimumDistance: 0)
      .updating($drag) { value, state, _ in
        guard session.seamAuthoringAvailable else {
          state = nil
          return
        }
        let point = referencePoint(value.location, size: size)
        if state == nil {
          state = SeamDrag(
            start: referencePoint(value.startLocation, size: size), end: point,
            frame: Int(frame) ?? -1, kind: kind == "include" ? .include : .exclude)
        } else {
          state?.end = point
        }
      }
      .onEnded { value in
        // A second finger turned the drag into a pinch: no rectangle.
        guard !multiTouchDrag else { return }
        var completed =
          drag
          ?? SeamDrag(
            start: referencePoint(value.startLocation, size: size),
            end: referencePoint(value.location, size: size),
            frame: Int(frame) ?? -1, kind: kind == "include" ? .include : .exclude)
        completed.end = referencePoint(value.location, size: size)
        if let rect = dragRect(completed) {
          add(rect, frame: completed.frame, kind: completed.kind)
        }
      }
  }

  /// A pointer location in the preview frame as a point of the reference
  /// canvas: through the zoom first, then the fit-to-canvas scale.
  func referencePoint(_ point: CGPoint, size: CGSize) -> CGPoint {
    let point = zoom.unzoomed(point)
    return CGPoint(
      x: min(CGFloat(canvas.width), max(0, point.x * CGFloat(canvas.width) / max(1, size.width))),
      y: min(CGFloat(canvas.height), max(0, point.y * CGFloat(canvas.height) / max(1, size.height)))
    )
  }

  func dragRect(_ drag: SeamDrag) -> SeamConstraintsRequest.Rect? {
    guard drag.start.x != drag.end.x, drag.start.y != drag.end.y else { return nil }
    let left = Int(min(drag.start.x, drag.end.x).rounded(.down))
    let top = Int(min(drag.start.y, drag.end.y).rounded(.down))
    let right = Int(max(drag.start.x, drag.end.x).rounded(.up))
    let bottom = Int(max(drag.start.y, drag.end.y).rounded(.up))
    return .init(x: left, y: top, width: right - left, height: bottom - top)
  }
}

/// Attaches the platform's zoom input to the preview: UIKit's pinch on iOS
/// (its real two-finger centroid also pans), SwiftUI's magnify gesture and the
/// scroll wheel on macOS.
private struct PreviewZoomInput: ViewModifier {
  let editor: PanoSeamEditor
  let size: CGSize

  func body(content: Content) -> some View {
    #if os(iOS)
      content.gesture(
        CanvasPinchGesture(
          onChanged: { scale, centroid, touches in
            editor.pinchChanged(
              magnification: scale, centroid: centroid, touchCount: touches, size: size)
          },
          onEnded: { _ in editor.pinchEnded() }))
    #else
      content
        .simultaneousGesture(
          MagnifyGesture()
            .onChanged { value in
              editor.pinchChanged(
                magnification: value.magnification, centroid: value.startLocation,
                touchCount: 1, size: size)
            }
            .onEnded { _ in editor.pinchEnded() }
        )
        .background(
          ScrollWheelCatcher { event in
            let factor: CGFloat = event.precise ? 1 : 8
            return editor.wheelPan(
              by: CGSize(width: event.deltaX * factor, height: event.deltaY * factor), size: size)
          })
    #endif
  }
}
