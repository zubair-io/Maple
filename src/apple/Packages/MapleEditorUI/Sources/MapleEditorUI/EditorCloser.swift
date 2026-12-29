// EditorCloser.swift — closing the editor from outside it.

import SwiftUI

/// Closes the editor as its own Close button does, for a host that draws the way back
/// itself: the drawn photo goes to Preview and the edit is saved. The host puts one in the
/// environment and calls it.
@MainActor
public final class EditorCloser {
  /// The editor on screen. An editor that leaves clears only its own.
  weak var editor: EditorExit?

  public init() {}

  /// False when no editor is on screen yet.
  @discardableResult
  public func callAsFunction() -> Bool {
    guard let close = editor?.close else { return false }
    close()
    return true
  }
}

/// One editor's way out. Its host keeps `close` current on every render.
@MainActor
final class EditorExit {
  /// Nil while no editor is built for the photo.
  var close: (() -> Void)?
}

extension EnvironmentValues {
  @Entry public var editorCloser: EditorCloser?
}
