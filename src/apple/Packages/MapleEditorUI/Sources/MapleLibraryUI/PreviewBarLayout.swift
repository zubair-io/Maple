// PreviewBarLayout.swift — the viewer bar's four sizes from Transit 5.4:
// roomy (one row), tablet (strip above), short (a landscape phone: strip
// above, smaller) and phone (stars and Edit on a third row).

import MapleUI
import SwiftUI

enum PreviewBarLayout: Equatable {
  case roomy, tablet, short, phone

  init(width: CGFloat, height: CGFloat) {
    self =
      width < 760 ? .phone : height <= 560 ? .short : width < 1100 ? .tablet : .roomy
  }

  var isSmall: Bool { self == .short || self == .phone }

  var padding: EdgeInsets {
    switch self {
    case .roomy: EdgeInsets(top: 56, leading: 32, bottom: 24, trailing: 32)
    case .tablet: EdgeInsets(top: 64, leading: 24, bottom: 18, trailing: 24)
    case .short, .phone: EdgeInsets(top: 64, leading: 16, bottom: 14, trailing: 16)
    }
  }

  var rowGap: CGFloat {
    switch self {
    case .roomy, .tablet: 14
    case .short: 12
    case .phone: 10
    }
  }

  var titleFont: Font {
    switch self {
    case .roomy: MuiTokens.transitFont(TransitTokens.Typography.displayS)
    case .tablet: .custom("Lato-Light", size: 32)
    case .short, .phone: MuiTokens.transitFont(TransitTokens.Typography.title)
    }
  }

  var actionGap: CGFloat { isSmall ? 4 : 16 }
  var starWidth: CGFloat { self == .phone ? 44 : 40 }
  var editMinSize: CGSize { isSmall ? CGSize(width: 72, height: 44) : CGSize(width: 88, height: 48) }
  var editPadding: CGFloat { isSmall ? 16 : 22 }

  var frameSize: CGSize {
    switch self {
    case .roomy: CGSize(width: 96, height: 66)
    case .tablet: CGSize(width: 72, height: 52)
    case .short, .phone: CGSize(width: 60, height: 44)
    }
  }

  var currentFrameSize: CGSize {
    switch self {
    case .roomy: CGSize(width: 100, height: 88)
    case .tablet: CGSize(width: 76, height: 68)
    case .short, .phone: CGSize(width: 64, height: 58)
    }
  }

  /// How far the zoom badge steps up from the canvas's bottom edge so it sits just above the
  /// bar's strip, title and stars. The fade above them (`padding.top`) stays the photo's.
  /// `canvasBelowBar` is how far the canvas runs past the bar's bottom edge: the safe area
  /// under a full-bleed photo, negative where the photo stops short of it.
  func badgeLift(barHeight: CGFloat, canvasBelowBar: CGFloat) -> CGFloat {
    max(0, barHeight - padding.top + canvasBelowBar)
  }

  static let editFont = Font.custom("Lato-Regular", size: 16)
  static let cameraLineFont = Font.system(size: 12, design: .monospaced)
  static let cameraLineTracking: CGFloat = 12 * 0.02
}
