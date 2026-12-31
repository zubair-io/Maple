// RailEditorLayout.swift — how the Transit 5.4 editor is arranged.

import MapleRender
import SwiftUI

/// Which controls the editor draws over the photo.
public enum EditorArrangement: Sendable {
  /// A header, a filmstrip and an inspector beside the tool dock.
  case inspector
  /// Transit 5.4: one pill, a round Close, a tool rail and one panel.
  case rail
}

extension EnvironmentValues {
  /// A host opts in to the rail; the inspector stays the default.
  @Entry public var editorArrangement: EditorArrangement = .inspector
}

enum RailEditorLayout: Equatable {
  /// The panel and the upright rail at the trailing edge.
  case side
  /// An upright tablet: the rail lies along the bottom, the panel above it.
  case stacked
  /// A phone: one ruler over a full-width row of tools.
  case ruler
  /// A phone on its side: the ruler and the tools share a trailing column.
  case short

  init(size: CGSize) {
    self =
      size.height <= 560 && size.width > size.height
      ? .short : size.width < 760 ? .ruler : size.height > size.width ? .stacked : .side
  }

  var usesRuler: Bool { self == .ruler || self == .short }
  var railIsRow: Bool { self != .side }
  var controlsAtBottom: Bool { self == .stacked || self == .ruler }

  static let railWidth: CGFloat = 72
  static let railItemHeight: CGFloat = 58
  static let railPadding: CGFloat = 4
  static let railHeight: CGFloat =
    CGFloat(RailEditorTool.allCases.count) * railItemHeight + railPadding * 2
  /// Between the system's status icons and a rail below them.
  static let statusGap: CGFloat = 12
  static let shortColumnWidth: CGFloat = 300
  /// The column and a gap between it and the photo.
  static let shortPhotoInset: CGFloat = shortColumnWidth + 12
  /// The pill's height with its margins.
  static let headerClearance: CGFloat = 76

  func panelWidth(in size: CGSize) -> CGFloat {
    switch self {
    case .side: min(max(size.width * 0.22, 264), 298)
    case .stacked: min(440, size.width - 24)
    case .ruler: size.width
    case .short: Self.shortColumnWidth
    }
  }

  /// The panel and the rail start level, just above the middle, unless the
  /// window is too low for the whole rail.
  static func sideTop(height: CGFloat) -> CGFloat {
    max(headerClearance, min(height / 2 - 149, height - railHeight - 16))
  }

  /// Where the rail starts when it stands in the open Duo's trailing column,
  /// below the clock and network icons. `occlusions` are in the coordinates
  /// of the safe area. `nil` where the window has no such column, nothing is
  /// reported in it, or the whole rail doesn't fit under the icons.
  static func statusColumnTop(size: CGSize, trailingInset: CGFloat, occlusions: [CGRect])
    -> CGFloat?
  {
    let statusBottom =
      occlusions.filter { $0.midX > size.width && $0.maxY > 0 }.map(\.maxY).max()
    guard trailingInset >= railWidth, let statusBottom else { return nil }
    let top = max(sideTop(height: size.height), statusBottom + statusGap)
    return top + railHeight <= size.height ? top : nil
  }

  func panelMaxHeight(in size: CGSize, sideTop: CGFloat) -> CGFloat {
    switch self {
    case .side: min(560, size.height - sideTop - 16)
    case .stacked: min(460, size.height * 0.46)
    case .ruler: min(340, size.height * 0.42)
    case .short: max(size.height - 56 - Self.railItemHeight, 1)
    }
  }
}
