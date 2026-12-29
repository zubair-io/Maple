// EditorCloser.swift — closing the editor from outside it.

import SwiftUI

/// Closes the editor as its own Close button does, for a host that draws the way back
/// itself: the drawn photo goes to Preview and the edit is saved. The host puts one in the
/// environment and calls it.
@MainActor
public final class EditorCloser {
  /// Set while an editor is on screen.
  var close: (() -> Void)?

  public init() {}

  /// False when no editor is on screen yet.
  @discardableResult
  public func callAsFunction() -> Bool {
    guard let close else { return false }
    close()
    return true
  }
}

extension EnvironmentValues {
  @Entry public var editorCloser: EditorCloser?
}
