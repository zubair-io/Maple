// SecondAppInfoPane.swift — Maple's Info pane for one of the second app's
// own photos, with what only that app's server knows drawn at its end.

import MapleCanvasUI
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

/// Maple's histogram for one of the second app's photos. The app's server
/// keeps a histogram of each photo, so there is one to show before the
/// photo's pixels have arrived on this device.
public struct SecondAppHistogram: View {
  let session: EditSession
  let stored: @Sendable (SecondAppAssetReference) async -> RGBHistogram?

  public init(
    session: EditSession, stored: @escaping @Sendable (SecondAppAssetReference) async -> RGBHistogram?
  ) {
    self.session = session
    self.stored = stored
  }

  public var body: some View {
    MiniHistogram(session: session) { Text("No histogram yet") }
      .environment(\.initialHistogram) { asset in
        guard let reference = asset.hostReference as? SecondAppAssetReference else { return nil }
        return await stored(reference)
      }
  }
}
