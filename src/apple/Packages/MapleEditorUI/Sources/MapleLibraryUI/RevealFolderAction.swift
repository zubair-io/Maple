// RevealFolderAction.swift — environment action for "open the asset's
// containing folder in browse" (#2518).
//
// The info pane's clickable file-path row invokes this. It's delivered as an
// environment value so leaf views need no explicit callback threading — but
// note SwiftUI does
// NOT propagate custom environment values across a `.sheet` / `.popover`
// boundary (see #2234), so the value must be re-injected onto the iPhone info
// sheet content.

import MapleLibrary
import SwiftUI

/// Reveals an asset's containing folder in the browse grid. `nil` (the
/// default) means "no shell context" — the path row renders as plain,
/// non-clickable text.
public struct RevealFolderAction {
  let run: @MainActor (AssetRef) -> Void

  public init(run: @escaping @MainActor (AssetRef) -> Void) {
    self.run = run
  }

  @MainActor func callAsFunction(_ asset: AssetRef) { run(asset) }
}

private struct RevealFolderActionKey: EnvironmentKey {
  static let defaultValue: RevealFolderAction? = nil
}

extension EnvironmentValues {
  public var revealFolderAction: RevealFolderAction? {
    get { self[RevealFolderActionKey.self] }
    set { self[RevealFolderActionKey.self] = newValue }
  }
}
