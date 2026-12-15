import MapleDJI
import MapleUI
import SwiftUI
import UniformTypeIdentifiers

struct DJIProbeView: View {
  @Bindable var probe: DJIConnectionProbe
  @State private var ssid = ""
  @State private var password = ""
  @State private var path = ""
  @State private var storage = 1
  @State private var diagnosticURL: URL?
  @State private var exportError: String?
  @State private var pickingReference = false
  @Environment(\.scenePhase) private var scenePhase

  var body: some View {
    NavigationStack {
      Form {
        Section {
          Text("Mavic 4 Pro → iPad")
            .font(.title2.weight(.semibold))
          Text("Experimental connection test · #5877")
            .foregroundStyle(.secondary)
          Text(
            "Power on the drone and keep it grounded. Close DJI Fly before connecting here. Keep this app open during the test."
          )
          HStack {
            MuiButton(label: "Find drone", variant: .primary, disabled: probe.busy) { probe.scan() }
              .accessibilityIdentifier("dji.scan")
            MuiButton(
              label: "Disconnect"
            ) { probe.cancel() }
            .accessibilityIdentifier("dji.disconnect")
          }
          if probe.scanning {
            Text("Scanning nearby DJI devices. Choose your aircraft below.").font(.footnote)
          }
        }
        if !probe.devices.isEmpty {
          Section("Nearby DJI devices") {
            ForEach(probe.devices) { device in
              VStack(alignment: .leading, spacing: 8) {
                Text(device.name).font(.headline)
                Text(deviceDescription(device)).font(.caption).foregroundStyle(.secondary)
                MuiButton(label: "Connect to \(device.name)", disabled: probe.busy) {
                  probe.connect(device)
                }
              }.padding(.vertical, 4)
            }
          }
        }
        Section("Manual Wi-Fi") {
          Text(
            "Use this if Bluetooth credentials are unavailable. Enter the drone's network details, or join its network in Settings and continue below. Media-session compatibility still needs testing."
          )
          .font(.footnote).foregroundStyle(.secondary)
          MuiInput(
            value: $ssid, accessibilityLabel: "Drone Wi-Fi name", placeholder: "Exact network name",
            autocorrectionDisabled: true)
          MuiInput(
            value: $password, accessibilityLabel: "Drone Wi-Fi password",
            placeholder: "Wi-Fi passphrase", secure: true, autocorrectionDisabled: true)
          MuiButton(
            label: "Join drone Wi-Fi", disabled: probe.busy || ssid.isEmpty || password.isEmpty
          ) {
            probe.joinManual(ssid: ssid, password: password)
            password = ""
          }.accessibilityIdentifier("dji.join")
          MuiButton(label: "Use current Wi-Fi", disabled: probe.busy) { probe.useCurrentWiFi() }
            .accessibilityIdentifier("dji.currentWiFi")
        }
        Section("Photo catalogue") {
          Picker("Catalogue storage", selection: $probe.catalogueStorage) {
            Text("Internal").tag(1)
            Text("microSD").tag(0)
            Text("SSD").tag(2)
          }.disabled(probe.busy)
          MuiButton(label: "Read photo list", disabled: probe.busy || !probe.canBrowse) {
            probe.reloadPhotos()
          }
          if let group = probe.panorama {
            Text("Panorama originals / \(group.name)").font(.headline)
            MuiButton(label: "Back to photo catalogue", disabled: probe.busy) {
              probe.closePanorama()
            }.accessibilityIdentifier("dji.backFromPanorama")
          }
          ForEach(probe.panoramas) { group in
            VStack(alignment: .leading, spacing: 8) {
              Label(group.name, systemImage: "folder")
              if let count = group.sourceCount, count > 0 {
                MuiButton(
                  label: "Test first panorama original", variant: .primary,
                  disabled: probe.busy || !probe.canBrowse
                ) {
                  probe.testPanoramaOriginal(group)
                }.accessibilityLabel("Test first original component for panorama \(group.name)")
                Text(
                  "The drone declares \(count) component(s), which may be the stitched output. This test checks whether RAW source data is available."
                )
                .font(.caption).foregroundStyle(.secondary)
              }
              if let photo = group.photo {
                MuiButton(label: "Download panorama JPEG", disabled: probe.busy || !probe.canBrowse)
                {
                  probe.download(photo)
                }.accessibilityLabel("Download original panorama JPEG for \(group.name)")
              }
              MuiButton(label: "Retry source-folder list", disabled: probe.busy || !probe.canBrowse)
              {
                probe.openPanorama(group)
              }.accessibilityLabel("Open originals for panorama \(group.name)")
            }
          }
          if !probe.panoramas.isEmpty {
            Text(
              "Download the panorama JPEG, or open its source group to look for DNG and JPEG originals. Files are copied without re-encoding."
            )
            .font(.footnote).foregroundStyle(.secondary)
          }
          if !probe.photos.isEmpty {
            Text(
              "Downloads use the original paths returned by the drone. Older catalogue formats list candidates that need a RAW companion."
            )
            .font(.footnote).foregroundStyle(.secondary)
            ForEach(probe.photos) { photo in
              HStack {
                VStack(alignment: .leading) {
                  Text(photo.stem).font(.headline)
                  Text(
                    photo.originalPath.map {
                      $0.split(separator: "/").dropLast().joined(separator: "/")
                    } ?? (photo.storage == 0 ? "microSD" : "Internal storage")
                  ).font(.caption)
                }
                Spacer()
                MuiButton(label: "Download \(photo.format.rawValue)", disabled: probe.busy) {
                  probe.download(photo)
                }
                .accessibilityLabel("Download original \(photo.format.rawValue) for \(photo.stem)")
              }
            }
          }
          if probe.panorama == nil, probe.canBrowse {
            MuiButton(label: "Load older photos and panoramas", disabled: probe.busy) {
              probe.olderPhotos()
            }
          }
        }
        Section("Test a known original") {
          Text(
            "If the catalogue fails, enter the exact DCIM path from your SD card. This requests .DNG explicitly, so a JPEG companion cannot silently replace the RAW."
          )
          .font(.footnote).foregroundStyle(.secondary)
          MuiInput(
            value: $path, accessibilityLabel: "Original DNG path",
            placeholder: "DCIM/100MEDIA/DJI_0001.DNG", monospaced: true,
            autocorrectionDisabled: true
          )
          .accessibilityIdentifier("dji.path")
          Picker("Storage", selection: $storage) {
            Text("microSD").tag(0)
            Text("Internal").tag(1)
            Text("SSD").tag(2)
          }.accessibilityIdentifier("dji.storage")
          MuiButton(
            label: "Download original DNG", variant: .primary, disabled: probe.busy || path.isEmpty
          ) {
            probe.download(path: path, storage: storage)
          }.accessibilityIdentifier("dji.download")
        }
        if let receipt = probe.downloaded {
          Section("Received original") {
            Text(
              "\(receipt.format.rawValue) · \(receipt.width) × \(receipt.height) · \(receipt.bytes) bytes"
            )
            Text("SHA-256").font(.caption).foregroundStyle(.secondary)
            Text(receipt.sha256).font(.caption.monospaced()).textSelection(.enabled)
            ShareLink("Save or open original", item: receipt.url)
              .accessibilityIdentifier("dji.shareDNG")
            MuiButton(label: "Compare with SD-card original", disabled: probe.busy) {
              pickingReference = true
            }
            Text(
              "A matching SHA-256 and byte count prove that the downloaded file matches your selected original. Downloads are kept in Files → On My iPad → Maple DJI Probe → DJI Imports."
            )
            .font(.footnote).foregroundStyle(.secondary)
          }
        }
        Section("Diagnostics") {
          Text(
            "Reports omit Wi-Fi credentials, Bluetooth payloads, serial numbers and pairing identities."
          )
          .font(.footnote).foregroundStyle(.secondary)
          MuiButton(label: "Prepare diagnostic report") {
            do {
              diagnosticURL = try probe.exportDiagnostics()
              exportError = nil
            } catch { exportError = "Could not write the diagnostic report." }
          }.accessibilityIdentifier("dji.report")
          if let diagnosticURL { ShareLink("Share diagnostic report", item: diagnosticURL) }
          if let exportError { Text(exportError).foregroundStyle(MuiTokens.errorText) }
          Text(probe.events.suffix(15).joined(separator: "\n"))
            .font(.caption.monospaced()).textSelection(.enabled)
        }
      }
      .navigationTitle("Maple DJI Probe")
      .safeAreaInset(edge: .bottom, spacing: 0) { operationFeedback }
      .fileImporter(isPresented: $pickingReference, allowedContentTypes: [.rawImage, .jpeg, .data])
      {
        result in
        switch result {
        case .success(let url): probe.compareOriginal(url)
        case .failure: exportError = "No reference file was selected."
        }
      }
      .onChange(of: scenePhase) { _, phase in
        if phase == .background {
          probe.cancel()
          password = ""
        }
      }
    }
    .preferredColorScheme(.dark)
  }

