import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The filter row's scope chip (#6736): where the filter looks, with a
/// "Look in" menu of the scopes this folder offers and their counts.
struct BrowseScopeChip: View {
  let vm: BrowseViewModel
  let placeName: String
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  /// Reloads the folder through the host once the scope changes.
  let reload: (URL) -> Void
  @State private var isOpen = false
  private let quiet = MuiTokens.textMain.opacity(AirportTokens.ink3)

  var body: some View {
    Button {
      isOpen = true
    } label: {
      HStack(spacing: AirportTokens.space[0]) {
        MuiIcon(name: "folder", size: .xs).foregroundStyle(quiet)
        Text(BrowseScopeNames.chip(vm.searchScope))
        MuiIcon(name: "expand_more", size: .xs).foregroundStyle(quiet)
      }
      .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMain)
      .padding(.horizontal, AirportTokens.space[2])
      .frame(minHeight: AirportTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("Look in: \(BrowseScopeNames.chip(vm.searchScope))")
    .accessibilityHint("Opens a menu")
    .accessibilityIdentifier("browse-scope")
    .popover(isPresented: $isOpen, arrowEdge: .bottom) {
      BrowseScopeMenu(vm: vm, placeName: placeName) { picked in
        isOpen = false
        vm.chooseSearchScope(picked).map(reload)
      }
      .task(id: vm.searchScopeCountKey) {
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }
        await vm.countSearchScopes(read: readMetadata)
      }
    }
  }
}

private struct BrowseScopeMenu: View {
  let vm: BrowseViewModel
  let placeName: String
  let picked: (BrowseSearchScope) -> Void

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      Text("LOOK IN")
        .font(MuiTokens.airportFont(AirportTokens.Typography.caps))
        .tracking(AirportTokens.Typography.caps.tracking * AirportTokens.Typography.caps.size)
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, AirportTokens.space[3])
        .padding(.bottom, AirportTokens.space[1])
      ForEach(vm.searchScopeChoices, id: \.self) { choice in
        entry(choice)
      }
    }
    .padding(.vertical, AirportTokens.space[3])
    .frame(minWidth: AirportTokens.space[7] * 4)
    .background(MuiTokens.surface)
  }

  private func entry(_ choice: BrowseSearchScope) -> some View {
    let isCurrent = choice == vm.searchScope
    let name = BrowseScopeNames.menu(choice, in: placeName)
    let count = vm.searchScopeCount(choice)
    return Button {
      picked(choice)
    } label: {
      HStack {
        Text(name)
          .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
          .fontWeight(isCurrent ? .bold : .regular)
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: AirportTokens.space[4])
        Text(count.map(String.init) ?? "…")
          .font(MuiTokens.airportFont(AirportTokens.Typography.caption))
          .foregroundStyle(MuiTokens.textMain.opacity(AirportTokens.ink3))
          .monospacedDigit()
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: AirportTokens.space[1] - 2, height: AirportTokens.space[1] - 2)
      }
      .padding(.horizontal, AirportTokens.space[3])
      .frame(minHeight: AirportTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(
      count.map { "\(name), \($0) \($0 == 1 ? "photo" : "photos")" } ?? "\(name), counting"
    )
    .accessibilityAddTraits(isCurrent ? .isSelected : [])
    .accessibilityIdentifier("browse-scope-\(choice.rawValue)")
  }
}

/// The words the chip, its menu and the no-match state use for each scope.
enum BrowseScopeNames {
  static func chip(_ scope: BrowseSearchScope) -> String {
    switch scope {
    case .folder: "This folder"
    case .inside: "With folders inside"
    case .everywhere: "Everywhere"
    }
  }

  static func menu(_ scope: BrowseSearchScope, in place: String) -> String {
    switch scope {
    case .folder: "\(place) only"
    case .inside: "\(place) and inside"
    case .everywhere: "Everywhere"
    }
  }

  /// The place a scope reads, as a sentence names it.
  static func sentence(_ scope: BrowseSearchScope, in place: String) -> String {
    switch scope {
    case .folder: place
    case .inside: "\(place) and the folders inside it"
    case .everywhere: "everywhere"
    }
  }

  /// The no-match state's offer of a wider scope.
  static func widen(to scope: BrowseSearchScope, from place: String) -> String {
    scope == .everywhere ? "Search everywhere" : "Search inside \(place)"
  }
}
