import MapleDJI
import SwiftUI
import UIKit

@main
struct DJIProbeApp: App {
  @State private var tab = 0
  @State private var connection = DJIConnectionProbe()
  @Environment(\.scenePhase) private var scenePhase
  var body: some Scene {
    WindowGroup {
      TabView(selection: $tab) {
        DJIPanoramaImportView(connect: { tab = 1 }, connection: connection)
          .tabItem { Text("Import") }.tag(0)
        DJIProbeView(probe: connection)
          .tabItem { Text("Connect & diagnostics") }.tag(1)
      }
      .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
      .onChange(of: scenePhase) { _, phase in
        UIApplication.shared.isIdleTimerDisabled = phase == .active
      }
    }
  }
}