  private var operationFeedback: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      Text(probe.failure ?? probe.status)
        .font(.subheadline)
        .foregroundStyle(probe.failure == nil ? MuiTokens.textMain : MuiTokens.errorText)
        .accessibilityIdentifier(probe.failure == nil ? "dji.status" : "dji.failure")
      if let group = probe.panoramas.first(where: { ($0.sourceCount ?? 0) > 0 }), probe.canBrowse {
        MuiButton(label: "Test panorama RAW original", variant: .primary, disabled: probe.busy) {
          probe.testPanoramaOriginal(group)
        }.accessibilityIdentifier("dji.testFirstPanoramaOriginal")
      }
      if probe.busy {
        HStack {
          ProgressView().accessibilityLabel("Import operation in progress")
          if probe.receivedBytes > 0 {
            Text(
              "\(ByteCountFormatter.string(fromByteCount: probe.receivedBytes, countStyle: .file)) received"
            )
            .font(.caption)
          }
        }
        if probe.expectedBytes > 0 {
          ProgressView(value: Double(probe.receivedBytes), total: Double(probe.expectedBytes))
        }
      } else if let receipt = probe.downloaded, probe.failure == nil {
        ShareLink("Save or open \(receipt.format.rawValue)", item: receipt.url)
          .accessibilityIdentifier("dji.currentResultShare")
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .padding(MuiTokens.spacingMd)
    .background(MuiTokens.surface)
    .overlay(alignment: .top) { Divider() }
  }

  private func deviceDescription(_ device: DJIDevice) -> String {
    let model = device.model.map { String(format: "model 0x%04x", $0) } ?? "new or unknown model"
    let product = device.productType.map { " · product \($0)" } ?? ""
    return "\(model)\(product) · \(device.rssi) dBm · confirm this is your aircraft"
  }
}
