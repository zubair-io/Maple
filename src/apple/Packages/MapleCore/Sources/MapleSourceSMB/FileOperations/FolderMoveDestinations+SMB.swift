import Foundation

extension FolderMoveDestinations {

    // MARK: - SMB

    /// SMB twin of `localTree`: the share root (`"/"`, shown as `rootName`)
    /// and every subfolder beneath it, walked one directory at a time
    /// through `SMBFileOperations.listSubdirectories` (which already drops
    /// dot-directories), minus `excluding`'s subtree.
    public static func smbTree(
        rootName: String, excluding moving: String, transport: SMBFileTransport
    ) async throws -> [FolderMoveDestination] {
        try await smbSubtree("/", name: rootName, parentID: nil, depth: 0, excludedPath: moving, transport: transport)
    }

    private static func smbSubtree(
        _ path: String, name: String, parentID: String?, depth: Int, excludedPath: String,
        transport: SMBFileTransport
    ) async throws -> [FolderMoveDestination] {
        // Same cancellation seam as `localSubtree` — one network round
        // trip per directory, so a dismissed picker stops the walk at the
        // next one instead of listing the whole share for nothing.
        try Task.checkCancellation()
        let children = try await SMBFileOperations.listSubdirectories(at: path, transport: transport)
            .filter { $0.path != excludedPath }
        let node = FolderMoveDestination(
            id: path, parentID: parentID, name: name, depth: depth, hasChildren: !children.isEmpty)
        var descendants: [FolderMoveDestination] = []
        for child in children {
            descendants += try await smbSubtree(
                child.path, name: child.name, parentID: path, depth: depth + 1,
                excludedPath: excludedPath, transport: transport)
        }
        return [node] + descendants
    }
}
