import MapleRender
import SwiftUI

private struct EditorExportPanelKey: EnvironmentKey {
  static let defaultValue: (@MainActor (EditSession) -> AnyView)? = nil
}

extension EnvironmentValues {
  /// The export panel the editor presents for the open photo. The app
  /// supplies it, so the editor screen does not import the export UI.
  public var editorExportPanel: (@MainActor (EditSession) -> AnyView)? {
    get { self[EditorExportPanelKey.self] }
    set { self[EditorExportPanelKey.self] = newValue }
  }
}
