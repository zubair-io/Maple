import MapleTheme
import MapleUI
import SwiftUI

/// The check on a tile while selecting: a filled maple circle and an outline
/// when checked, a hollow ring when not.
package struct TileSelectMark: View {
  let isChecked: Bool

  package static let size = TransitTokens.space[4] + TransitTokens.space[0]

  /// How far a checked photo draws back from its outline on a pane.
  static let checkedScale: CGFloat = 0.94

  package init(isChecked: Bool) { self.isChecked = isChecked }

  package var body: some View {
    ZStack(alignment: .topLeading) {
      Rectangle()
        .strokeBorder(MuiTokens.marker, lineWidth: isChecked ? 3 : 0)
      Circle()
        .fill(isChecked ? MuiTokens.marker : MuiTokens.overPhotoPlate)
        .strokeBorder(MuiTokens.overPhotoInk, lineWidth: isChecked ? 0 : 1.5)
        .overlay {
          if isChecked { MuiIcon(name: "check", size: .sm, color: MuiTokens.overPhotoInk) }
        }
        .frame(width: Self.size, height: Self.size)
        .padding(TransitTokens.space[1])
    }
    .allowsHitTesting(false)
    .accessibilityHidden(true)
  }
}
