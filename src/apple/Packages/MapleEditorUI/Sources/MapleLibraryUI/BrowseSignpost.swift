import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

/// The Mac Browse title row from the Airport browse design (#6699): the
/// place's name as the screen's one signpost, what it holds in quiet ink
/// beside it, and the browse actions as round buttons on the trailing edge.
struct BrowseSignpost: View {
  let model: BrowseHeaderModel
  let vm: BrowseViewModel
  let shownCount: Int
  @State private var byteTotal: Int64?

  var body: some View {
    HStack(alignment: .firstTextBaseline, spacing: 12) {
      Text(model.title)
        .font(MuiTokens.airportFont(AirportTokens.Typography.displayS))
        .tracking(
          AirportTokens.Typography.displayS.tracking * AirportTokens.Typography.displayS.size
        )
        .foregroundStyle(MuiTokens.textMain)
        .lineLimit(1)
        .truncationMode(.middle)
        .layoutPriority(1)
        .accessibilityAddTraits(.isHeader)
        .accessibilityIdentifier("browse-title")
      Text(summary)
        .font(MuiTokens.airportFont(AirportTokens.Typography.callout))
        .foregroundStyle(MuiTokens.textMuted)
        .lineLimit(1)
        .accessibilityIdentifier("browse-summary")
      Spacer(minLength: 24)
      actions
        .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 6 }
    }
    .padding(.bottom, AirportTokens.space[2])
    .overlay(alignment: .bottom) {
      Rectangle().fill(MuiTokens.border).frame(height: 1)
    }
    .padding(.horizontal, AirportTokens.space[5])
    .padding(.top, AirportTokens.space[3])
    .padding(.bottom, AirportTokens.space[2])
    .background(MuiTokens.bg)
    .task(id: SizeKey(generation: vm.listingGeneration, count: vm.assets.count)) {
      byteTotal = nil
      let urls = vm.assets.compactMap(\.primaryURL)
      guard urls.count == vm.assets.count, !urls.isEmpty else { return }
      byteTotal = await Task.detached(priority: .utility) { Self.totalBytes(of: urls) }.value
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("browse-header")
  }

  private struct SizeKey: Equatable {
    let generation: UInt64
    let count: Int
  }

  private var summary: String {
    let total = vm.assets.count
    let folders = vm.isSelecting ? 0 : vm.subfolders.count
    let photos =
      shownCount == total
      ? Self.plural(total, "photo", "photos")
      : "\(shownCount) of \(Self.plural(total, "photo", "photos"))"
    let size = byteTotal.map {
      ByteCountFormatter.string(fromByteCount: $0, countStyle: .file)
    }
    let parts: [String?] = [
      folders > 0 ? Self.plural(folders, "folder", "folders") : nil,
      total > 0 || folders == 0 ? photos : nil,
      total > 0 && shownCount == total ? size : nil,
    ]
    return parts.compactMap { $0 }.joined(separator: " · ")
  }

  private static func plural(_ n: Int, _ one: String, _ many: String) -> String {
    "\(n) \(n == 1 ? one : many)"
  }

  private static func totalBytes(of urls: [URL]) -> Int64? {
    let sizes = urls.map { url in
      (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map(Int64.init)
    }
    guard sizes.allSatisfy({ $0 != nil }) else { return nil }
    return sizes.compactMap { $0 }.reduce(0, +)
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
        Menu {
          Picker("Photos in tiles", selection: mode) {
            Text("Fill the tile").tag(GridDisplayMode.fill)
            Text("Fit inside the tile").tag(GridDisplayMode.fit)
          }
          .pickerStyle(.inline)
        } label: {
          roundIcon("grid_view")
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel("View")
        .accessibilityIdentifier("browse-view-menu")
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
      .frame(width: AirportTokens.target, height: AirportTokens.target)
      .contentShape(Circle())
  }
}

extension View {
  /// On the Mac, puts the title row over the grid in the empty title-bar band,
  /// where the design's signpost sits; elsewhere the header floats or is absent.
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
      } else {
        self
      }
    #else
      self
    #endif
  }
}
