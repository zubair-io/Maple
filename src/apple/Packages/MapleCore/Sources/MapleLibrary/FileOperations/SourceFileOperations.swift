// SourceFileOperations.swift — file operations a source carries out itself.
//
// Local folders and SMB shares are renamed by Maple's own engines. A source
// whose files live somewhere else says it can rename them by also conforming
// to this protocol; one that does not conform is read-only for these actions.

import Foundation

/// One batch rename as the sheet describes it. A source that renders names
/// itself (it may hold each photo's capture date) needs the template and the
/// numbering, not finished names.
public struct SourceRenameBatch: Sendable {
  /// In selection order, which is the `{n}` order.
  public let assets: [AssetRef]
  public let template: String
  public let sequenceStart: Int
  public let sequencePadWidth: Int
  public let collision: BatchRenameCollisionChoice

  public init(
    assets: [AssetRef], template: String, sequenceStart: Int, sequencePadWidth: Int,
    collision: BatchRenameCollisionChoice
  ) {
    self.assets = assets
    self.template = template
    self.sequenceStart = sequenceStart
    self.sequencePadWidth = sequencePadWidth
    self.collision = collision
  }
}

public protocol SourceFileOperations: Actor {
  /// What `rename(_:)` would do, one entry per asset of the batch.
  func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem]

  /// Rename the batch, one entry per asset: the name each took, or why it
  /// was skipped or failed. A failure of one asset is its entry, not a throw.
  func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult]
}

extension BatchRenameViewModel {
  static let noSourceResult = "The source returned no result for this photo."

  public static let readOnlySourceReason = "This library can't rename photos."

  /// A batch rename of `assets` carried out by `source`. With a source that
  /// cannot rename its files the sheet opens read-only, saying so.
  public convenience init(assets: [AssetRef], renamingThrough source: (any ImageSource)?) {
    guard let operations = source as? any SourceFileOperations else {
      self.init(assets: assets, routing: .unsupported(Self.readOnlySourceReason))
      return
    }
    self.init(assets: assets, routing: .source, fileOperations: operations)
  }

  var sourceBatch: SourceRenameBatch {
    SourceRenameBatch(
      assets: assets, template: template, sequenceStart: sequenceStart,
      sequencePadWidth: sequencePadWidth, collision: collision)
  }

  /// The source's preview, one entry per asset in selection order whatever
  /// the source sent back.
  func sourcePreview(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
    let answered = await fileOperations?.previewRename(batch) ?? []
    let byID = Dictionary(answered.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    return assets.map {
      byID[$0.id]
        ?? BatchRenamePreviewItem(
          id: $0.id, oldFilename: $0.fullFilename, error: Self.noSourceResult)
    }
  }

  func applySource(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] {
    let answered = await fileOperations?.rename(batch) ?? []
    let byID = Dictionary(answered.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    return assets.map {
      byID[$0.id]
        ?? BatchRenameApplyResult(
          id: $0.id, oldFilename: $0.fullFilename, outcome: .failed(Self.noSourceResult))
    }
  }
}
