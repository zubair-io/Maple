import CryptoKit
import Darwin
import Foundation

// #5877: compile with the MapleDJI sources for a headless Mac protocol test.
// Uses an already joined drone network; never changes the Mac's Wi-Fi settings.
@main
struct MapleDJIMacProbe {
  @MainActor
  static func main() async {
    let args = Array(CommandLine.arguments.dropFirst())
    guard let mode = args.first,
      [
        "catalogue", "component", "component-original", "original", "pair-original",
        "http-original",
        "inspect",
      ].contains(mode)
    else {
      print(
        """
        Maple DJI Mac probe (#5877). First join the drone's Wi-Fi.
        catalogue <storage:0|1|2>
        component <storage:0|1|2> [output-directory]
        component-original <storage:0|1|2> [output-directory]
        component-original uses the native ORIGIN selector with child index 1 over DUSS.
        original <storage:0|1|2> <exact-DCIM-path.DNG> [output-directory]
        pair-original <storage:0|1|2> <exact-DCIM-path.DNG> [output-directory]
        pair-original also completes Bluetooth approval using the bundled Mac app.
        http-original <storage:0|1|2> <exact-DCIM-path.DNG> [output-directory]
        http-original tests the known-path HTTP API independently of media registration.
        inspect <storage:0|1|2> [output-directory]  (scan only; no approval request)
        Component is a capability experiment, not a guarantee of RAW source access.
        """)
      return
    }
    let isOriginal = mode == "original" || mode == "pair-original" || mode == "http-original"
    guard args.count >= 2, let storage = Int(args[1]), (0...2).contains(storage),
      !isOriginal || args.count >= 3
    else {
      print("Invalid arguments. Run without arguments for usage.")
      exit(2)
    }
    let outputIndex = isOriginal ? 3 : 2
    let output = URL(
      fileURLWithPath: args.count > outputIndex ? args[outputIndex] : "/tmp/MapleDJIMacImports",
      isDirectory: true)
    let link = DJIDatalink()
    link.log = { emit($0) }
    let bluetooth = DJIBluetooth()
    defer { link.stop() }
    defer { bluetooth.stop() }
    do {
      let defaults =
        Bundle.main.bundleIdentifier == "app.justmaple.aperture.DJIProbeMac"
        ? UserDefaults.standard
        : (UserDefaults(suiteName: "app.justmaple.aperture.DJIProbeMac") ?? .standard)
      let identity =
        defaults.string(forKey: "mapleDJIMacProbe.identity")
        ?? String(UUID().uuidString.lowercased().prefix(32))
      defaults.set(identity, forKey: "mapleDJIMacProbe.identity")
      if mode == "pair-original" || mode == "inspect" {
        bluetooth.log = { emit($0) }
        bluetooth.onState = { emit($0) }
        var selected: DJIDevice?
        bluetooth.onDevices = { devices in
          let candidates = devices.filter { $0.model == 0x78 || $0.productType == 137 }
          if candidates.count == 1 { selected = candidates[0] }
        }
        bluetooth.scan()
        let deadline = ContinuousClock.now.advanced(by: .seconds(30))
        while selected == nil && ContinuousClock.now < deadline {
          try await Task.sleep(for: .milliseconds(100))
        }
        guard let selected else {
          throw ProbeFailure.message("No unique Mavic 4 Pro found over Bluetooth.")
        }
        if mode == "inspect" {
          try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
          let target = output.appendingPathComponent("mac-ble-target-private.json")
          let data = try JSONSerialization.data(withJSONObject: [
            "name": selected.name, "model": Int(selected.model ?? 0), "rssi": selected.rssi,
            "identity_persisted": defaults.string(forKey: "mapleDJIMacProbe.identity") == identity,
            "identity_sha256": SHA256.hash(data: Data(identity.utf8)).map {
              String(format: "%02x", $0)
            }.joined(),
          ])
          try data.write(to: target, options: .atomic)
          try FileManager.default.setAttributes(
            [.posixPermissions: 0o600], ofItemAtPath: target.path)
          emit("Selected Bluetooth target details saved privately; no pairing request sent.")
          return
        }
        _ = try await bluetooth.connect(selected.id, identity: identity)
        emit("Mac Bluetooth approval completed; credentials were not logged.")
      }
      if mode != "http-original" { try await link.open(identity: identity) }
      let receipt: DJIOriginalReceipt
      if isOriginal {
        receipt = try await DJIOriginalTransfer().download(
          path: args[2], storage: storage, directory: output
        ) { _, _ in }
      } else {
        let page = try await link.catalogue(cursor: UInt32(storage) << 30 | 1)
        print(
          "Catalogue: \(page.photos.count) DNG candidates; \(page.panoramas.count) panorama entries."
        )
        guard mode == "component" || mode == "component-original" else { return }
        guard let group = page.panoramas.first(where: { ($0.sourceCount ?? 0) > 0 }) else {
          throw ProbeFailure.message("No panorama with a verified component count was returned.")
        }
        receipt = try await link.firstPanoramaSource(
          group, directory: output, kind: mode == "component-original" ? .original : .pano
        ) { _, _ in }
      }
      print(
        "Received \(receipt.format.rawValue), \(receipt.width) × \(receipt.height), \(receipt.bytes) bytes."
      )
      print("SHA-256: \(receipt.sha256)\nSaved: \(receipt.url.path)")
      if mode == "component" || mode == "component-original", receipt.format != .dng {
        print("JPEG response does not establish access to panorama RAW originals.")
      }
    } catch {
      emit("Test failed: \(error.localizedDescription)")
      exit(1)
    }
  }

  private static func emit(_ message: String) {
    print("\(Date.now.formatted(.iso8601)) \(message)")
    fflush(stdout)
  }
}
