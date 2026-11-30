import MapleRender
import MapleEditorUI
import SwiftUI

private struct CanvasZoomControllerKey: FocusedValueKey {
  typealias Value = CanvasZoomController
}

extension FocusedValues {
  var canvasZoomController: CanvasZoomController? {
    get { self[CanvasZoomControllerKey.self] }
    set { self[CanvasZoomControllerKey.self] = newValue }
  }
}

/// Scene focus keeps commands attached to the visible canvas when a slider
/// or another editor control has keyboard focus, and clears them in Browse.
public struct CanvasZoomCommands: Commands {
  @FocusedValue(\.canvasZoomController) private var controller
  @FocusedValue(\.editorCommandRouter) private var router
  @FocusedValue(\.editorCanUndo) private var editorCanUndo
  @FocusedValue(\.editorCanRedo) private var editorCanRedo
  @StateObject private var textHistory = EditorTextHistory()

  public var body: some Commands {
    let _ = textHistory.revision
    let textTarget = EditorTextInput.historyTarget
    CommandGroup(after: .toolbar) {
      Menu("Zoom") {
        Button("Zoom to Fit") { run(.fit) { controller?.resetToFit() } }
          .keyboardShortcut("0", modifiers: .command)
        Button("Actual Size (100%)") { run(.actualSize) { controller?.zoomToScale(1) } }
          .keyboardShortcut("1", modifiers: .command)
        Button("Zoom In") { run(.zoomIn) { controller?.stepZoomIn() } }
          .keyboardShortcut("=", modifiers: .command)
        Button("Zoom Out") { run(.zoomOut) { controller?.stepZoomOut() } }
          .keyboardShortcut("-", modifiers: .command)
      }
      .disabled((router == nil && controller == nil) || controller?.isZoomLocked == true)
      Button("Before / After") { run(.compareToggle) {} }
        .disabled(router == nil)
      Button("Reset Visible Group") { run(.resetGroup) {} }
        .keyboardShortcut("r", modifiers: [.command, .shift])
        .disabled(router == nil)
    }
    CommandGroup(replacing: .undoRedo) {
      Button("Undo") { history(redo: false) }
        .keyboardShortcut("z", modifiers: .command)
        .disabled(
          textTarget.hasFocus
            ? !(textTarget.undoManager?.canUndo ?? false)
            : !(editorCanUndo ?? router?.state.canUndo ?? false))
      Button("Redo") { history(redo: true) }
        .keyboardShortcut("z", modifiers: [.command, .shift])
        .disabled(
          textTarget.hasFocus
            ? !(textTarget.undoManager?.canRedo ?? false)
            : !(editorCanRedo ?? router?.state.canRedo ?? false))
    }
  }

  public init() {}

  private func history(redo: Bool) {
    let textTarget = EditorTextInput.historyTarget
    if textTarget.hasFocus {
      if redo { textTarget.undoManager?.redo() } else { textTarget.undoManager?.undo() }
    } else {
      run(redo ? .redo : .undo) {}
    }
  }

  private func run(_ command: EditorCommandRouter.Command, fallback: () -> Void) {
    if let router {
      router.perform(command, assetID: router.state.session.asset.id)
    } else {
      fallback()
    }
  }
}
