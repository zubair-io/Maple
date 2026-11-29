// TrashBrowserRow.swift — one row in the in-app Trash browser (#2653),
// over `MapleCore.TrashedItem` (Local/SMB).

import Foundation
import MapleCore

struct TrashBrowserRow: Identifiable, Equatable {
    let id: String
    let displayName: String
    let trashedDate: Date?
    let size: Int64

    init(local item: TrashedItem) {
        self.id = item.id
        self.displayName = item.displayName
        self.trashedDate = item.trashedDate
        self.size = item.size
    }
}

/// Outcome of a Restore / Delete Permanently action on one row (#2653).
enum TrashRowActionOutcome {
    case succeeded
    case failed(String)
}
