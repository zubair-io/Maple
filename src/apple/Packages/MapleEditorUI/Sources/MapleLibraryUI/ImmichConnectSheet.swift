// ImmichConnectSheet.swift — adds an Immich server from Settings → Sources
// (#6259). The address and key are checked against the server before
// anything is saved, so a server listed there is one that answered.

import MapleLibrary
import SwiftUI

public struct ImmichConnectSheet: View {
  let onConnected: (ImmichServer) -> Void
  let onCancel: () -> Void

  public init(onConnected: @escaping (ImmichServer) -> Void, onCancel: @escaping () -> Void) {
    self.onConnected = onConnected
    self.onCancel = onCancel
  }

  @State private var address = ""
  @State private var apiKey = ""
  @State private var isConnecting = false
  @State private var errorText: String?

  public var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      Text("Connect to Immich")
        .font(.title3).bold()
      Form {
        TextField("Server address (e.g. photos.example.com)", text: $address)
          .autocorrectionDisabled()
          #if os(iOS)
            .textInputAutocapitalization(.never)
            .keyboardType(.URL)
          #endif
          .accessibilityIdentifier("immichConnect.address")
        SecureField("API key", text: $apiKey)
          .accessibilityIdentifier("immichConnect.apiKey")
      }
      Text(Self.keyHelp)
        .font(.caption)
        .foregroundStyle(.secondary)
      if let errorText {
        Text(errorText)
          .font(.caption)
          .foregroundStyle(.red)
          .accessibilityIdentifier("immichConnect.error")
      }
      HStack {
        Spacer()
        Button("Cancel", action: onCancel)
          .keyboardShortcut(.cancelAction)
        Button(isConnecting ? "Connecting…" : "Connect") {
          Task { await connect() }
        }
        .keyboardShortcut(.defaultAction)
        .disabled(isConnecting || address.isEmpty || apiKey.isEmpty)
        .accessibilityIdentifier("immichConnect.connect")
      }
    }
    .padding(20)
    .frame(minWidth: 380)
  }

  static let keyHelp =
    "Create a key in Immich under Account Settings → API Keys. Maple needs asset read, view, "
    + "download and update, and album read. To send edits back it also needs asset upload, "
    + "stack create and album asset create."

  private func connect() async {
    isConnecting = true
    defer { isConnecting = false }
    do {
      onConnected(try await ImmichServerStore.connect(address: address, apiKey: apiKey))
    } catch {
      errorText = error.localizedDescription
    }
  }
}
