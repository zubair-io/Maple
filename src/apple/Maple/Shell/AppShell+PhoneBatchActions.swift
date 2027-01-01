import MapleLibraryUI

#if os(iOS)
  import Foundation
  import MapleCore
  import MapleTheme
  import SwiftUI

  struct PhoneAssetMoveRequest: Identifiable {
    let id = UUID()
    let assets: [AssetRef]
    let source: PhoneAssetMoveSource
  }

  // Item-based so the sheet content is built from the photos themselves, never a stale list (#6085).
  struct PhoneBatchExportRequest: Identifiable {
    let id = UUID()
    let assets: [AssetRef]

    init?(assets: [AssetRef]) {
      guard !assets.isEmpty else { return nil }
      self.assets = assets
    }
  }

  @MainActor
  extension AppShell {
    var canOfferPhoneMove: Bool {
      guard case .folder = librarySelection else { return false }
      return phoneLocalScopeRoot != nil && currentRootBookmark != nil
    }

    private func phoneMoveSource() -> PhoneAssetMoveSource? {
      guard case .folder = librarySelection, let root = phoneLocalScopeRoot,
        let bookmark = currentRootBookmark
      else { return nil }
      return .local(rootURL: root, rootBookmark: bookmark)
    }

    /// Exports the checked photos one at a time (#6085), on iPhone and iPad.
    func batchExportPanel(for request: PhoneBatchExportRequest) -> some View {
      BatchExportPanel(assets: request.assets) { asset in
        ensureSession(for: asset)
        guard let session = sessions[asset.id] else {
          throw FileOperationError.unsupportedSource("Could not prepare this photo for export.")
        }
        // A 100 MP session retains its decoded/render buffers. Release the
        // previous export before resolving the next photo, as the editor
        // does when its filmstrip switches assets (#1660).
        browseSessionBuffer.removeAll(keeping: [asset.id])
        if sessions.count > 1 { sessions = [asset.id: session] }
        return session
      }
    }

    func beginPhoneBatchExport(_ assets: [AssetRef]) {
      phoneBatchExport = PhoneBatchExportRequest(assets: assets)
    }

    var browseMoveAction: (([AssetRef.ID]) -> Void)? {
      canOfferPhoneMove ? { ids in beginPhoneAssetMove(ids) } : nil
    }

    /// Asks where the checked photos go, on iPhone and iPad.
    var photoMoveSheet: PhotoMoveSheet {
      PhotoMoveSheet(request: $phoneMoveRequest) { ids, destination in
        handleAssetDrop(ids: Set(ids), destination: destination, copy: false)
      }
    }

    func beginPhoneAssetMove(_ ids: [AssetRef.ID]) {
      guard let source = phoneMoveSource() else {
        browseVM.loadError = FileOperationError.unsupportedSource(
          "This source cannot move photos.")
        return
      }
      let checked = Set(ids)
      let assets = browseVM.assets.filter { checked.contains($0.id) }
      guard assets.count == checked.count,
        PhoneAssetMoveEligibility.canMove(assets, from: source)
      else {
        browseVM.loadError = FileOperationError.unsupportedSource(
          "These photos cannot be moved from this source.")
        return
      }
      phoneMoveRequest = PhoneAssetMoveRequest(assets: assets, source: source)
    }
  }

  struct PhotoMoveSheet: ViewModifier {
    @Binding var request: PhoneAssetMoveRequest?
    let onConfirm: ([AssetRef.ID], AssetDropDestination) -> Void

    func body(content: Content) -> some View {
      content.sheet(item: $request) { request in
        PhoneAssetMovePicker(
          assets: request.assets, source: request.source, onConfirm: onConfirm)
          .tint(MapleTokens.primary)
      }
    }
  }
#else
  import MapleCore

  extension AppShell {
    /// The Mac moves photos by dragging them.
    var browseMoveAction: (([AssetRef.ID]) -> Void)? { nil }
  }
#endif
