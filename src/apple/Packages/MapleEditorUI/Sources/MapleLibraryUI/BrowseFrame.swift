import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

extension EnvironmentValues {
  /// The photo size a folder has until someone picks one. Taken from the whole
  /// screen, so opening the Info pane doesn't change it.
  @Entry var standardTileSize: BrowseArrangement.TileSize = .medium
}

/// The folder screen around its grid (#6791): the head above, the path line
/// at the foot, and the Info pane beside the photos while inspecting. With no
/// header model the grid stands alone.
struct BrowseFrame: ViewModifier {
  let model: BrowseHeaderModel?
  let vm: BrowseViewModel
  let sessions: [AssetRef.ID: EditSession]
  let shown: [AssetRef]
  let readMetadata: (@MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata)?
  let reload: (URL) -> Void
  let onNavigateFolder: ((URL) -> Void)?
  /// The Mac List, which draws no photo in its own shape.
  let listsRows: Bool
  @Binding var isInspecting: Bool
  let inspector: BrowseInspector
  @State private var measured: CGFloat?

  private var width: CGFloat { measured ?? vm.folderScreenWidth }

  private var factsKey: ListingFactsKey {
    ListingFactsKey(
      generation: vm.listingGeneration, count: vm.assets.count,
      drawsShapes: model != nil && !listsRows, needsDates: vm.arrangementNeedsDates)
  }

  private var panes: BrowsePanes {
    BrowsePanes(
      showsInfo: model != nil && isInspecting,
      showsSidebar: model?.onToggleSidebar != nil && model?.isSidebarVisible == true,
      photoWidth: width - InfoPresentation.inspectorWidth)
  }

  func body(content: Content) -> some View {
    VStack(spacing: 0) {
      if let model {
        BrowseHead(
          model: model, vm: vm, sessions: sessions, shown: shown, width: width,
          readMetadata: readMetadata, reload: reload, isInspecting: $isInspecting)
      }
      HStack(spacing: 0) {
        content
        if model != nil, isInspecting {
          Rectangle().fill(MuiTokens.border).frame(width: 1)
          inspector
            .frame(width: InfoPresentation.inspectorWidth)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("browse-inspector")
        }
      }
      if let model {
        BrowsePathLine(model: model, trail: vm.folderTrail, onNavigateFolder: onNavigateFolder)
      }
    }
    .environment(\.standardTileSize, .standard(width: width))
    .onGeometryChange(for: CGFloat.self) {
      $0.size.width
    } action: {
      measured = $0
      vm.folderScreenWidth = $0
    }
    .onChange(of: panes) { old, new in
      switch new.paneToClose(after: old) {
      case .sidebar:
        model?.onToggleSidebar?()
        AccessibilityNotification.Announcement("Sidebar hidden").post()
      case .info:
        isInspecting = false
        AccessibilityNotification.Announcement("Info closed").post()
      case nil: break
      }
    }
    #if os(macOS)
      .ignoresSafeArea(.container, edges: model == nil ? [] : .top)
    #endif
    .task(id: factsKey) { await vm.loadListingFileFacts(drawsShapes: factsKey.drawsShapes) }
    .task(id: vm.subfolderCountKey) { await vm.loadSubfolderCounts() }
  }
}

/// The Info pane for the selected photo. It opens the photo's session itself,
/// since a grid opens one only for the cells it draws, and the Rust grid for
/// none.
struct BrowseInspector: View {
  let asset: AssetRef?
  @Binding var sessions: [AssetRef.ID: EditSession]
  let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
  let onPrime: ((AssetRef) async -> Void)?

  var body: some View {
    let session = openSession()
    InspectedPhoto(session: session)
      .id(session.map(ObjectIdentifier.init))
      .task(id: asset?.id) {
        guard let asset, sessions[asset.id] == nil else { return }
        await onPrime?(asset)
        guard !Task.isCancelled else { return }
        _ = sessionBuffer.adopt(asset.id, into: &sessions)
      }
  }

  private func openSession() -> EditSession? {
    guard let asset else { return nil }
    return sessions[asset.id] ?? sessionBuffer.session(for: asset.id)
  }
}

