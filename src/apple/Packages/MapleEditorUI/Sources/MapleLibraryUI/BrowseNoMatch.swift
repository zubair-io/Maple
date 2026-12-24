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
  let reload: (URL) -> Void
  @Environment(\.browseStyle) private var style

  var body: some View {
    let query = Text(vm.query).font(MuiTokens.transitFont(TransitTokens.Typography.value))
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      Text("Nothing here matches")
        .font(MuiTokens.transitFont(TransitTokens.Typography.title))
        .foregroundStyle(MuiTokens.textMain)
        .accessibilityAddTraits(.isHeader)
      Text(
        "No photo in \(BrowseScopeNames.sentence(vm.searchScope, in: placeName)) matches \(query)."
      )
      .font(MuiTokens.transitFont(TransitTokens.Typography.body))
      .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink2))
      let row =
        style == .phone
        ? AnyLayout(FlowLayout(spacing: TransitTokens.space[1]))
        : AnyLayout(HStackLayout(spacing: TransitTokens.space[1]))
      row {
        ForEach(vm.widerSearchScopes, id: \.scope) { wider in
          Button {
            vm.chooseSearchScope(wider.scope).map(reload)
          } label: {
            HStack(spacing: TransitTokens.space[1]) {
              Text(BrowseScopeNames.widen(to: wider.scope, from: placeName))
                .foregroundStyle(MuiTokens.textMain)
              Text("\(wider.count)")
                .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink3))
                .monospacedDigit()
            }
            .font(MuiTokens.transitFont(TransitTokens.Typography.label))
            .padding(.horizontal, TransitTokens.space[3])
            .frame(minHeight: TransitTokens.target)
            .background {
              Capsule().strokeBorder(MuiTokens.border, lineWidth: 1)
                .padding(.vertical, TransitTokens.space[0])
            }
            .contentShape(Capsule())
          }
          .buttonStyle(.plain)
          .accessibilityLabel(
            "\(BrowseScopeNames.widen(to: wider.scope, from: placeName)), \(wider.count) \(wider.count == 1 ? "photo" : "photos")"
          )
          .accessibilityIdentifier("browse-scope-widen-\(wider.scope.rawValue)")
        }
        MuiButton(label: "Clear the filter", variant: .ghost, size: .sm) { vm.setQuery("") }
          .accessibilityIdentifier("browse-query-clear")
      }
      .frame(minHeight: TransitTokens.target)
      .padding(.top, TransitTokens.space[2])
    }
    .frame(maxWidth: 560, alignment: .leading)
    .padding(.horizontal, style.margin)
    .padding(.top, TransitTokens.space[6])
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("grid-filter-empty")
    .task(id: vm.searchScopeCountKey) {
      guard let readMetadata else { return }
      try? await Task.sleep(for: .milliseconds(300))
      guard !Task.isCancelled else { return }
      await vm.countSearchScopes(read: readMetadata)
    }
  }
}
