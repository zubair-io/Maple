import MapleTheme
import MapleUI
import SwiftUI

/// "48 photos" beside the phone grid's filter button, for a host whose own
/// navigation already names the folder (`LibraryHostSlots.showsPhotoCount`).
struct GridPhotoCount: View {
  let line: String

  /// "48 photos", or "7 of 48 photos" while a filter hides some.
  static func line(shown: Int, of total: Int) -> String {
    let all = "\(total.formatted()) \(total == 1 ? "photo" : "photos")"
    return shown == total ? all : "\(shown.formatted()) of \(all)"
  }

  var body: some View {
    Text(line)
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMuted)
      .lineLimit(1)
      .frame(maxWidth: .infinity, alignment: .leading)
      .accessibilityIdentifier("grid-photo-count")
  }
}
