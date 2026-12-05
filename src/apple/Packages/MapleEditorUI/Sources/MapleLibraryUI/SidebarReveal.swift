// SidebarReveal.swift — shared helpers for sidebar folder expansion,
// row identification, and scroll reveal (Issue #4152).

import SwiftUI

enum SidebarReveal {
  /// True when `candidate` is an ancestor directory of `selectedPath`.
  static func isLocalAncestor(candidate: URL, selectedPath: String?) -> Bool {
    guard let selectedPath, selectedPath != candidate.path else { return false }
    let rootComponents = candidate.pathComponents
    let selectedComponents = URL(fileURLWithPath: selectedPath).pathComponents
    guard selectedComponents.count > rootComponents.count else { return false }
    return Array(selectedComponents.prefix(rootComponents.count)) == rootComponents
  }

  /// Generates a unique scroll/preference identifier for an SMB share folder row.
  static func smbRowId(
    host: String, share: String, username: String? = nil, path: String, depth: Int
  ) -> String {
    let base: String
    if let username, !username.isEmpty {
      base = "smb:\(username)@\(host)/\(share)"
    } else {
      base = "smb:\(host)/\(share)"
    }
    if depth == 0 {
      return base
    }
    let normalizedPath = path.hasPrefix("/") ? path : "/" + path
    return base + normalizedPath
  }

  static func rowID(for selection: LibrarySelection) -> String? {
    switch selection {
    case .folder(let path):
      return path
    case .smbShare(let share):
      return smbRowId(
        host: share.host, share: share.share, username: share.username, path: "", depth: 0)
    default:
      return nil
    }
  }

  /// An instant reveal happens out of sight, as the iPhone drawer opens, and
  /// lands the row near the top with its parents above it. A visible one
  /// scrolls only as far as needed, so a row already on screen stays put.
  @MainActor
  static func reveal(_ id: String, proxy: ScrollViewProxy, instantly: Bool) {
    guard !instantly else {
      withAnimation(nil) { proxy.scrollTo(id, anchor: UnitPoint(x: 0.5, y: 0.2)) }
      return
    }
    withAnimation(.easeInOut(duration: 0.15)) { proxy.scrollTo(id) }
  }
}
