import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// Shared filter controls for the phone Library and Mac/iPad Browse grids.
struct GridFilterBar: View {
  let vm: BrowseViewModel
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  let matchingCount: Int

  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      ScrollView(.horizontal, showsIndicators: false) {
        HStack(spacing: 8) {
          ForEach(GridFilter.allCases, id: \.self) { filter in
            Button(filter.title) { vm.selectGridFilter(filter) }
              .font(.system(size: 11, weight: .bold))
              .foregroundStyle(
                vm.gridFilter == filter ? MapleTokens.primary : MapleTokens.textMuted
              )
              .padding(.horizontal, 10)
              .frame(minHeight: 28)
              .background(
                vm.gridFilter == filter
                  ? MapleTokens.primary.opacity(0.22) : MapleTokens.surfaceAlt,
                in: Capsule()
              )
              .overlay {
                Capsule().strokeBorder(
                  vm.gridFilter == filter ? MapleTokens.primary : MapleTokens.border,
                  lineWidth: 0.5)
              }
              .buttonStyle(.plain)
              .accessibilityIdentifier("grid-filter-\(filter.rawValue)")
              .accessibilityAddTraits(vm.gridFilter == filter ? .isSelected : [])
          }
        }
        .padding(.horizontal, 8)
      }
      GridFilterMessage(vm: vm, readMetadata: readMetadata, matchingCount: matchingCount)
        .padding(.horizontal, 8)
    }
    .modifier(GridFilterLoader(vm: vm, readMetadata: readMetadata))
  }
}

/// Reads the facts the query needs whenever the query, the listing or a
/// photo's identity changes.
struct GridFilterLoader: ViewModifier {
  let vm: BrowseViewModel
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata

  private var loadKey: String {
    "\(vm.query.isEmpty)-\(vm.gridFilterLoadRequest)-\(vm.listingGeneration)-\(vm.assets.count)-\(vm.gridFilterAssetIdentityGeneration)"
  }

  func body(content: Content) -> some View {
    content.task(id: loadKey) { await vm.loadGridFilter(read: readMetadata) }
  }
}

/// Why a filtered grid shows no photos: the facts are still being read, they
/// couldn't be read, or nothing matches.
struct GridFilterMessage: View {
  let vm: BrowseViewModel
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  let matchingCount: Int

  static func isNeeded(in vm: BrowseViewModel, matchingCount: Int) -> Bool {
    vm.gridFilterLoading || vm.gridFilterError != nil
      || hasNoMatch(in: vm, matchingCount: matchingCount)
  }

  private static func hasNoMatch(in vm: BrowseViewModel, matchingCount: Int) -> Bool {
    !vm.query.isEmpty && vm.gridFilterMetadata.count == vm.assets.count && matchingCount == 0
  }

  var body: some View {
    if vm.gridFilterLoading {
      ProgressView("Filtering photos…")
        .accessibilityIdentifier("grid-filter-loading")
    } else if let error = vm.gridFilterError {
      HStack {
        Text("Couldn’t read photo details: \(error.localizedDescription)")
        Button("Retry") { Task { await vm.loadGridFilter(read: readMetadata) } }
      }
      .font(.caption)
      .accessibilityIdentifier("grid-filter-error")
    } else if Self.hasNoMatch(in: vm, matchingCount: matchingCount) {
      Text("No matching photos")
        .font(.caption)
        .foregroundStyle(MapleTokens.textMuted)
        .accessibilityIdentifier("grid-filter-empty")
    }
  }
}

extension BrowseViewModel {
  fileprivate func loadGridFilter(
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async {
    if !query.isEmpty { gridFilterLoading = true }
    do {
      try await loadRemainingPhotoKitForFilter()
      try Task.checkCancellation()
      await loadGridFilterMetadata(read: read)
    } catch {
      guard !Task.isCancelled else { return }
      gridFilterLoading = false
      gridFilterError = error
    }
  }
}
