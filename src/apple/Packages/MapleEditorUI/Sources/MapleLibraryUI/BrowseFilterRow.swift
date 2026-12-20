import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Mac Browse filter row from the Transit browse design (#6699): a field
/// holding the query, then one chip per facet. A chip at rest is quiet text;
/// a set chip is a pill with its value and a ×. The query string is the only
/// state, so typing a token lights its chip and a chip writes its token.
struct BrowseFilterRow: View {
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  let matchingCount: Int
  let placeName: String
  let reload: (URL) -> Void
  @State private var text = ""
  @State private var openFacet: BrowseQuery.Facet?
  @FocusState private var isFieldFocused: Bool

  /// Facts are read only once something needs them: a query, an open menu
  /// that counts, or a sort by rating.
  private var loadKey: String? {
    guard !vm.query.isEmpty || openFacet != nil || vm.arrangementNeedsFacts else { return nil }
    return
      "\(vm.gridFilterLoadRequest)-\(vm.listingGeneration)-\(vm.assets.count)-\(vm.gridFilterAssetIdentityGeneration)"
  }

  var body: some View {
    let outcome = vm.queryOutcome(sessions: sessions)
    VStack(alignment: .leading, spacing: TransitTokens.space[1]) {
      HStack(spacing: TransitTokens.space[3]) {
        MuiSearchBar(value: $text, placeholder: "Filter \(placeName)", focus: $isFieldFocused)
          .frame(width: TransitTokens.space[5] * 8)
          .overlay(alignment: .trailing) {
            if text.isEmpty {
              Text("⌘F")
                .font(MuiTokens.transitFont(TransitTokens.Typography.value))
                .foregroundStyle(MuiTokens.textMain.opacity(TransitTokens.ink3))
                .padding(.trailing, TransitTokens.space[2])
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
          }
          .help("Filter (⌘F)")
          .background {
            Button("Filter") { isFieldFocused = true }
              .keyboardShortcut("f", modifiers: .command)
              .opacity(0)
              .accessibilityHidden(true)
          }
          .accessibilityIdentifier("browse-query-field")
        if vm.offersSearchScope {
          BrowseScopeChip(
            vm: vm, placeName: placeName, readMetadata: readMetadata, reload: reload)
        }
        Rectangle().fill(MuiTokens.border).frame(width: 1, height: TransitTokens.space[4])
        HStack(spacing: 0) {
          ForEach(BrowseQuery.Facet.allCases, id: \.self) { facet in
            chip(facet, outcome: outcome)
          }
        }
        Spacer(minLength: 0)
      }
      status
    }
    .padding(.horizontal, TransitTokens.space[5])
    .padding(.vertical, TransitTokens.space[2])
    .onAppear { text = vm.query }
    .onChange(of: vm.query) { _, query in
      if text != query { text = query }
    }
    .task(id: text) {
      guard text != vm.query else { return }
      try? await Task.sleep(for: .milliseconds(250))
      guard !Task.isCancelled else { return }
      vm.setQuery(text)
    }
    .task(id: loadKey) {
      guard loadKey != nil else { return }
      await loadFacts()
    }
  }

  @ViewBuilder
  private var status: some View {
    if !vm.query.isEmpty, vm.gridFilterLoading {
      Text("Filtering photos…")
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .accessibilityIdentifier("grid-filter-loading")
    } else if let error = vm.gridFilterError {
      HStack {
        Text("Couldn’t read photo details: \(error.localizedDescription)").lineLimit(1)
        Button("Retry") { Task { await loadFacts() } }
          .accessibilityIdentifier("grid-filter-retry")
      }
      .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMuted)
      .accessibilityIdentifier("grid-filter-error")
    }
  }

  private func chip(_ facet: BrowseQuery.Facet, outcome: BrowseQuery.Outcome) -> some View {
    let value = outcome.value(of: facet)
    let isOpen = Binding(
      get: { openFacet == facet },
      set: { openFacet = $0 ? facet : nil })
    return HStack(spacing: TransitTokens.space[1]) {
      Button {
        openFacet = facet
      } label: {
        HStack(spacing: TransitTokens.space[0]) {
          if let value {
            Text("\(BrowseFacetNames.title(facet)):")
              .foregroundStyle(MuiTokens.textMuted)
            Text(BrowseFacetNames.short(of: value, in: facet))
              .foregroundStyle(MuiTokens.textMain)
          } else {
            Text(BrowseFacetNames.title(facet)).foregroundStyle(MuiTokens.textMuted)
            MuiIcon(name: "expand_more", size: .xs).foregroundStyle(MuiTokens.textMuted)
          }
        }
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .frame(minHeight: TransitTokens.target)
        .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel(
        value.map {
          "\(BrowseFacetNames.title(facet)): \(BrowseFacetNames.name(of: $0, in: facet))"
        }
          ?? BrowseFacetNames.title(facet)
      )
      .accessibilityIdentifier("browse-facet-\(facet.rawValue)")
      .popover(isPresented: isOpen, arrowEdge: .bottom) {
        BrowseFacetMenu(vm: vm, sessions: sessions, facet: facet, current: value) { picked in
          openFacet = nil
          vm.setQueryFacet(facet, to: picked)
        }
      }
      if value != nil {
        Button {
          vm.setQueryFacet(facet, to: nil)
        } label: {
          MuiIcon(name: "close", size: .xs).foregroundStyle(MuiTokens.textMuted)
            .frame(width: TransitTokens.space[4], height: TransitTokens.target)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Clear \(BrowseFacetNames.title(facet))")
        .accessibilityIdentifier("browse-facet-\(facet.rawValue)-clear")
      }
    }
    .padding(.horizontal, TransitTokens.space[3])
    .background {
      if value != nil {
        Capsule().strokeBorder(MuiTokens.primary, lineWidth: 1)
          .padding(.vertical, TransitTokens.space[1] / 2 + TransitTokens.space[0])
      }
    }
  }

  @MainActor
  private func loadFacts() async {
    do {
      try await vm.loadRemainingPhotoKitForFilter()
      try Task.checkCancellation()
      await vm.loadGridFilterMetadata(forCounts: true, read: readMetadata)
    } catch {
      guard !Task.isCancelled else { return }
      vm.gridFilterLoading = false
      vm.gridFilterError = error
    }
  }
}

/// One facet's menu: its name in caps, then each value with how many photos
/// it would show; the current value carries a maple dot. Counted when shown.
private struct BrowseFacetMenu: View {
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let facet: BrowseQuery.Facet
  let current: String?
  let picked: (String?) -> Void

  var body: some View {
    let counts = vm.queryOutcome(sessions: sessions, withCounts: true).counts(of: facet)
    VStack(alignment: .leading, spacing: 0) {
      Text(BrowseFacetNames.title(facet).uppercased())
        .font(MuiTokens.transitFont(TransitTokens.Typography.caps))
        .tracking(TransitTokens.Typography.caps.tracking * TransitTokens.Typography.caps.size)
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, TransitTokens.space[3])
        .padding(.bottom, TransitTokens.space[1])
      if vm.gridFilterLoading || vm.gridFilterMetadata.count != vm.assets.count {
        Text("Counting…")
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .padding(.horizontal, TransitTokens.space[3])
          .accessibilityIdentifier("browse-facet-counting")
      } else {
        ForEach(counts, id: \.value) { count in
          entry(count)
        }
      }
    }
    .padding(.vertical, TransitTokens.space[3])
    .frame(minWidth: TransitTokens.space[7] * 3)
    .background(MuiTokens.surface)
  }

  private func entry(_ row: BrowseQuery.Count) -> some View {
    let isCurrent = (current ?? "any").lowercased() == row.value.lowercased()
    let name = BrowseFacetNames.name(of: row.value, in: facet)
    return Button {
      picked(row.value == "any" ? nil : row.value)
    } label: {
      HStack {
        Text(name)
          .font(MuiTokens.transitFont(TransitTokens.Typography.body))
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: TransitTokens.space[4])
        Text("\(row.count)")
          .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .monospacedDigit()
        Circle().fill(isCurrent ? MuiTokens.marker : .clear)
          .frame(width: TransitTokens.space[1] - 2, height: TransitTokens.space[1] - 2)
      }
      .padding(.horizontal, TransitTokens.space[3])
      .frame(minHeight: TransitTokens.target)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(name), \(row.count) \(row.count == 1 ? "photo" : "photos")")
    .accessibilityAddTraits(isCurrent ? .isSelected : [])
    .accessibilityIdentifier("browse-facet-\(facet.rawValue)-\(row.value)")
  }
}

/// The words the chips and menus use for each facet and value.
enum BrowseFacetNames {
  static func title(_ facet: BrowseQuery.Facet) -> String {
    switch facet {
    case .rating: "Rating"
    case .flag: "Flag"
    case .label: "Label"
    case .kind: "Kind"
    case .edited: "Edits"
    case .camera: "Camera"
    }
  }

  /// The value as a set chip shows it: a rating floor reads "3+".
  static func short(of value: String, in facet: BrowseQuery.Facet) -> String {
    switch (facet, value.lowercased()) {
    case (.rating, "none"): "None"
    case (.rating, "5"): "5"
    case (.rating, let stars): "\(stars)+"
    default: name(of: value, in: facet)
    }
  }

  /// A menu value as words; a camera keeps its own spelling.
  static func name(of value: String, in facet: BrowseQuery.Facet) -> String {
    switch (facet, value.lowercased()) {
    case (.rating, "any"): "Any rating"
    case (.rating, "none"): "No rating"
    case (.rating, "1"): "1 star and up"
    case (.rating, "5"): "5 stars"
    case (.rating, let stars): "\(stars) stars and up"
    case (.flag, "any"): "Any flag"
    case (.flag, "pick"): "Picks"
    case (.flag, "reject"): "Rejected"
    case (.flag, "none"): "Unflagged"
    case (.label, "any"): "Any label"
    case (.label, let label): label.capitalized
    case (.kind, "any"): "Any kind"
    case (.kind, "raw"): "RAW"
    case (.kind, "pair"): "RAW + JPEG"
    case (.kind, "heic"): "HEIC"
    case (.kind, "jpeg"): "JPEG"
    case (.edited, "any"): "Edited or not"
    case (.edited, "yes"): "Edited"
    case (.edited, "no"): "Not edited"
    case (.camera, "any"): "Any camera"
    default: value
    }
  }
}

extension BrowseGrid {
  /// Reloads `folder` through the host's navigation, so its caches and open
  /// sessions follow a scope change; a grid with no host reloads itself.
  func reloadFolder(_ folder: URL) {
    if let onNavigateFolder {
      onNavigateFolder(folder)
    } else {
      Task { await vm.loadFolder(url: folder) }
    }
  }

  /// The Mac title row's filter row where the design has one; elsewhere the
  /// Show-row chips.
  @ViewBuilder
  func filterControls(
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata,
    matchingCount: Int, axis: Axis
  ) -> some View {
    #if os(macOS)
      if header != nil {
        BrowseFilterRow(
          vm: vm, sessions: sessions, readMetadata: read, matchingCount: matchingCount,
          placeName: header?.title ?? "this folder", reload: reloadFolder
        )
        .background(MuiTokens.bg.padding(.vertical, -TransitTokens.space[1]))
      } else {
        GridFilterBar(vm: vm, readMetadata: read, matchingCount: matchingCount, axis: axis)
      }
    #else
      GridFilterBar(vm: vm, readMetadata: read, matchingCount: matchingCount, axis: axis)
    #endif
  }
}
