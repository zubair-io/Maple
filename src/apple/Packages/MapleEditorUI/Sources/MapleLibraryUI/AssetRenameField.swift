// AssetRenameField.swift — binds `MuiInlineRenameField` to the app's rename
// action for one asset (#2638 Info panel, #2842 Browse grid). The field owns
// the edit mechanics; this routes commit and cancel through the
// `\.assetRename` environment action and has no file-op logic of its own.

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

public struct AssetRenameField: View {
  let asset: AssetRef
  var font: Font = MapleTokens.Typography.filename
  var idPrefix: String = "rename-field"

  public init(
    asset: AssetRef,
    font: Font = MapleTokens.Typography.filename,
    idPrefix: String = "rename-field"
  ) {
    self.asset = asset
    self.font = font
    self.idPrefix = idPrefix
  }

  @Environment(\.assetRename) private var renameCtx

  public var body: some View {
    MuiInlineRenameField(
      filename: asset.fullFilename,
      font: font,
      idPrefix: idPrefix,
      errorText: renameCtx?.errorText,
      changesExtension: AssetRenameFilename.extensionChanged(from:to:),
      onCommit: { renameCtx?.commit(asset, $0) },
      onCancel: { renameCtx?.cancel() }
    )
  }
}
