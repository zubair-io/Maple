import Foundation

/// Whether a selection's files can be renamed or moved from where they are.
public enum SelectionFileCapability {
  /// Local files always can, and so can photos on a connected SMB share.
  /// Photos never can. Anything else can only when its source carries out
  /// file operations itself (`SourceFileOperations`).
  public static func canRenameOrMove(
    _ assets: [AssetRef], from source: (any ImageSource)?
  ) -> Bool {
    guard !assets.isEmpty, !(source is PhotoKitSource),
      !assets.contains(where: { $0.thumbnailProvenance == .photoKit })
    else { return false }
    if assets.allSatisfy({ $0.primaryURL != nil }) { return true }
    guard assets.allSatisfy({ $0.primaryURL == nil }) else { return false }
    return source is SMBSource
      ? assets.allSatisfy { $0.thumbnailProvenance == .smb }
      : source is any SourceFileOperations
  }
}
