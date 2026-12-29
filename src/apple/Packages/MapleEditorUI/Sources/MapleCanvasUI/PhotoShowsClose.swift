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
}
