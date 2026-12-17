import MapleDJI
import MapleUI
import SwiftUI
import UIKit

struct DJIPanoramaImportView: View {
  let connect: () -> Void
  let connection: DJIConnectionProbe
  @State private var model = DJIPanoramaImportProbe()
  @State private var folderName = "DJI originals"
  @State private var exporting = false
  @Environment(\.scenePhase) private var scenePhase

  var body: some View {
    NavigationStack {
      Form {
        Section("1 · Connect") {
          Text("Photos & panorama originals").font(.title2.weight(.semibold))
          Text(
            "Connect to the drone’s Wi-Fi, then return to Import. Keep the aircraft powered on and this app open."
          )
          .font(.footnote).foregroundStyle(.secondary)
          MuiButton(label: "Connect to drone", disabled: model.busy, action: connect)
            .accessibilityIdentifier("pano.connect")
        }
        Section("2 · Find originals") {
          Picker("Drone storage", selection: $model.storage) {
            Text("Internal").tag(1)
            Text("microSD").tag(0)
            Text("SSD").tag(2)
          }.disabled(model.busy).accessibilityIdentifier("pano.storage")
          MuiButton(label: "Find photos and panoramas", variant: .primary, disabled: model.busy) {
            model.findFolders(connection: connection)
          }.accessibilityIdentifier("pano.discover")
          Text(
            "No USB or filenames needed. This proof of concept checks standard DJI folder names; custom names and orphaned directory prefixes are not covered."
          )
          .font(.caption).foregroundStyle(.secondary)
        }
        if !model.items.isEmpty {
          Section("3 · Select originals") {
            HStack {
              Text("\(model.selected.count) of \(model.items.count) items selected")
              Spacer()
              MuiButton(
                label: model.selected.count == model.items.count ? "Clear all" : "Select all",
                disabled: model.busy
              ) { model.selectAll() }
              .accessibilityIdentifier("pano.selectAll")
            }
            MuiInput(
              value: $folderName, accessibilityLabel: "Import folder name",
              placeholder: "New import folder"
            )
            .accessibilityIdentifier("pano.folderName")
            Text(
              "Normal DNGs and panoramas are grouped by file date. A panorama includes all its original DNGs. Items without a date appear separately."
            )
            .font(.footnote).foregroundStyle(.secondary)
          }
          ForEach(days) { day in
            Section {
              ForEach(day.folders) { folder in
                Toggle(
                  isOn: Binding(
                    get: { model.selected.contains(folder.id) },
                    set: { _ in model.toggle([folder.id]) })
                ) {
                  VStack(alignment: .leading, spacing: 4) {
                    Text(folder.name).font(.headline)
                    Text(folder.isPanorama ? "Panorama · all original DNGs" : "Original DNG photo")
                      .font(.caption).foregroundStyle(
                        .secondary)
                  }
                }
                .disabled(model.busy)
                .accessibilityIdentifier("pano.folder.\(folder.name)")
              }
            } header: {
              HStack {
                Text(day.label)
                Spacer()
                MuiButton(
                  label: day.ids.isSubset(of: model.selected) ? "Clear date" : "Select date",
                  disabled: model.busy
                ) { model.toggle(day.ids) }
                .accessibilityLabel(
                  "\(day.ids.isSubset(of: model.selected) ? "Clear" : "Select") all originals for \(day.label)"
                )
                .accessibilityIdentifier("pano.date.\(day.id)")
              }
            }
          }
        }
        if let directory = model.exportDirectory {
          Section(model.complete ? "Import complete" : "Downloaded files") {
            Text("\(model.completedFiles) originals copied. Camera files were not changed.")
            Text("Files → On My iPhone → Maple DJI Probe → DJI Imports")
              .font(.footnote).foregroundStyle(.secondary)
            MuiButton(
              label: model.complete ? "Save folder to Files" : "Save completed files",
              disabled: model.busy
            ) {
              exporting = true
            }.accessibilityIdentifier("pano.export")
            Text(directory.lastPathComponent).font(.caption).textSelection(.enabled)
          }
        }
      }
      .navigationTitle("Import from DJI")
      .toolbar {
        ToolbarItem(placement: .topBarTrailing) {
          Text(
            "Build \(Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "")"
          )
          .font(.caption).foregroundStyle(.secondary)
        }
      }
      .safeAreaInset(edge: .bottom, spacing: 0) { feedback }
      .sheet(isPresented: $exporting) {
        if let directory = model.exportDirectory {
          PanoramaFolderExporter(directory: directory, presented: $exporting)
        }
      }
      .onChange(of: model.storage) { _, _ in model.storageChanged() }
      .onChange(of: scenePhase) { _, phase in
        if phase == .background, model.busy { model.cancel() }
      }
    }.preferredColorScheme(.dark)
  }

  private var feedback: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      Text(model.failure ?? model.status)
        .foregroundStyle(model.failure == nil ? MuiTokens.textMain : MuiTokens.errorText)
        .font(.subheadline)
        .accessibilityIdentifier(model.failure == nil ? "pano.status" : "pano.failure")
      if model.busy {
        if model.total > 0 {
          ProgressView(value: Double(model.done), total: Double(model.total))
            .accessibilityLabel("Panorama import progress")
        } else {
          ProgressView()
        }
        HStack {
          Text("\(model.completedFiles) originals downloaded").font(.caption)
          Spacer()
          MuiButton(label: "Stop") { model.cancel() }.accessibilityIdentifier("pano.cancel")
        }
      } else if !model.selected.isEmpty {
        MuiButton(
          label:
            "Download \(model.selected.count) selected item\(model.selected.count == 1 ? "" : "s")",
          variant: .primary,
          disabled: folderName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        ) { model.download(name: folderName) }
        .accessibilityIdentifier("pano.download")
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .padding(MuiTokens.spacingMd)
    .background(MuiTokens.surface)
    .overlay(alignment: .top) { Divider() }
  }

  private struct Day: Identifiable {
    let date: Date?
    let folders: [DJIImportItem]
    var id: String { date.map { String($0.timeIntervalSince1970) } ?? "unknown" }
    var label: String { date?.formatted(date: .abbreviated, time: .omitted) ?? "Date unavailable" }
    var ids: Set<String> { Set(folders.map(\.id)) }
  }
  private var days: [Day] {
    Dictionary(grouping: model.items) { folder in
      folder.fileDate.map { Calendar.current.startOfDay(for: $0) }
    }
    .map { Day(date: $0.key, folders: $0.value) }
    .sorted { ($0.date ?? .distantPast) > ($1.date ?? .distantPast) }
  }
}

private struct PanoramaFolderExporter: UIViewControllerRepresentable {
  let directory: URL
  @Binding var presented: Bool
  func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
    let picker = UIDocumentPickerViewController(forExporting: [directory], asCopy: true)
    picker.delegate = context.coordinator
    return picker
  }
  func updateUIViewController(_ controller: UIDocumentPickerViewController, context: Context) {}
  func makeCoordinator() -> Coordinator { Coordinator(self) }
  final class Coordinator: NSObject, UIDocumentPickerDelegate {
    let parent: PanoramaFolderExporter
    init(_ parent: PanoramaFolderExporter) { self.parent = parent }
    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
      parent.presented = false
    }
    func documentPicker(
      _ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]
    ) {
      parent.presented = false
    }
  }
}
