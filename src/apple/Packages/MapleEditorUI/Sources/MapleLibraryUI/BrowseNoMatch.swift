import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// What the Mac grid shows when a query hides every photo (#6699): which
/// place found nothing for which query, and a way back.
struct BrowseNoMatch: View {
  let vm: BrowseViewModel
  let placeName: String

  var body: some View {
    let query = Text(vm.query).font(MuiTokens.airportFont(AirportTokens.Typography.value))
    VStack(alignment: .leading, spacing: AirportTokens.space[1]) {
      Text("Nothing here matches")
        .font(MuiTokens.airportFont(AirportTokens.Typography.title))
        .foregroundStyle(MuiTokens.textMain)
        .accessibilityAddTraits(.isHeader)
      Text("No photo in \(placeName) matches \(query).")
        .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
      Button("Clear the filter") { vm.setQuery("") }
        .buttonStyle(.plain)
        .font(MuiTokens.airportFont(AirportTokens.Typography.label))
        .foregroundStyle(MuiTokens.textMain)
        .frame(minHeight: AirportTokens.target)
        .contentShape(Rectangle())
        .accessibilityIdentifier("browse-query-clear")
    }
    .padding(.horizontal, AirportTokens.space[5])
    .padding(.top, AirportTokens.space[5])
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("grid-filter-empty")
  }
}
