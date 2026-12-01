import MapleLibraryUI
#if os(iOS)
  import Foundation
  import MapleCore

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
      return activeScopeURL != nil && currentRootBookmark != nil
    }

    private func phoneMoveSource() -> PhoneAssetMoveSource? {
      guard case .folder = librarySelection, let root = activeScopeURL,
        let bookmark = currentRootBookmark
      else { return nil }
      return .local(rootURL: root, rootBookmark: bookmark)
    }

    func beginPhoneBatchExport(_ assets: [AssetRef]) {
      phoneBatchExport = PhoneBatchExportRequest(assets: assets)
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
#endif
