// TrashBrowserRow.swift — one row in the in-app Trash browser (#2653),
// over `MapleCore.TrashedItem` (Local/SMB).

import Foundation
import MapleLibrary

public struct TrashBrowserRow: Identifiable, Equatable {
    public let id: String
    public let displayName: String
    public let trashedDate: Date?
    public let size: Int64

    public init(local item: TrashedItem) {
        self.id = item.id
        self.displayName = item.displayName
        self.trashedDate = item.trashedDate
        self.size = item.size
    }
}

/// Outcome of a Restore / Delete Permanently action on one row (#2653).
public enum TrashRowActionOutcome {
    case succeeded
    case failed(String)
}
