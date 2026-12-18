// MuiFilmPanel.swift — Maple UI Organisms · Inspectors & panels
// (unified-component-catalog.md §4.3). The film look picker (#2683): a
// scrolling row of category chips, the selected category's looks with
// "None" pinned first, and the host's controls underneath.
//
//   ┌────────────────────────────────────────────────┐
//   │ [Black & White] [Cinema Print] [Color Neg] ›    │  ← category chips
//   │  None                                           │
//   │  Agfa APX 100                               ✓   │  ← one category's
//   │  Agfa APX 25                                    │     looks
//   │  (the host's controls, such as Strength)        │
//   └────────────────────────────────────────────────┘
//
// One category at a time keeps the list short enough to scan. The compact
// arrangement turns the list into a row of cards, for a phone.

import SwiftUI

public struct MuiFilmCategory: Identifiable, Sendable {
  public let id: String
  public let label: String

  public init(id: String, label: String) {
    self.id = id
    self.label = label
  }
}

public struct MuiFilmLook: Identifiable, Sendable {
  public let id: String
  public let name: String

  public init(id: String, name: String) {
    self.id = id
    self.name = name
  }
}

/// The colours a host's theme may replace.
public struct MuiFilmPanelPalette: Sendable {
  let text: Color
  let label: Color
  let border: Color
  let card: Color

  public init(text: Color, label: Color, border: Color, card: Color) {
    self.text = text
    self.label = label
    self.border = border
    self.card = card
  }

  public static let tokens = MuiFilmPanelPalette(
    text: MuiTokens.textMain, label: MuiTokens.textMuted, border: MuiTokens.border,
    card: MuiTokens.surfaceAlt)
}

public struct MuiFilmPanel<Footer: View>: View {
  let categories: [MuiFilmCategory]
  let selectedCategoryId: String
  /// The selected category's looks.
  let looks: [MuiFilmLook]
  /// `nil` when no look is applied, which selects "None".
  let selectedLookId: String?
  let compact: Bool
  let palette: MuiFilmPanelPalette
  let identifier: String
  let onSelectCategory: (String) -> Void
  /// Given the look's id, or `nil` for "None".
  let onSelectLook: (String?) -> Void
  let footer: Footer

  public init(
    categories: [MuiFilmCategory], selectedCategoryId: String, looks: [MuiFilmLook],
    selectedLookId: String?, compact: Bool = false, palette: MuiFilmPanelPalette = .tokens,
    identifier: String = "film-section", onSelectCategory: @escaping (String) -> Void,
    onSelectLook: @escaping (String?) -> Void, @ViewBuilder footer: () -> Footer
  ) {
    self.categories = categories
    self.selectedCategoryId = selectedCategoryId
    self.looks = looks
    self.selectedLookId = selectedLookId
    self.compact = compact
    self.palette = palette
    self.identifier = identifier
    self.onSelectCategory = onSelectCategory
    self.onSelectLook = onSelectLook
    self.footer = footer()
  }

  /// The selected fills are the primary colour at these alphas (0x1A and
  /// 0x28 of 0xFF).
  private var rowFill: Color { MuiTokens.primary.opacity(26.0 / 255.0) }
  private var chipFill: Color { MuiTokens.primary.opacity(40.0 / 255.0) }

