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
  @Binding var isOpen: Bool
  private let quiet = MuiTokens.textMain.opacity(TransitTokens.ink3)

  var body: some View {
    Button {
      isOpen = true
    } label: {
      HStack(spacing: TransitTokens.space[0]) {
        MuiIcon(name: "folder", size: .xs).foregroundStyle(quiet)
        Text(BrowseScopeNames.chip(vm.searchScope))
        MuiIcon(name: "expand_more", size: .xs).foregroundStyle(quiet)
      }
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMain)
      .padding(.horizontal, TransitTokens.space[2])
      .frame(minHeight: TransitTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("Look in: \(BrowseScopeNames.chip(vm.searchScope))")
    .accessibilityHint("Opens a menu")
    .accessibilityIdentifier("browse-scope")
    .popover(isPresented: $isOpen, arrowEdge: .underAnchor) {
      BrowseScopeMenu(vm: vm, placeName: placeName) { picked in
        isOpen = false
        vm.chooseSearchScope(picked).map(reload)
      }
      .task(id: vm.searchScopeCountKey) {
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }
        await vm.countSearchScopes(read: readMetadata)
      }
      .presentationCompactAdaptation(.popover)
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
        .font(MuiTokens.transitFont(TransitTokens.Typography.caps))
        .tracking(TransitTokens.Typography.caps.tracking * TransitTokens.Typography.caps.size)
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, TransitTokens.space[3])
        .padding(.bottom, TransitTokens.space[1])
      ForEach(vm.searchScopeChoices, id: \.self) { choice in
        entry(choice)
      }
    }
    .padding(.vertical, TransitTokens.space[3])
    .frame(minWidth: TransitTokens.space[7] * 4)
    .scrollsAsMenu()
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
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .fontWeight(isCurrent ? .bold : .regular)
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: TransitTokens.space[4])
        Text(count.map(String.init) ?? "…")
          .font(MuiTokens.transitFont(TransitTokens.Typography.caption))
          .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink3))
          .monospacedDigit()
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: TransitTokens.space[1] - 2, height: TransitTokens.space[1] - 2)
      }
      .padding(.horizontal, TransitTokens.space[3])
      .frame(minHeight: TransitTokens.target)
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
