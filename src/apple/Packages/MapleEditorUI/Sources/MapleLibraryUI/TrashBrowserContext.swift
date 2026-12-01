// TrashBrowserContext.swift — which source's in-app Trash the browser is
// showing (#2653). Only `.maple/trash`-backed sources get one: iOS/iPadOS
// Filesystem and SMB (no OS trash). macOS
// Filesystem never constructs one — see `AppShell+Trash.swift`'s file
// header for why Finder is the UI there.

import Foundation
import MapleLibrary

public enum TrashBrowserContext: Identifiable {
    case local(libraryRoot: URL, rootBookmark: Data, displayName: String)
    case smb(SMBCredentialStore.SavedShare)

    public var id: String {
        switch self {
        case .local(let root, _, _): return "local:\(root.path)"
        case .smb(let share): return "smb:\(share.host)/\(share.share)"
        }
    }

    var title: String {
        switch self {
        case .local(_, _, let displayName): return displayName
        case .smb(let share): return "\(share.host) / \(share.share)"
        }
    }
}
