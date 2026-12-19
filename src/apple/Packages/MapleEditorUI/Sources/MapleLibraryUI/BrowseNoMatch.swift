import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// What the Mac grid shows when a query hides every photo (#6699): which
/// place found nothing for which query, and a way back.
struct BrowseNoMatch: View {
  let vm: BrowseViewModel
  let placeName: String
  let readMetadata: (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)?

  var body: some View {
    let query = Text(vm.query).font(MuiTokens.airportFont(AirportTokens.Typography.value))
    VStack(alignment: .leading, spacing: AirportTokens.space[1]) {
      Text("Nothing here matches")
        .font(MuiTokens.airportFont(AirportTokens.Typography.title))
        .foregroundStyle(MuiTokens.textMain)
        .accessibilityAddTraits(.isHeader)
      Text(
        "No photo in \(BrowseScopeNames.sentence(vm.searchScope, in: placeName)) matches \(query)."
      )
      .font(MuiTokens.airportFont(AirportTokens.Typography.body))
      .foregroundStyle(MuiTokens.textMain.opacity(AirportTokens.ink2))
      HStack(spacing: AirportTokens.space[1]) {
        ForEach(vm.widerSearchScopes, id: \.scope) { wider in
          MuiButton(
            label: "\(BrowseScopeNames.widen(to: wider.scope, from: placeName)) · \(wider.count)",
            variant: .secondary, size: .sm
          ) {
            Task { await vm.setSearchScope(wider.scope) }
          }
          .accessibilityLabel(
            "\(BrowseScopeNames.widen(to: wider.scope, from: placeName)), \(wider.count) \(wider.count == 1 ? "photo" : "photos")"
          )
          .accessibilityIdentifier("browse-scope-widen-\(wider.scope.rawValue)")
        }
        MuiButton(label: "Clear the filter", variant: .ghost, size: .sm) { vm.setQuery("") }
          .accessibilityIdentifier("browse-query-clear")
      }
      .frame(minHeight: AirportTokens.target)
      .padding(.top, AirportTokens.space[2])
    }
    .frame(maxWidth: 560, alignment: .leading)
    .padding(.horizontal, AirportTokens.space[5])
    .padding(.top, AirportTokens.space[6])
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("grid-filter-empty")
    .task(id: vm.searchScopeCountKey) {
      guard let readMetadata else { return }
      await vm.countSearchScopes(read: readMetadata)
    }
  }
}
