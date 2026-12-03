// AssetDropTypes.swift — shared vocabulary for the drag-assets-onto-the-
// source-tree flow (#2646). Small, UI-facing types only; the actual
// routing/file-op logic lives in `AppShell+AssetDrop.swift`.

import Foundation
import MapleLibrary

// MARK: - AssetDropDestination

/// Where a drag (or its keyboard/menu equivalent, "Move/Copy Selected
/// Here") landed. One case per source kind the source tree shows today.
/// PhotoKit deliberately has no case — the design doc: "PhotoKit is not a
/// drag source or target" — so a PhotoKit row never constructs one of
/// these in the first place. A source of the app's own has one case, `.host`.
public enum AssetDropDestination: Equatable {
    /// `rootBookmark` is the nearest saved ancestor's security-scope
    /// bookmark — the same value `FolderTreeRow` already threads to every
    /// depth (see `AppShell+FolderContextMenu.swift`'s `withLocalFolderScope`).
    case local(folderURL: URL, rootBookmark: Data)
    /// SMB has no subfolder tree in the sidebar yet (#2697), so the only
    /// valid SMB drop target is the connected share's root.
    case smb(share: SMBCredentialStore.SavedShare)
    /// A folder of a source the app supplies, named by that source's own
    /// value. The app's shell carries out the drop.
    case host(AnyHashable)
}

/// The SMB connection and browsed share a drop batch started on (#4987).
public struct SMBDropBinding {
    public let source: SMBSource
    public let share: SMBCredentialStore.SavedShare

    public init(source: SMBSource, share: SMBCredentialStore.SavedShare) {
        self.source = source
        self.share = share
    }
}

// MARK: - AssetDropCollisionPrompt

/// Carries a pending collision decision from `AppShell+AssetDrop.swift`'s
/// routing loop to the `AssetDropCollisionSheet` and back. `resolver` is
/// the SAME `AssetDropCollisionResolver` instance the routing loop is
/// awaiting — both a button tap (via this prompt) and the sheet's implicit
/// dismissal (via `AppShell`'s separate `assetDropCollisionResolver`
/// state, set at the same time as this prompt) can resolve it; the
/// resolver itself guarantees only the first call actually resumes
/// anything. See `AssetDropCollisionResolver`'s doc comment (MapleCore).
public struct AssetDropCollisionPrompt: Identifiable {
    public let id = UUID()
    let displayName: String
    let resolver: AssetDropCollisionResolver

    public init(displayName: String, resolver: AssetDropCollisionResolver) {
        self.displayName = displayName
        self.resolver = resolver
    }
}

// MARK: - AssetDropItemResult

/// One item's outcome, for the end-of-batch report. The design doc:
/// "report per-item outcomes including partial failure — do not collapse
/// it to a single alert." A summary sheet is presented only when at least
/// one item is `.skipped`/`.failed`; an all-`.moved`/`.copied` batch
/// completes silently, matching Finder's own drag-and-drop.
public struct AssetDropItemResult: Identifiable {
    public let id: AssetRef.ID
    let displayName: String
    public let outcome: Outcome

    public init(id: AssetRef.ID, displayName: String, outcome: Outcome) {
        self.id = id
        self.displayName = displayName
        self.outcome = outcome
    }

    public enum Outcome: Equatable {
        case moved
        case copied
        case skipped(reason: String)
        case failed(String)
    }
}