  public var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      if categories.count > 1 { categoryChipRow }
      if compact {
        lookStrip
      } else {
        lookList
      }
      footer
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier(identifier)
  }

  // MARK: - Category chips

  private var categoryChipRow: some View {
    ScrollView(.horizontal, showsIndicators: false) {
      HStack(spacing: 6) {
        ForEach(categories) { category in
          categoryChip(category)
        }
      }
      // Keeps the first/last chip's selection ring from clipping
      // against the scroll edge.
      .padding(.horizontal, 1)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("film-category-row")
  }

  private func categoryChip(_ category: MuiFilmCategory) -> some View {
    let isSelected = category.id == selectedCategoryId
    return Button {
      onSelectCategory(category.id)
    } label: {
      Text(category.label)
        .font(.system(size: 11, weight: isSelected ? .semibold : .medium))
        .foregroundStyle(isSelected ? MuiTokens.primary : palette.label)
        .lineLimit(1)
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(
          Capsule().fill(isSelected ? chipFill : Color.clear)
        )
        .overlay(
          Capsule().stroke(isSelected ? MuiTokens.primary : palette.border, lineWidth: 0.5)
        )
        .contentShape(Capsule())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(category.label)
    .accessibilityAddTraits(isSelected ? .isSelected : [])
    .accessibilityIdentifier("film-category-\(category.id)")
  }

  // MARK: - Look list

  private var lookList: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 2) {
        lookRow(title: "None", isSelected: selectedLookId == nil) { onSelectLook(nil) }
          .accessibilityIdentifier("film-look-none")
        ForEach(looks) { look in
          lookRow(title: look.name, isSelected: look.id == selectedLookId) {
            onSelectLook(look.id)
          }
          .accessibilityIdentifier("film-look-row-\(look.id)")
        }
      }
    }
    // A FIXED height rather than a ceiling: a host may nest this list in
    // its own vertical scroll, where a `maxHeight:` only caps an
    // already-resolved ideal size and can resolve smaller than one
    // category's rows need, clipping the tail with nothing left to scroll.
    // `.clipped()` backstops the boundary while a host settles its layout.
    .frame(height: 240)
    .clipped()
  }

  private func lookRow(title: String, isSelected: Bool, action: @escaping () -> Void) -> some View {
    Button(action: action) {
      HStack(spacing: MuiTokens.spacingSm) {
        Text(title)
          .font(.system(size: 12, weight: isSelected ? .semibold : .regular))
          .foregroundStyle(isSelected ? MuiTokens.primary : palette.text)
          .lineLimit(1)
        Spacer(minLength: MuiTokens.spacingXs)
        if isSelected {
          MuiIcon(name: "check", size: .xs)
            .font(.system(size: 10, weight: .semibold))
            .foregroundStyle(MuiTokens.primary)
        }
      }
      .padding(.horizontal, MuiTokens.spacingSm)
      .padding(.vertical, 6)
      .contentShape(Rectangle())
      .background(
        isSelected ? rowFill : Color.clear,
        in: RoundedRectangle(cornerRadius: MuiTokens.radiusSm, style: .continuous)
      )
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(title) film look")
    .accessibilityAddTraits(isSelected ? .isSelected : [])
  }

  // MARK: - Look strip (compact)

  private var lookStrip: some View {
    ScrollView(.horizontal, showsIndicators: false) {
      // Lazy so switching categories only realizes the cards on screen.
      LazyHStack(spacing: 6) {
        lookCard(title: "None", isSelected: selectedLookId == nil) { onSelectLook(nil) }
          .accessibilityIdentifier("film-look-none")
        ForEach(looks) { look in
          lookCard(title: look.name, isSelected: look.id == selectedLookId) {
            onSelectLook(look.id)
          }
          .accessibilityIdentifier("film-look-row-\(look.id)")
        }
      }
      .padding(.horizontal, 1)
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("film-look-strip")
  }

  private func lookCard(title: String, isSelected: Bool, action: @escaping () -> Void) -> some View {
    Button(action: action) {
      HStack(spacing: MuiTokens.spacingXs) {
        Text(title)
          .font(.system(size: 11, weight: isSelected ? .semibold : .medium))
          .foregroundStyle(isSelected ? MuiTokens.primary : palette.text)
          .lineLimit(1)
        if isSelected {
          MuiIcon(name: "check", size: .xs)
            .scaleEffect(9 / 14)
            .frame(width: 9, height: 9)
            .font(.system(size: 9, weight: .semibold))
            .foregroundStyle(MuiTokens.primary)
        }
      }
      .padding(.horizontal, 10)
      .padding(.vertical, 7)
      .frame(minWidth: 64)
      .contentShape(RoundedRectangle(cornerRadius: MuiTokens.radiusMd, style: .continuous))
      .background(
        isSelected ? chipFill : palette.card,
        in: RoundedRectangle(cornerRadius: MuiTokens.radiusMd, style: .continuous)
      )
      .overlay(
        RoundedRectangle(cornerRadius: MuiTokens.radiusMd, style: .continuous)
          .stroke(isSelected ? MuiTokens.primary : palette.border, lineWidth: 0.5)
      )
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(title) film look")
    .accessibilityAddTraits(isSelected ? .isSelected : [])
  }
}

#Preview("MuiFilmPanel") {
  struct Demo: View {
    @State private var category = "film"
    @State private var look: String? = "kodak"
    @State private var strength = 80.0
    let compact: Bool

    var body: some View {
      MuiFilmPanel(
        categories: [
          MuiFilmCategory(id: "film", label: "Film"), MuiFilmCategory(id: "slide", label: "Slide"),
        ],
        selectedCategoryId: category,
        looks: [
          MuiFilmLook(id: "kodak", name: "Kodak Gold"), MuiFilmLook(id: "portra", name: "Portra 400"),
        ],
        selectedLookId: look, compact: compact, onSelectCategory: { category = $0 },
        onSelectLook: { look = $0 }
      ) {
        MuiLivingSlider(label: "Strength", value: $strength, range: 0...100)
      }
      .frame(width: 280)
    }
  }
  return VStack(spacing: 16) {
    Demo(compact: false)
    Demo(compact: true)
  }
  .padding()
  .background(MuiTokens.bg)
}
