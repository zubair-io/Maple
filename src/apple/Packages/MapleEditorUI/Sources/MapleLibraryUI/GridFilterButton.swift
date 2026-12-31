import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The filters and Select in one button that floats at the top left of the
/// photos (#6904). Its menu opens over them and it takes no row of its own.
struct GridFilterButton: View {
  let vm: BrowseViewModel
  @State private var isOpen = false
  @State private var opensTyping = false
  @State private var afterMenu: (() -> Void)?

  static let margin = TransitTokens.space[1]
  /// The square the button and its margins cover.
  static let room = TransitTokens.target + margin * 2

  /// "Filter, Picks, beach": what is on while the menu is closed.
  static func label(for query: String) -> String {
    let text = BrowseQuery.text(in: query)
    return
      (["Filter"] + BrowseQuery.choices(in: query).map(\.title) + (text.isEmpty ? [] : [text]))
      .joined(separator: ", ")
  }

  var body: some View {
    let isOn = !vm.query.isEmpty
    Button {
      isOpen = true
    } label: {
      MuiIcon(name: "filter_list", size: .md, color: isOn ? MuiTokens.primary : MuiTokens.textMain)
        .frame(width: TransitTokens.target, height: TransitTokens.target)
        .background { plate(isOn: isOn) }
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(Self.label(for: vm.query))
    .accessibilityAddTraits(isOn ? .isSelected : [])
    .accessibilityIdentifier("grid-filter-button")
    .popover(isPresented: $isOpen, arrowEdge: .underAnchor) {
      GridFilterMenu(vm: vm, opensTyping: opensTyping) { action in
        afterMenu = action
        isOpen = false
      }
      .presentationCompactAdaptation(.popover)
      .onDisappear {
        opensTyping = false
        afterMenu?()
        afterMenu = nil
      }
    }
    .background {
      Button("Filter") {
        opensTyping = true
        isOpen = true
      }
      .keyboardShortcut("f", modifiers: .command)
      .opacity(0)
      .accessibilityHidden(true)
    }
  }

  /// The floating bar's shape on a neutral ground: the bar's own is warm in
  /// light, and here warm means a filter is on.
  private func plate(isOn: Bool) -> some View {
    let shape = RoundedRectangle(cornerRadius: TransitTokens.space[0])
    return
      shape
      .fill(MuiTokens.surface)
      .overlay { shape.fill(MuiTokens.primary.opacity(isOn ? 0.16 : 0)) }
      .overlay { shape.strokeBorder(isOn ? MuiTokens.primary : MuiTokens.borderHi, lineWidth: 1) }
      .shadow(color: MuiTokens.overPhotoPlate, radius: TransitTokens.space[0], y: 1)
  }
}

/// The text filter, the presets with the current one marked, and Select.
private struct GridFilterMenu: View {
  let vm: BrowseViewModel
  /// Opened from the keyboard, the menu starts in its text field.
  let opensTyping: Bool
  /// Closes the menu; the action runs once it is gone.
  let close: (@escaping () -> Void) -> Void
  @State private var filter = BrowseFilterState(keepsChoices: true)
  @FocusState private var isFieldFocused: Bool

  var body: some View {
    let choices = BrowseQuery.choices(in: vm.query)
    VStack(alignment: .leading, spacing: 0) {
      BrowseFilterField(vm: vm, state: filter, isFocused: $isFieldFocused, showsKeys: false)
        .padding(.horizontal, TransitTokens.space[3])
        .padding(.bottom, TransitTokens.space[1])
      ForEach(GridFilter.allCases, id: \.self) { choice in
        BrowseMenuButton(
          name: choice.title,
          isCurrent: choice == .all ? choices.isEmpty : choices.contains(choice)
        ) {
          // Text typed a moment ago may not be in the query yet.
          vm.setQuery(BrowseQuery.choosing(choice, in: filter.typed(in: vm.query)))
        }
        .accessibilityIdentifier("grid-filter-\(choice.rawValue)")
      }
      if !vm.isSelecting {
        BrowseMenuDivider()
        BrowseMenuButton(name: "Select photos", icon: "check_circle") {
          close { vm.enterSelectMode() }
        }
        .accessibilityIdentifier("multi-select-toggle")
      }
    }
    .padding(.vertical, TransitTokens.space[3])
    .scrollsAsMenu()
    .frame(width: TransitTokens.space[7] * 3 + TransitTokens.space[8])
    .background(MuiTokens.surface)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("grid-filter-menu")
    .onAppear { isFieldFocused = opensTyping }
    .onDisappear {
      if filter.text != filter.applied { filter.apply(to: vm) }
    }
  }
}
