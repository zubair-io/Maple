// LibrarySourcesSettingsView.swift — app-level Settings → Sources (#2925).
//
// The counterpart to the sidebar's hiding rule. `LibrarySidebar` now drops
// a whole section when it has nothing connected — no "No local folders"
// placeholder, no childless SMB row — which also drops that section's "+"
// button. This page is where sources are registered and removed instead,
// and where a source that has gone unreachable is still visible.

import MapleCore
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI
import UniformTypeIdentifiers

struct LibrarySourcesSettingsView: View {

  @State private var folders: [SavedFolder] = []
  @State private var shares: [SMBCredentialStore.SavedShare] = []

  @State private var showFolderPicker = false
  @State private var showSMBSheet = false
  @State private var immichServers: [ImmichServer] = []
  @State private var showImmichSheet = false
  @State private var errorText: String?

  var body: some View {
    Form {
      foldersSection
      sharesSection
      immichSection
      footerSection
    }
    .formStyle(.grouped)
    .mapleSettingsBackground()
    .task { await refresh() }
    .fileImporter(
      isPresented: $showFolderPicker,
      allowedContentTypes: [.folder]
    ) { (result: Result<URL, Error>) in
      // Explicit `Result<URL, Error>` annotation is load-bearing, not
      // stylistic — see the same note on `AppShell`'s importer: without
      // it this call site resolves to a different `.fileImporter`
      // overload on macOS than on iOS.
      guard case .success(let url) = result else { return }
      Task { await addFolder(url) }
    }
    .sheet(isPresented: $showSMBSheet) {
      SMBPickerSheet(
        onConnect: { credentials in
          showSMBSheet = false
          Task { await addShare(credentials) }
        },
        onCancel: { showSMBSheet = false }
      )
    }
    .sheet(isPresented: $showImmichSheet) {
      ImmichConnectSheet(
        onConnected: { _ in
          showImmichSheet = false
          immichServers = ImmichServerStore.servers()
        },
        onCancel: { showImmichSheet = false }
      )
    }
  }

  // MARK: - Sections

  private var foldersSection: some View {
    Section {
      if folders.isEmpty {
        Text(LibrarySourcesVM.noFoldersCopy)
          .foregroundStyle(.secondary)
          .accessibilityIdentifier("librarySources.folders.empty")
      }
      ForEach(folders) { folder in
        sourceRow(
          title: folder.displayName,
          subtitle: LibrarySourcesVM.folderSubtitle(folder),
          identifier: "librarySources.folder.\(folder.path)",
          onRemove: {
            SavedFolderStore.remove(path: folder.path)
            folders = SavedFolderStore.load()
          }
        )
      }
      Button("Add Folder…") { showFolderPicker = true }
        .accessibilityIdentifier("librarySources.addFolder")
    } header: {
      Text("Local Folders")
    }
    .listRowBackground(MapleTokens.surface)
  }

  private var sharesSection: some View {
    Section {
      if shares.isEmpty {
        Text(LibrarySourcesVM.noSharesCopy)
          .foregroundStyle(.secondary)
          .accessibilityIdentifier("librarySources.shares.empty")
      }
      ForEach(shares, id: \.self) { share in
        sourceRow(
          title: LibrarySourcesVM.shareTitle(share),
          subtitle: LibrarySourcesVM.shareSubtitle(share),
          identifier: "librarySources.share.\(share.host).\(share.share)",
          onRemove: {
            Task {
              await SMBCredentialStore.shared.delete(share)
              shares = await SMBCredentialStore.shared.savedShares()
            }
          }
        )
      }
      Button("Add SMB Share…") { showSMBSheet = true }
        .accessibilityIdentifier("librarySources.addShare")
    } header: {
      Text("Network (SMB)")
    }
    .listRowBackground(MapleTokens.surface)
  }

  private var immichSection: some View {
    Section {
      if immichServers.isEmpty {
        Text(LibrarySourcesVM.noImmichCopy)
          .foregroundStyle(.secondary)
          .accessibilityIdentifier("librarySources.immich.empty")
      }
      ForEach(immichServers) { server in
        sourceRow(
          title: server.name,
          subtitle: server.id.absoluteString,
          identifier: "librarySources.immich.\(server.id.absoluteString)",
          onRemove: {
            ImmichServerStore.remove(server.id)
            immichServers = ImmichServerStore.servers()
          }
        )
      }
      Button("Add Immich Server…") { showImmichSheet = true }
        .accessibilityIdentifier("librarySources.addImmich")
    } header: {
      Text("Immich")
    }
    .listRowBackground(MapleTokens.surface)
  }

  private var footerSection: some View {
    Section {
      if let errorText {
        Text(errorText)
          .foregroundStyle(.red)
          .accessibilityIdentifier("librarySources.error")
      }
    } footer: {
      Text(LibrarySourcesVM.pageFooter)
    }
    .listRowBackground(MapleTokens.surface)
  }

  // MARK: - Rows

  private func sourceRow(
    title: String,
    subtitle: String,
    identifier: String,
    onRemove: @escaping () -> Void
  ) -> some View {
    HStack(alignment: .center, spacing: 10) {
      VStack(alignment: .leading, spacing: 2) {
        Text(title)
        Text(subtitle)
          .font(.caption.monospaced())
          .foregroundStyle(.secondary)
          .lineLimit(1)
          .truncationMode(.middle)
      }
      Spacer()
      Button(role: .destructive, action: onRemove) {
        MuiIcon(name: "do_not_disturb_on", size: .sm)
      }
      .buttonStyle(.borderless)
      .accessibilityLabel("Remove \(title)")
    }
    .accessibilityIdentifier(identifier)
  }

  // MARK: - Mutations

  private func refresh() async {
    folders = SavedFolderStore.load()
    shares = await SMBCredentialStore.shared.savedShares()
    immichServers = ImmichServerStore.servers()
  }

  /// Register a picked folder WITHOUT opening it in the grid. The sidebar
  /// picks it up from `SavedFolderStore.changedNotification`. Resolving a
  /// persistable bookmark is the whole job here: a path alone is useless
  /// to a sandboxed read on the next launch, which is why this mirrors
  /// `AppShell.loadFolder`'s bookmark step rather than writing
  /// a `SavedFolder` straight from the picker URL.
  private func addFolder(_ url: URL) async {
    guard !LibrarySourcesVM.isAlreadySaved(path: url.path, in: folders) else {
      errorText = "\(url.lastPathComponent) is already one of your sources."
      return
    }
    do {
      let bookmark = try SavedFolderBookmark.makeScopedBookmark(for: url)
      SavedFolderStore.upsert(
        SavedFolder(
          path: url.path,
          displayName: url.lastPathComponent,
          bookmark: bookmark,
          lastOpened: Date()
        ))
      folders = SavedFolderStore.load()
      errorText = nil
    } catch {
      errorText = error.localizedDescription
    }
  }

  /// Connect BEFORE saving, unlike `AppShell.connectSMB` which saves first
  /// so a failed connect still leaves a re-try-able entry in the sidebar.
  /// The trade is deliberate: this page's list IS the registration, so a
  /// share that never connected would sit here looking registered.
  private func addShare(_ credentials: SMBSource.Credentials) async {
    do {
      try await SMBSource().connect(credentials: credentials, remotePath: "/")
      try await SMBCredentialStore.shared.save(credentials)
      shares = await SMBCredentialStore.shared.savedShares()
      errorText = nil
    } catch {
      errorText = error.localizedDescription
    }
  }
}
