// SecondAppInfoPane.swift — Maple's Info pane for one of the second app's
// own photos, with what only that app's server knows drawn at its end.

import MapleLibraryUI
import MapleRender
import SwiftUI

public struct SecondAppInfoPane: View {
  let session: EditSession
  let serverNote: @MainActor (SecondAppAssetReference) -> String

  public init(
    session: EditSession, serverNote: @escaping @MainActor (SecondAppAssetReference) -> String
  ) {
    self.session = session
    self.serverNote = serverNote
  }

  public var body: some View {
    InfoPanelView(session: session, isInsideSheet: false, showsHistogram: false)
      .environment(
        \.libraryHostSlots,
        LibraryHostSlots(infoAccessory: { asset in
          AnyView(
            Group {
              if let reference = asset.hostReference as? SecondAppAssetReference {
                Text(serverNote(reference))
                  .accessibilityIdentifier("second-app-info-note")
              }
            })
        }))
  }
}
