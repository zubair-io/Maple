// PhotoShowsClose.swift — settings for a host that draws its own bar around a photo.

import SwiftUI

extension EnvironmentValues {
  /// Whether Preview and the editor show their Close button. A host that draws its own way
  /// back around them turns it off.
  @Entry public var photoShowsClose = true

  /// Whether the editor's bottom control bar stays above the bottom safe area, instead of
  /// running to the screen's edge. A host with a bar over the foot of the editor turns it on
  /// and adds the bar's height to the safe area.
  @Entry public var editorControlsKeepBottomSafeArea = false

  /// Whether the rail editor darkens the photo's foot under its controls, for a host whose own
  /// line over it has no plate.
  @Entry public var editorShadesFoot = false
}

/// How much of Preview's and the editor's controls is showing, for a host's own controls to
/// fade with them: 0 while a slider is dragged, less than 1 during a pull-down.
public struct PhotoChromeOpacityKey: PreferenceKey {
  public static let defaultValue: Double = 1

  public static func reduce(value: inout Double, nextValue: () -> Double) {
    value = min(value, nextValue())
  }
}
