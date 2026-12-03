// TrashBrowserRow.swift — one row in the in-app Trash browser (#2653): a
// trashed file of Maple's own (`TrashedItem`, local or SMB), or an item in
// the trash of a source the app supplies.

import Foundation
import MapleLibrary

public struct TrashBrowserRow: Identifiable, Equatable {
    public let id: String
    public let displayName: String
    public let trashedDate: Date?
    public let size: Int64
    /// Where the item was before it was trashed, relative to its library's
    /// root (`2024/Paris/IMG_1.dng`). The browser groups rows by its folder
    /// when folder restore is offered.
    public let originalRelativePath: String

    public init(local item: TrashedItem) {
        self.id = item.id
        self.displayName = item.displayName
        self.trashedDate = item.trashedDate
        self.size = item.size
        self.originalRelativePath = item.originalRelativePath
    }

    /// A row for an item in the app's own source. `id` is whatever the app
    /// needs to find the item again; the browser hands the row back.
    public init(
        id: String, displayName: String, trashedDate: Date?, size: Int64, originalRelativePath: String
    ) {
        self.id = id
        self.displayName = displayName
        self.trashedDate = trashedDate
        self.size = size
        self.originalRelativePath = originalRelativePath
    }
}

/// Outcome of a Restore / Delete Permanently action on one row (#2653).
public enum TrashRowActionOutcome {
    case succeeded
    /// The trashed copy is gone but the photo is still in the library, for
    /// a source that keeps more than one copy. The row leaves the list and
    /// `notice` says so.
    case kept(notice: String)
    /// The item is no longer what this row says: it was restored or purged
    /// somewhere else since the list was loaded. Nothing was done; the row
    /// leaves the list and `reason` says why.
    case stale(reason: String)
    case failed(String)
}

/// The Trash browser's rows grouped by the folder each was trashed from.
enum TrashBrowserGrouping {
    /// `id` is the folder's full path relative to the library root, so two
    /// folders of the same name under different parents stay apart. The
    /// root group, `""`, holds items trashed from the root itself.
    struct Group: Identifiable, Equatable {
        let id: String
        let rows: [TrashBrowserRow]

        var isRoot: Bool { id.isEmpty }
    }

    /// The root group first, then folders in Finder order.
    static func groups(for rows: [TrashBrowserRow]) -> [Group] {
        let grouped = Dictionary(grouping: rows) { row in
            (row.originalRelativePath as NSString).deletingLastPathComponent
        }
        return grouped.keys
            .sorted { lhs, rhs in
                if lhs.isEmpty != rhs.isEmpty { return lhs.isEmpty }
                return lhs.localizedStandardCompare(rhs) == .orderedAscending
            }
            .map { Group(id: $0, rows: grouped[$0] ?? []) }
    }
}

/// Decides what a load of the Trash list may publish. Only the load started
/// last publishes, and it leaves out any row an action took off the list
/// while a load was under way: that load listed the row before the action
/// finished.
@MainActor
final class TrashBrowserLoads {
    private var generation = 0
    private var loadsUnderWay = 0
    private var removedWhileLoading: Set<String> = []

    func noteRemoved(_ row: TrashBrowserRow) {
        if loadsUnderWay > 0 { removedWhileLoading.insert(row.id) }
    }

    func latest(_ load: () async -> [TrashBrowserRow]) async -> [TrashBrowserRow]? {
        generation &+= 1
        let mine = generation
        loadsUnderWay += 1
        let loaded = await load()
        loadsUnderWay -= 1
        defer { if loadsUnderWay == 0 { removedWhileLoading = [] } }
        guard mine == generation else { return nil }
        return loaded.filter { !removedWhileLoading.contains($0.id) }
    }
}
