// ExportPanel.swift — Export panel presented from the editor's Share button.
//
// macOS: `NSSavePanel` picks the destination. iOS / iPadOS: the render is
// staged as a file and handed to the system share sheet so it can land in
// Files, Photos, AirDrop, etc. (#3403). State + the staging logic live in
// `ExportPanel+VM.swift`.
//
// #3450: a full-quality bake is seconds of work, so the panel says so — a
// Maple UI Spinner row while it runs (spinner.md § inline-next-to-a-label,
// the same treatment the folder-move sheet uses) and a Cancel that cancels
// the task rather than only closing the sheet.

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

public struct ExportPanel: View {
  let session: EditSession

  public init(session: EditSession) {
    self.session = session
  }
  @Environment(\.dismiss) private var dismiss
  @State private var vm = ExportPanelVM()
  #if os(macOS)
    @State private var showsRecipes = false
  #endif

  public var body: some View {
    NavigationStack {
      Form {
        #if os(macOS)
          Section("Saved export recipes") {
            Button("Saved recipes and export queue…") { showsRecipes = true }
              .accessibilityIdentifier("export-open-recipes")
          }
        #endif
        Section("Format") {
          Picker("Format", selection: $vm.format) {
            ForEach(ExportFileFormat.allCases, id: \.self) { fmt in
              Text(fmt.displayName).tag(fmt)
            }
          }
          .pickerStyle(.segmented)
        }

        Section("Resolution") {
          Picker("Resolution", selection: $vm.sizeOption) {
            ForEach(ExportSizeOption.allCases, id: \.self) { opt in
              Text(vm.sizeOptionTitle(opt, session: session)).tag(opt)
            }
          }
          .pickerStyle(.segmented)
          .accessibilityIdentifier("export-size-picker")
        }

        if vm.showsQualityControl {
          Section("Quality") {
            HStack {
              Slider(value: $vm.quality, in: 0.5...1.0)
              Text("\(Int(vm.quality * 100))%")
                .font(.system(.caption, design: .monospaced))
                .frame(width: 36)
            }
          }
        }

        Section("Output") {
          #if os(macOS)
            Text("File: \(vm.outputFileName(for: session.asset))")
              .foregroundStyle(.secondary)
          #else
            Text("File: \(vm.resolvedOutputFileName ?? vm.outputFileName(for: session.asset))")
              .foregroundStyle(.secondary)
          #endif
          Text(vm.outputDimensionsDescription(for: session))
            .foregroundStyle(.secondary)
        }

        if let server = immichServer {
          Section {
            Button("Send JPEG to Immich") { sendToImmich(server: server) }
              .disabled(vm.isExporting)
              .accessibilityIdentifier("export-send-immich")
            if vm.sentToImmich {
              MuiText("Sent. It's stacked on top of the original in Immich.", color: .muted)
                .accessibilityIdentifier("export-sent-immich")
            }
          } header: {
            Text("Immich")
          } footer: {
            Text("Uses the resolution and quality above. The original stays as it is.")
          }
        }

        if vm.isExporting {
          Section {
            HStack(spacing: MapleTokens.Spacing.iconLabelGap) {
              MuiSpinner(size: .sm, label: "Exporting")
              MuiText(
                vm.sizeOption == .fast ? "Rendering fit size…" : "Rendering at full quality…",
                color: .muted
              )
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("export-progress")
          }
        }

        if let err = vm.exportError {
          Section {
            Text(err).foregroundStyle(.red).font(.caption)
          }
        }
      }
      .navigationTitle("Export")
      #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
      #endif
      .toolbar {
        ToolbarItem(placement: .cancellationAction) {
          // While a bake is running the same slot stops it instead of
          // closing the sheet — a sheet dismissed mid-export would leave
          // the render burning CPU for a file nobody will receive.
          Button("Cancel") {
            if vm.isExporting {
              vm.cancelExport()
            } else {
              dismiss()
            }
          }
          .accessibilityIdentifier("export-cancel")
        }
        ToolbarItem(placement: .confirmationAction) {
          Button(vm.isExporting ? "Exporting…" : "Export") { export() }
            .disabled(vm.isExporting)
            .accessibilityIdentifier("export-confirm")
        }
      }
    }
    #if os(macOS)
      // Window-sheet floor on the Mac only: a 420pt minimum is wider than
      // an iPhone sheet and pushed the toolbar buttons past its edges (#3403).
      .frame(minWidth: 420, minHeight: 280)
      .sheet(isPresented: $showsRecipes) {
        NativeExportRecipePanel(assets: [session.asset]) { asset in
          guard asset.id == session.asset.id else {
            throw NativeExportError.message("The selected photo changed.")
          }
          return session
        }
      }
    #else
      .task(id: vm.format) {
        await vm.refreshOutputFileName(for: session.asset)
      }
      .sheet(item: $vm.stagedFile) { file in
        ExportShareSheet(fileURL: file.url) { completed in
          vm.finishSharing(completed: completed)
          if completed {
            dismiss()
          } else {
            Task { await vm.refreshOutputFileName(for: session.asset) }
          }
        }
        .presentationDetents([.medium, .large])
      }
    #endif
  }

  private var immichServer: URL? {
    guard case .immich(let server) = session.asset.thumbnailProvenance else { return nil }
    return server
  }

  private func sendToImmich(server: URL) {
    guard let assetID = session.asset.stableID else { return }
    let culling = session.culling
    vm.beginSendingToImmich(session: session) { fileURL, fileName in
      guard let client = ImmichServerStore.client(for: server) else {
        throw ImmichError.unauthorized
      }
      _ = try await ImmichSendBack.send(
        jpeg: fileURL, fileName: fileName, originalAssetID: assetID, culling: culling,
        client: client)
    }
  }

  private func export() {
    #if os(macOS)
      // The save panel is modal and owns its own destination, so the Mac
      // keeps its one-shot shape; the render + encode behind it now hop
      // off the main actor too (`MapleExporter.encodeOffMainActor`).
      Task { @MainActor in
        await vm.begin {
          try await MapleExporter.exportWithSavePanel(session: session, options: vm.options)
        }.value
        if vm.exportError == nil { dismiss() }
      }
    #else
      vm.beginStagingForSharing(session: session)
    #endif
  }
}

// MARK: - Previews
//
// Issue #139 — Export sheet against a stub EditSession. Real export is
// gated behind the user pressing the toolbar button, which would fail
// because the preview asset has no bytes — that's intentional, the
// preview is for layout/state coverage only.

#Preview("Default") {
  ExportPanel(session: EditSession.preview())
}
