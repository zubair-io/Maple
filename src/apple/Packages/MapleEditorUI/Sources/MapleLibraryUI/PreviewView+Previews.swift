// PreviewView+Previews.swift — a preview of the fast static preview

import MapleLibrary
import MapleCanvasUI
import MapleTheme
import MapleUI
import SwiftUI
#if os(iOS)
  import UIKit
#endif

// MARK: - Previews

#if DEBUG
  #Preview("PreviewView") {
    struct Wrapper: View {
      @State private var sessions: [AssetRef.ID: EditSession] = [:]
      private let assets = (0..<5).map { AssetRef.preview(displayName: "IMG_000\($0).dng") }
      var body: some View {
        PreviewView(
          asset: assets[1],
          assets: assets,
          source: nil,
          sessions: $sessions,
          onDismiss: {},
          onEdit: { _ in },
          onSelectAsset: { _ in }
        )
        .frame(width: 1000, height: 720)
      }
    }
    return Wrapper()
  }
#endif
