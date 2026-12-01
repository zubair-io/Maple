import MapleRender
import MapleUI
import SwiftUI

/// Shared dimensions keep the crop viewport clear of the complete filmstrip,
/// including its collapse tab and the padding applied by the editor shell.
public enum EditorCropGeometry {
  public static let filmstripWidth = MuiFilmstripRailMetrics.width
  public static let filmstripTabWidth = MuiFilmstripRailMetrics.tabWidth
  public static let filmstripTabGap = MuiFilmstripRailMetrics.tabGap
  public static let filmstripLeadingPadding = MuiFilmstripRailMetrics.leadingInset
  static let handleMargin: CGFloat = 32
  private static let sideControlsWidth: CGFloat = 396 + 24
  private static let minimumCropViewportWidth: CGFloat = 160

  /// iPad and the open Duo, the only phone-idiom screen that reaches the
  /// tablet controls, share one crop arrangement.
  public static var isTabletClass: Bool {
    let idiom = MapleShellKind.currentIdiom
    return idiom == .pad || idiom == .phone
  }

  /// Keep an iPad crop image usable when the side inspector and filmstrip
  /// cannot both fit beside it.
  public static func stacksControlsAtBottom(
    size: CGSize, isTablet: Bool, hasFilmstrip: Bool, usesVerticalBar: Bool = false
  ) -> Bool {
    guard isTablet else { return false }
    let filmstripSpace =
      hasFilmstrip
      ? filmstripLeadingPadding + filmstripWidth + filmstripTabGap
        + filmstripTabWidth + handleMargin
      : handleMargin
    let controlsWidth =
      usesVerticalBar ? EditorVerticalControlBar.footprintWidth + 24 : sideControlsWidth
    return size.width < filmstripSpace + controlsWidth + minimumCropViewportWidth
  }

  /// The canvas host and crop overlay receive the same inset geometry, so
  /// the handles stay aligned with the image and inside the uncovered area.
  public static func insets(
    size: CGSize, controlsFrame: CGRect?, isRegular: Bool, hasFilmstrip: Bool,
    controlsAtBottom: Bool = false
  ) -> EdgeInsets {
    let coveredWidth = controlsFrame.map { max(0, size.width - $0.minX) } ?? 0
    let coveredHeight = controlsFrame.map { max(0, size.height - $0.minY) } ?? 0
    let filmstripEnd =
      filmstripLeadingPadding + filmstripWidth + filmstripTabGap + filmstripTabWidth
    return EdgeInsets(
      top: 76,
      leading: isRegular && hasFilmstrip ? filmstripEnd + handleMargin : handleMargin,
      bottom: isRegular && !controlsAtBottom
        ? handleMargin : max(handleMargin, coveredHeight + 16),
      trailing: isRegular && !controlsAtBottom
        ? max(handleMargin, coveredWidth + 16) : handleMargin
    )
  }
}