/// One photo's Info. A grid session holds only what its cell shows, and keeps
/// an edit in memory until its sidecar is read, so this reads the sidecar when
/// it opens and saves when it moves on.
private struct InspectedPhoto: View {
  let session: EditSession?

  var body: some View {
    InfoPanelView(session: session, isInsideSheet: false, showsHistogram: false)
      .onAppear {
        guard let session else { return }
        Task { await session.loadSidecar() }
      }
      .onDisappear {
        guard let session else { return }
        Task { await session.flushPendingSidecarWrite() }
      }
  }
}

private struct ListingFactsKey: Equatable {
  let generation: UInt64
  let count: Int
  let drawsShapes: Bool
  let needsDates: Bool
}

/// The path line along the foot (#6791): the camera, which shows or hides the
/// sidebar, then the folders from the saved root down to the open one, which
/// is underlined. "Photos" stands beside the camera only with no folder open.
struct BrowsePathLine: View {
  let model: BrowseHeaderModel
  let trail: [URL]
  let onNavigateFolder: ((URL) -> Void)?

  static let height: CGFloat = 56

  var body: some View {
    HStack(spacing: TransitTokens.space[1]) {
      camera
      if let onBack = model.onBack, trail.count < 2 {
        Button(action: onBack) {
          MuiIcon(name: "chevron_left", size: .sm, color: MuiTokens.textMuted)
            .frame(width: TransitTokens.target, height: TransitTokens.target)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Back")
        .accessibilityIdentifier("browse-back")
      }
      ForEach(trail.dropLast(), id: \.self) { folder in
        Button(folder.lastPathComponent) { onNavigateFolder?(folder) }
          .buttonStyle(.plain)
          .foregroundStyle(MuiTokens.textMuted)
          .lineLimit(1)
          .frame(minHeight: TransitTokens.target)
          .contentShape(Rectangle())
          .accessibilityLabel("Open \(folder.lastPathComponent)")
          .accessibilityIdentifier("browse-crumb-\(folder.lastPathComponent)")
        MuiIcon(name: "chevron_right", size: .xs, color: MuiTokens.textMuted)
      }
      if let here = trail.last {
        Text(here.lastPathComponent)
          .fontWeight(.bold)
          .foregroundStyle(MuiTokens.textMain)
          .lineLimit(1)
          .layoutPriority(1)
          .frame(height: Self.height)
          .overlay(alignment: .bottom) {
            Rectangle().fill(MuiTokens.marker).frame(height: 2)
          }
          .accessibilityLabel("\(here.lastPathComponent), open folder")
          .accessibilityIdentifier("browse-crumb-here")
      }
      Spacer(minLength: 0)
    }
    .font(MuiTokens.transitFont(TransitTokens.Typography.callout))
    .padding(.horizontal, TransitTokens.space[3])
    .frame(height: Self.height)
    .background(MuiTokens.surface.ignoresSafeArea(.container, edges: .bottom))
    .overlay(alignment: .top) { Rectangle().fill(MuiTokens.border).frame(height: 1) }
    .accessibilityElement(children: .contain)
    .accessibilityLabel("Where you are")
    .accessibilityIdentifier("browse-path-line")
  }

  @ViewBuilder private var camera: some View {
    let mark = HStack(spacing: TransitTokens.space[1]) {
      MuiIcon(name: "photo_camera", size: .sm, color: MuiTokens.textMuted)
      if trail.isEmpty { Text("Photos").foregroundStyle(MuiTokens.textMuted) }
    }
    .frame(minWidth: TransitTokens.target, minHeight: TransitTokens.target)
    .contentShape(Rectangle())
    if let onToggleSidebar = model.onToggleSidebar {
      Button(action: onToggleSidebar) { mark }
        .buttonStyle(.plain)
        .accessibilityLabel(model.isSidebarVisible ? "Hide sidebar" : "Show sidebar")
        .accessibilityIdentifier("browse-sidebar-toggle")
    } else {
      mark.accessibilityHidden(true)
    }
  }
}
