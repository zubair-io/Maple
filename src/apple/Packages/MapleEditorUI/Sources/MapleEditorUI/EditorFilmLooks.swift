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

  /// `FilmCatalog.all` grouped by category. Built once — the catalog is a
  /// static generated table, not session state.
  private static let looksByCategory: [FilmCategory: [FilmLookEntry]] =
    Dictionary(grouping: FilmCatalog.all, by: \.category)

  private static let featured = FilmCatalog.featuredIDs.compactMap { id in
    FilmCatalog.all.first { $0.id == id }
  }
  @State private var selectedCategory = "featured"

  private var categories: [MuiFilmCategory] {
    [MuiFilmCategory(id: "featured", label: state.session.asset.isRaw ? "Simulations" : "Featured")]
      + FilmCategory.allCases.map {
        MuiFilmCategory(id: $0.rawValue, label: "Legacy · " + Self.categoryDisplayName($0))
      }
  }

  private var visibleLooks: [FilmLookEntry] {
    guard let category = FilmCategory(rawValue: selectedCategory) else {
      return state.session.asset.isRaw ? FilmCatalog.simulations : Self.featured
    }
    return Self.looksByCategory[category] ?? []
  }

  private var activeLookId: String { state.session.model.filmLook }
  private var isLookActive: Bool { !activeLookId.isEmpty }

  static let palette = MuiFilmPanelPalette(
    text: ProTokens.text, label: ProTokens.textMuted, border: ProTokens.border,
    card: ProTokens.panel)

  public var body: some View {
    MuiFilmPanel(
      categories: categories,
      selectedCategoryId: selectedCategory,
      looks: visibleLooks.map {
        MuiFilmLook(id: $0.id, name: $0.name)
      },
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
    .onChange(of: activeLookId) { _, id in
      if !id.isEmpty && !visibleLooks.contains(where: { $0.id == id }) { revealSelection() }
    }
  }

  private func revealSelection() {
    if !state.session.asset.isRaw && FilmCatalog.featuredIDs.contains(activeLookId) {
      selectedCategory = "featured"
    } else {
      selectedCategory = FilmCatalog.all.first { $0.id == activeLookId }?.category.rawValue ?? "featured"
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
  }

  private func clearLook() {
    guard isLookActive else { return }
    state.commit()
    state.session.model.filmLook = ""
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
