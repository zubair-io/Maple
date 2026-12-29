// PhotoShowsClose.swift — the setting for a host that draws its own way back.

import SwiftUI

extension EnvironmentValues {
  /// Whether Preview and the editor show their Close button. A host that draws its own way
  /// back around them turns it off.
  @Entry public var photoShowsClose = true
}
