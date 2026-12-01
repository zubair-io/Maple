// EditorFilmLooks.swift — the Film tool surface bound to the edit (#2683).
// The picker itself is Maple UI's (`MuiFilmPanel`).
//
// Replaces the group's living-slider stack while the Film tool is armed,
// the same swap-in-a-custom-surface pattern `ToneCurveSection` (#367) and
// `EditorHslMixer` (#274) use — and for the same structural reason: the
// catalog pick (`AdjustmentModel.filmLook`) is a string id chosen from a
// list, not a scalar, so `ToolValueMapping.displayRange` is nil for
// `.filmLook` and this IS its control surface.
//
//   ┌────────────────────────────────────────────────┐
//   │ [Black & White] [Cinema Print] [Color Neg] ›    │  ← category chips
//   ├────────────────────────────────────────────────┤
//   │  None                                       ✓   │  ← clears the look,
//   │  Agfa APX 100                                   │     pinned above the
//   │  Agfa APX 25                                    │     SELECTED
//   │  …                                              │     category's looks
//   ├────────────────────────────────────────────────┤
//   │  Strength      ──────────●───────────    100    │  ← only while a
//   └────────────────────────────────────────────────┘     look is active
//
// One category's looks (~10-20 rows) at a time, not all six stacked into a
// single ~600-row scroll (round-2 live feedback: the flat scroll was too
// long to navigate). The chip row lets the user switch categories; the list
// below shows only the selected one. `FilmCatalog.all` (generated from
// `raw-core`'s `FILM_CATALOG`) is grouped by `FilmCategory`; the chip row
// walks `FilmCategory.allCases` declaration order so the six chips always
// present in the same order. Picking a look is a discrete action — like the
// Black & White toggle in `EditorState.setBlackWhite` — so it commits its
// own undo boundary before the write, not a continuous drag. Strength IS a
// continuous scalar, so it is declared as `Tool.filmLook`'s one sub-param
// and rides the ordinary sub-param value pipe (`arm(subParamId:)` +
// `setArmedDisplayValue`), the same shape `ToneCurveSection`'s region
// sliders use.
//
// The category chip row is horizontally scrollable (six chips don't all fit
// the 300pt panel width) — it rides inside `StackedAdjustmentsPanel`, which
// reports its own frame as a wheel-exclusion region to `CanvasZoomHost`
// (#2683 round 2, Bug A fix): that exclusion covers the WHOLE panel, not
// just the look list, so trackpad scroll over the chip row reaches its
// `ScrollView` the same way it reaches the look list below, instead of
// hijacking the armed tool's wheel-nudge or the canvas zoom.
//
// The Angular twin owns its own `film-section.component.ts` (epic #2683
// Task 12); both read the same generated `FilmCatalog` / `filmLook` field
// so the two pickers can't drift on which looks exist.
//
// Compact layouts use the panel's horizontal cards so the catalog fits
// the same stacked inspector above a horizontal tool dock (#3252).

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

  /// Film's one sub-param — declared on `Tool.filmLook` so its slider
  /// shares the ordinary arm/write/undo pipe every other tool's does.
  private static let strengthSub = Tool.filmLook.subParams[0]

  /// The category chip row's current selection. Local UI state, not part
  /// of the edit model — `.onAppear` (re-)derives it from the ACTIVE
  /// look's category each time the panel mounts (arming Film re-mounts
  /// `EditorFilmLooks`, per `StackedAdjustmentsPanel`'s tool-swap branches), so
  /// switching tools away and back to Film always lands the chip row on
  /// whichever category the current look actually belongs to, rather than
  /// remembering a stale in-session pick.
  @State private var selectedCategory: FilmCategory = FilmCategory.allCases.first ?? .blackWhite

  private var activeLookId: String { state.session.model.filmLook }
  private var isLookActive: Bool { !activeLookId.isEmpty }

  static let palette = MuiFilmPanelPalette(
    text: ProTokens.text, label: ProTokens.textMuted, border: ProTokens.border,
    card: ProTokens.panel)

  public var body: some View {
    MuiFilmPanel(
      categories: FilmCategory.allCases.map {
        MuiFilmCategory(id: $0.rawValue, label: Self.categoryDisplayName($0))
      },
      selectedCategoryId: selectedCategory.rawValue,
      looks: (Self.looksByCategory[selectedCategory] ?? []).map {
        MuiFilmLook(id: $0.id, name: $0.name)
      },
      selectedLookId: isLookActive ? activeLookId : nil,
      compact: layout == .phone,
      palette: Self.palette,
      identifier: "editor-film-section",
      onSelectCategory: { id in
        if let category = FilmCategory(rawValue: id) { selectedCategory = category }
      },
      onSelectLook: { id in
        if let id { selectLook(id) } else { clearLook() }
      }
    ) {
      if isLookActive {
        strengthSlider
      }
    }
    .onAppear {
      selectedCategory = Self.defaultCategory(forActiveLookId: activeLookId)
    }
  }

  private static func defaultCategory(forActiveLookId lookId: String) -> FilmCategory {
    FilmCatalog.all.first(where: { $0.id == lookId })?.category
      ?? FilmCategory.allCases.first
      ?? .blackWhite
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

  private var strengthSlider: some View {
    EditorSlider(
      label: Self.strengthSub.label,
      value: Binding(
        get: { state.session.model[keyPath: Self.strengthSub.keyPath] },
        set: { newValue in
          if state.armedSubParamId != Self.strengthSub.id {
            state.arm(subParamId: Self.strengthSub.id)
          }
          state.setArmedDisplayValue(newValue)
        }
      ),
      range: Self.strengthSub.range,
      isBipolar: false,
      defaultValue: Self.strengthSub.defaultDisplayValue,
      onEditingChanged: { editing in
        if editing {
          state.beginSliderInteraction(tool: .filmLook, subParamID: Self.strengthSub.id)
        } else {
          state.endGesture()
        }
      }
    )
    .accessibilityIdentifier("slider-film-strength")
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
