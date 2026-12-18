import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Mac Browse filter row from the Airport browse design (#6699): a field
/// holding the query, then one chip per facet. A chip at rest is quiet text;
/// a set chip is a pill with its value and a ×. The query string is the only
/// state, so typing a token lights its chip and a chip writes its token.
struct BrowseFilterRow: View {
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let readMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  let matchingCount: Int
  let placeName: String
  @State private var text = ""
  @State private var openFacet: BrowseQuery.Facet?

  private var loadKey: String {
    "\(vm.listingGeneration)-\(vm.assets.count)-\(vm.gridFilterAssetIdentityGeneration)"
  }

  var body: some View {
    let outcome = vm.queryOutcome(sessions: sessions)
    VStack(alignment: .leading, spacing: AirportTokens.space[1]) {
      HStack(spacing: AirportTokens.space[3]) {
        MuiSearchBar(value: $text, placeholder: "Filter \(placeName)")
          .frame(width: 250)
          .accessibilityIdentifier("browse-query-field")
        Rectangle().fill(MuiTokens.border).frame(width: 1, height: 20)
        HStack(spacing: AirportTokens.space[1]) {
          ForEach(BrowseQuery.Facet.allCases, id: \.self) { facet in
            chip(facet, outcome: outcome)
          }
        }
        Spacer(minLength: 0)
      }
      status
    }
    .padding(.horizontal, AirportTokens.space[5])
    .padding(.vertical, AirportTokens.space[2])
    .onAppear { text = vm.query }
    .onChange(of: vm.query) { _, query in
      if text != query { text = query }
    }
    .onChange(of: text) { _, typed in vm.setQuery(typed) }
    .task(id: loadKey) { await loadFacts() }
  }

  @ViewBuilder
  private var status: some View {
    if !vm.query.isEmpty, vm.gridFilterLoading {
      Text("Filtering photos…")
        .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .accessibilityIdentifier("grid-filter-loading")
    } else if let error = vm.gridFilterError {
      HStack {
        Text("Couldn’t read photo ratings: \(error.localizedDescription)").lineLimit(1)
        Button("Retry") { Task { await loadFacts() } }
      }
      .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
      .foregroundStyle(MuiTokens.textMuted)
      .accessibilityIdentifier("grid-filter-error")
    } else if !vm.query.isEmpty, matchingCount == 0, !vm.assets.isEmpty {
      HStack(spacing: AirportTokens.space[2]) {
        Text("Nothing here matches")
          .foregroundStyle(MuiTokens.textMuted)
        Button("Clear the filter") { vm.setQuery("") }
          .buttonStyle(.plain)
          .foregroundStyle(MuiTokens.textMain)
          .accessibilityIdentifier("browse-query-clear")
      }
      .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
      .accessibilityIdentifier("grid-filter-empty")
    }
  }

  private func chip(_ facet: BrowseQuery.Facet, outcome: BrowseQuery.Outcome) -> some View {
    let value = outcome.value(of: facet)
    let isOpen = Binding(
      get: { openFacet == facet },
      set: { openFacet = $0 ? facet : nil })
    return HStack(spacing: AirportTokens.space[1]) {
      Button {
        openFacet = facet
      } label: {
        HStack(spacing: 4) {
          if let value {
            Text("\(BrowseFacetNames.title(facet)):")
              .foregroundStyle(MuiTokens.textMuted)
            Text(BrowseFacetNames.short(of: value, in: facet, counts: outcome.counts(of: facet)))
              .foregroundStyle(MuiTokens.textMain)
          } else {
            Text(BrowseFacetNames.title(facet)).foregroundStyle(MuiTokens.textMuted)
            MuiIcon(name: "expand_more", size: .xs).foregroundStyle(MuiTokens.textMuted)
          }
        }
        .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
        .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel(
        value.map {
          "\(BrowseFacetNames.title(facet)): "
            + BrowseFacetNames.name(of: $0, in: facet, counts: outcome.counts(of: facet))
        } ?? BrowseFacetNames.title(facet)
      )
      .accessibilityIdentifier("browse-facet-\(facet.rawValue)")
      .popover(isPresented: isOpen, arrowEdge: .bottom) {
        BrowseFacetMenu(facet: facet, current: value, counts: outcome.counts(of: facet)) {
          picked in
          openFacet = nil
          vm.setQueryFacet(facet, to: picked)
        }
      }
      if value != nil {
        Button {
          vm.setQueryFacet(facet, to: nil)
        } label: {
          MuiIcon(name: "close", size: .xs).foregroundStyle(MuiTokens.textMuted)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Clear \(BrowseFacetNames.title(facet))")
        .accessibilityIdentifier("browse-facet-\(facet.rawValue)-clear")
      }
    }
    .padding(.horizontal, AirportTokens.space[3])
    .frame(minHeight: 32)
    .overlay {
      if value != nil {
        Capsule().strokeBorder(MuiTokens.primary, lineWidth: 1)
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
/// it would show; the current value carries a maple dot.
private struct BrowseFacetMenu: View {
  let facet: BrowseQuery.Facet
  let current: String?
  let counts: [BrowseQuery.Count]
  let picked: (String?) -> Void

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      Text(BrowseFacetNames.title(facet).uppercased())
        .font(MuiTokens.airportFont(AirportTokens.Typography.caps))
        .tracking(AirportTokens.Typography.caps.tracking * AirportTokens.Typography.caps.size)
        .foregroundStyle(MuiTokens.textMuted)
        .padding(.horizontal, AirportTokens.space[3])
        .padding(.bottom, AirportTokens.space[1])
      ForEach(counts, id: \.value) { count in
        entry(count)
      }
    }
    .padding(.vertical, AirportTokens.space[3])
    .frame(minWidth: 220)
    .background(MuiTokens.surface)
  }

  private func entry(_ row: BrowseQuery.Count) -> some View {
    let isCurrent = (current ?? "any") == row.value.lowercased()
    return Button {
      picked(row.value == "any" ? nil : row.value)
    } label: {
      HStack {
        Text(BrowseFacetNames.name(of: row.value, in: facet, counts: counts))
          .font(MuiTokens.airportFont(AirportTokens.Typography.body))
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: AirportTokens.space[4])
        Text("\(row.count)")
          .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
          .foregroundStyle(MuiTokens.textMuted)
          .monospacedDigit()
        Circle().fill(isCurrent ? MuiTokens.marker : .clear).frame(width: 6, height: 6)
      }
      .padding(.horizontal, AirportTokens.space[3])
      .frame(minHeight: 36)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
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
  static func short(
    of value: String, in facet: BrowseQuery.Facet, counts: [BrowseQuery.Count]
  ) -> String {
    switch (facet, value) {
    case (.rating, "none"): "None"
    case (.rating, "5"): "5"
    case (.rating, let stars): "\(stars)+"
    default: name(of: value, in: facet, counts: counts)
    }
  }

  static func name(
    of value: String, in facet: BrowseQuery.Facet, counts: [BrowseQuery.Count]
  ) -> String {
    switch (facet, value) {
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
    case (.camera, let camera):
      counts.first { $0.value.lowercased() == camera.lowercased() }?.value ?? camera
    default: value
    }
  }
}

extension BrowseGrid {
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
          placeName: header?.title ?? "this folder"
        )
        .background(MuiTokens.bg.padding(.vertical, -AirportTokens.space[1]))
      } else {
        GridFilterBar(vm: vm, readMetadata: read, matchingCount: matchingCount, axis: axis)
      }
    #else
      GridFilterBar(vm: vm, readMetadata: read, matchingCount: matchingCount, axis: axis)
    #endif
  }
}
