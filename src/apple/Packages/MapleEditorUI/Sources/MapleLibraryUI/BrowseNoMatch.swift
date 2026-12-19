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
        .font(MuiTokens.airportFont(AirportTokens.Typography.body))
        .foregroundStyle(MuiTokens.textMain.opacity(AirportTokens.ink2))
      MuiButton(label: "Clear the filter", variant: .ghost, size: .sm) { vm.setQuery("") }
        .frame(minHeight: AirportTokens.target)
        .padding(.top, AirportTokens.space[2])
        .accessibilityIdentifier("browse-query-clear")
    }
    .frame(maxWidth: 560, alignment: .leading)
    .padding(.horizontal, AirportTokens.space[5])
    .padding(.top, AirportTokens.space[6])
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("grid-filter-empty")
  }
}
