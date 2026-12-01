// LibrarySelection.swift — which row in the LibrarySidebar is currently
// highlighted. Single active selection across the entire sidebar: either a
// folder, a Photos filter (All/Favorites/Picks/Rejects/Album), or an SMB
// saved share.
//
// This is UI-only state — not persisted directly. The persistence layer
// (`SourceSelectionStore` + `SavedFolderStore` + Keychain) saves the
// underlying source-level identity so the app re-opens there.

import Foundation
import MapleLibrary

public enum LibrarySelection: Hashable {
    case none
    case folder(path: String)
    case photosFilter(PhotoKitFilter)
    case smbShare(SMBCredentialStore.SavedShare)
    /// An Immich server's timeline or one of its albums (#6259).
    case immich(server: URL, scope: ImmichSource.Scope)
}
