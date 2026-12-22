import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Mac Browse title row from the Transit browse design (#6699): the
/// place's name as the screen's one signpost, what it holds in quiet ink
/// beside it, and the browse actions as round buttons on the trailing edge.
struct BrowseSignpost: View {
  let model: BrowseHeaderModel
  let vm: BrowseViewModel
  let shownCount: Int
  @State private var isViewMenuOpen = false

  var body: some View {
    HStack(alignment: .firstTextBaseline, spacing: 12) {
      Text(model.title)
        .font(MuiTokens.transitFont(TransitTokens.Typography.displayS))
        .tracking(
          TransitTokens.Typography.displayS.tracking * TransitTokens.Typography.displayS.size
        )
        .foregroundStyle(MuiTokens.textMain)
        .lineLimit(1)
        .truncationMode(.middle)
        .layoutPriority(1)
        .accessibilityAddTraits(.isHeader)
        .accessibilityIdentifier("browse-title")
      Text(vm.summaryLine(shownCount: shownCount))
        .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .lineLimit(1)
        .accessibilityIdentifier("browse-summary")
      Spacer(minLength: 24)
      actions
        .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 6 }
    }
    .padding(.bottom, TransitTokens.space[2])
    .overlay(alignment: .bottom) {
      Rectangle().fill(MuiTokens.border).frame(height: 1)
    }
    .padding(.horizontal, TransitTokens.space[5])
    .padding(.top, TransitTokens.space[3])
    .padding(.bottom, TransitTokens.space[2])
    .background(MuiTokens.bg)
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("browse-header")
  }

  private var actions: some View {
    HStack(spacing: 4) {
      roundButton(
        icon: "check",
        label: vm.isSelecting ? "Stop selecting" : "Select",
        id: "multi-select-toggle",
        isOn: vm.isSelecting
      ) { vm.isSelecting ? vm.exitSelectMode() : vm.enterSelectMode() }
      if let mode = model.displayMode {
        Button {
          isViewMenuOpen = true
        } label: {
          roundIcon(vm.arrangesGrid && vm.arrangement.layout == .list ? "view_list" : "grid_view")
        }
        .buttonStyle(.plain)
        .accessibilityLabel("View")
        .accessibilityValue(vm.arrangesGrid && vm.arrangement.layout == .list ? "List" : "Grid")
        .accessibilityIdentifier("browse-view-menu")
        .popover(isPresented: $isViewMenuOpen, arrowEdge: .bottom) {
          BrowseViewMenu(vm: vm, displayMode: mode, placeName: model.title)
        }
      }
      if let onSettings = model.onSettings {
        Menu {
          Button("Settings…", action: onSettings)
        } label: {
          roundIcon("more_horiz")
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel("More")
        .accessibilityIdentifier("browse-more-menu")
      }
    }
  }

  private func roundButton(
    icon: String, label: String, id: String, isOn: Bool, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      roundIcon(icon)
        .background(Circle().fill(MuiTokens.textMain.opacity(isOn ? 0.12 : 0)))
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityAddTraits(isOn ? .isSelected : [])
    .accessibilityIdentifier(id)
  }

  private func roundIcon(_ name: String) -> some View {
    MuiIcon(name: name, size: .md)
      .foregroundStyle(MuiTokens.textMain)
      .frame(width: TransitTokens.target, height: TransitTokens.target)
      .contentShape(Circle())
  }
}

private struct ListingFactsKey: Equatable {
  let generation: UInt64
  let count: Int
  let needsDates: Bool
}

extension View {
  /// On the Mac, puts the title row over the grid in the empty title-bar band,
  /// where the design's signpost sits; elsewhere the header floats or is absent.
  /// Every platform reads the listing's sizes and capture dates, so day groups
  /// work on iPhone and iPad, which have no signpost.
  @ViewBuilder
  func browseSignpost(_ model: BrowseHeaderModel?, vm: BrowseViewModel, shownCount: Int)
    -> some View
  {
    #if os(macOS)
      if let model {
        VStack(spacing: 0) {
          BrowseSignpost(model: model, vm: vm, shownCount: shownCount)
          self
        }
        .ignoresSafeArea(.container, edges: .top)
        .loadsListingFacts(vm)
      } else {
        loadsListingFacts(vm)
      }
    #else
      loadsListingFacts(vm)
    #endif
  }

  private func loadsListingFacts(_ vm: BrowseViewModel) -> some View {
    task(
      id: ListingFactsKey(
        generation: vm.listingGeneration, count: vm.assets.count,
        needsDates: vm.arrangementNeedsDates)
    ) {
      await vm.loadListingFileFacts()
    }
  }
}
