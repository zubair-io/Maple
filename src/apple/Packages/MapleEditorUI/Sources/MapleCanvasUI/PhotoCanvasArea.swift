// PhotoCanvasArea.swift — the one rule for where the photo is fitted, which
// Preview and the editor share, so going from one to the other moves nothing.

import MapleRender
import SwiftUI

extension EnvironmentValues {
  /// Fit the photo to the whole window at every size, with the controls
  /// floating over it: no compact frame on a narrow screen and no inset on a
  /// landscape iPhone. The crop tool keeps its inset. For a host whose own
  /// chrome comes and goes over the photo.
  @Entry public var photoCanvasFillsWindow = false
}

public struct PhotoCanvasArea: Equatable, Sendable {
  /// The photo sits in `CompactPhotoFrame`.
  public let isCompact: Bool
  /// The photo runs beneath the system's own insets, to the window's edges.
  public let reachesEdges: Bool

  public init(width: CGFloat, screen: CGSize, idiom: MapleDeviceIdiom, fillsWindow: Bool) {
    isCompact = !fillsWindow && idiom != .mac && CompactPhotoFrame.applies(toWidth: width)
    reachesEdges =
      !isCompact && (fillsWindow || FullBleedCanvas.isAllowed(idiom: idiom, screen: screen))
  }

  @MainActor
  public init(in geometry: GeometryProxy, fillsWindow: Bool) {
    self.init(
      width: geometry.size.width, screen: FullBleedCanvas.screen(of: geometry),
      idiom: MapleShellKind.currentIdiom, fillsWindow: fillsWindow)
  }
}
