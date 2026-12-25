// Simulations and legacy LUTs share the film panel and preserve separate sidecar IDs.
import MapleRender
import MapleTheme
import MapleUI
import SwiftUI

// MARK: - EditorFilmLooks

public struct EditorFilmLooks: View {
  @Bindable var state: EditorState

  public init(state: EditorState) {
    self.state = state
  }

  /// Compact width (iPhone) swaps the vertical look list for
  /// the panel's horizontal card row — see the file header note.
  @Environment(\.mapleLayout) private var layout

  private static func rows(_ entries: [FilmLookEntry]) -> [MuiFilmLook] {
    entries.map { MuiFilmLook(id: $0.id, name: $0.name) }
  }

  private static let looksByCategory = Dictionary(grouping: FilmCatalog.all, by: \.category)
    .mapValues { rows($0) }
  private static let simulations = rows(FilmCatalog.simulations)
  private static let featured = rows(
    FilmCatalog.featuredIDs.compactMap { id in
      FilmCatalog.all.first { $0.id == id }
    })
  private static let legacy = FilmCategory.allCases.map {
    MuiFilmCategory(id: $0.rawValue, label: "Legacy · " + categoryDisplayName($0))
  }
  private static let rawCategories =
    [MuiFilmCategory(id: "featured", label: "Simulations")] + legacy
  private static let rasterCategories =
    [MuiFilmCategory(id: "featured", label: "Featured")] + legacy
  @AppStorage(LegacyFilmPreference.defaultsKey)
  private var showLegacy = LegacyFilmPreference.defaultValue
  @State private var selectedCategory = "featured"

  private var visibleLooks: [MuiFilmLook] {
    guard showLegacy, let category = FilmCategory(rawValue: selectedCategory) else {
      return state.session.asset.isRaw ? Self.simulations : Self.featured
    }
    return Self.looksByCategory[category] ?? []
  }

  private var visibleCategories: [MuiFilmCategory] {
    let all = state.session.asset.isRaw ? Self.rawCategories : Self.rasterCategories
    return showLegacy ? all : [all[0]]
  }

  private static let names = Dictionary(
    uniqueKeysWithValues: FilmCatalog.all.map { ($0.id, $0.name) })

  private var hiddenSelectionName: String? {
    guard !showLegacy, state.session.asset.isRaw || !FilmCatalog.featuredIDs.contains(activeLookId)
    else { return nil }
    return Self.names[activeLookId]
  }

  private var activeLookId: String { state.session.model.filmLook }
  private var isLookActive: Bool { !activeLookId.isEmpty }

  static let palette = MuiFilmPanelPalette(
    text: ProTokens.text, label: ProTokens.textMuted, border: ProTokens.border,
    card: ProTokens.panel)

  public var body: some View {
    MuiFilmPanel(
      categories: visibleCategories,
      selectedCategoryId: showLegacy ? selectedCategory : "featured",
      looks: visibleLooks,
      selectedLookId: isLookActive ? activeLookId : nil,
      compact: layout == .phone,
      palette: Self.palette,
      identifier: "editor-film-section",
      onSelectCategory: { id in
        selectedCategory = id
      },
      onSelectLook: { id in
        if let id { selectLook(id) } else { clearLook() }
      }
    ) {
      if let name = hiddenSelectionName {
        Text("Applied · " + name).font(.caption).foregroundStyle(.secondary)
      }
      if isLookActive {
        slider(Tool.filmLook.subParams[0], identifier: "slider-film-strength")
        if state.session.asset.isRaw && FilmCatalog.simulationCode(activeLookId) != 0 {
          slider(Tool.filmLook.subParams[1], identifier: "slider-film-grain")
        }
      }
    }
    .onChange(of: state.session.asset.id, initial: true) { _, _ in
      revealSelection()
    }
    .onChange(of: showLegacy) { _, _ in revealSelection() }
    .onChange(of: activeLookId) { _, id in
      if !id.isEmpty { revealSelection() }
    }
  }

  private func revealSelection() {
    if !state.session.asset.isRaw && FilmCatalog.featuredIDs.contains(activeLookId) {
      selectedCategory = "featured"
    } else {
      selectedCategory =
        FilmCatalog.all.first { $0.id == activeLookId }?.category.rawValue ?? "featured"
    }
  }

  static func categoryDisplayName(_ category: FilmCategory) -> String {
    switch category {
    case .blackWhite: return "Black & White"
    case .cinemaPrint: return "Cinema Print"
    case .colorNegative: return "Color Negative"
    case .consumerVintage: return "Consumer & Vintage"
    case .instant: return "Instant"
    case .slide: return "Slide"
    }
  }

  // MARK: - Strength slider

  private func slider(_ sub: ToolSubParam, identifier: String) -> some View {
    EditorSlider(
      label: sub.label,
      value: Binding(
        get: { state.session.model[keyPath: sub.keyPath] },
        set: { newValue in
          if state.armedSubParamId != sub.id {
            state.arm(subParamId: sub.id)
          }
          state.setArmedDisplayValue(newValue)
        }
      ),
      range: sub.range,
      isBipolar: false,
      defaultValue: sub.defaultDisplayValue,
      onEditingChanged: { editing in
        if editing {
          state.beginSliderInteraction(tool: .filmLook, subParamID: sub.id)
        } else {
          state.endGesture()
        }
      }
    )
    .accessibilityIdentifier(identifier)
  }

  // MARK: - Writes

  /// Selecting a look is a discrete pick, not a continuous drag, so it
  /// commits its own undo boundary before the write — the same shape
  /// `EditorState.setBlackWhite` uses for its on/off toggle.
  private func selectLook(_ id: String) {
    let alreadySelected = id == activeLookId
    guard !alreadySelected else { return }
    state.commit()
    state.session.model.filmLook = id
    state.session.endEdit()
  }

  private func clearLook() {
    guard isLookActive else { return }
    state.commit()
    state.session.model.filmLook = ""
    state.session.endEdit()
  }
}

// MARK: - Preview

#if DEBUG
  #Preview("EditorFilmLooks") {
    let state = EditorState(session: EditSession.preview())
    return EditorFilmLooks(state: state)
      .frame(width: 320)
      .padding()
      .background(ProTokens.bg)
  }
#endif
