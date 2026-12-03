// TrashBrowserSheet.swift — in-app Trash browsing/restore UI (#2653) for
// `.maple/trash`-backed sources (iOS/iPadOS Filesystem, SMB).
// macOS Filesystem never presents this — Finder's own Trash is the UI for
// it (see `AppShell+Trash.swift`'s file header).
//
// Business logic (listing, restore, permanent delete — each source-kind
// routed to its own MapleCore engine) lives in
// `AppShell+Trash.swift`; this view is a thin list bound to closures, same
// separation as every other sheet in this app ("AppShell owns actions,
// views declarative").

import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

struct TrashBrowserSheet: View {
  let context: TrashBrowserContext
  let onLoad: () async -> [TrashBrowserRow]
  let onRestore: (TrashBrowserRow) async -> TrashRowActionOutcome
  let onPermanentlyDelete: (TrashBrowserRow) async -> TrashRowActionOutcome
  /// Restores every item trashed from one folder, given the folder's path.
  /// With it the list is grouped by folder, each group with its own
  /// Restore Folder; `nil` leaves the list flat.
  var onRestoreFolder: ((String) async -> TrashRowActionOutcome)? = nil
  let onDismiss: () -> Void
  @State private var rows: [TrashBrowserRow] = []
  @State private var loads = TrashBrowserLoads()
  /// A set: two groups' restores can run at once, each with its own spinner.
  @State private var busyFolderIDs: Set<String> = []
  @State private var notice: String?
  @State private var isLoading = true
  @State private var busyID: String?
  @State private var errorMessage: String?
  @State private var pendingPermanentDelete: TrashBrowserRow?

  private static let dateStyle: Date.FormatStyle = .init(date: .abbreviated, time: .omitted)

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      VStack(alignment: .leading, spacing: 4) {
        Text("Trash — \(context.title)")
          .font(MapleTokens.Typography.sheetTitle)
          .foregroundStyle(MapleTokens.textMain)
        Text(subtitle)
          .font(MapleTokens.Typography.body)
          .foregroundStyle(MapleTokens.textMuted)
      }
      .padding(20)

      Divider()

      if let errorMessage {
        Text(errorMessage)
          .font(.system(size: 11))
          .foregroundStyle(MapleTokens.errorText)
          .padding(10)
      }

      if let notice {
        MuiToast(
          variant: .info, message: notice, autoDismissMs: nil, dismissed: { self.notice = nil }
        )
        .id(notice)
        .padding(10)
        .accessibilityIdentifier("trashBrowser.notice")
      }

      content

      Divider()

      HStack {
        Spacer()
        Button("Done", action: onDismiss)
          .keyboardShortcut(.defaultAction)
          .accessibilityIdentifier("trashBrowser.done")
      }
      .padding(16)
    }
    .sheetMinimumSize(width: 460, height: 380)
    .task(id: context.id) { await reload() }
    // `presenting:` (review finding, jules): SwiftUI runs the dialog's
    // dismissal — which flips `isPresented` false and, via our
    // `Binding`'s setter, nils `pendingPermanentDelete` — BEFORE the
    // tapped button's own action closure executes. A closure that read
    // `pendingPermanentDelete` at action time (the prior shape) always
    // saw it already `nil` and silently no-opped instead of deleting.
    // `presenting:` hands the row to the actions closure AS A
    // PARAMETER, captured at dialog-presentation time, so the action
    // no longer depends on state that dismissal has already cleared.
    .confirmationDialog(
      "Delete Permanently",
      isPresented: Binding(
        get: { pendingPermanentDelete != nil },
        set: { if !$0 { pendingPermanentDelete = nil } }
      ),
      titleVisibility: .visible,
      presenting: pendingPermanentDelete
    ) { row in
      Button("Delete Permanently", role: .destructive) {
        Task { await permanentlyDelete(row) }
      }
      Button("Cancel", role: .cancel) {}
    } message: { _ in
      Text("This item will be permanently deleted and cannot be recovered.")
    }
  }

  private var subtitle: String {
    if case .host = context { return "Restored items go back to their original folder." }
    return
      "Restored items go back to their original folder — 30-day auto-purge applies here (not to your OS Trash)."
  }

  private var groups: [TrashBrowserGrouping.Group]? {
    onRestoreFolder == nil ? nil : TrashBrowserGrouping.groups(for: rows)
  }

  @ViewBuilder
  private var content: some View {
    if isLoading {
      VStack {
        Spacer()
        ProgressView()
        Spacer()
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
    } else if rows.isEmpty {
      VStack(spacing: 8) {
        MuiIcon(name: "delete", size: .xl)
          .font(.system(size: 36))
          .foregroundStyle(MapleTokens.textMuted)
        Text("Trash is empty")
          .font(MapleTokens.Typography.rowLabel)
          .foregroundStyle(MapleTokens.textMuted)
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
      .accessibilityIdentifier("trashBrowser.empty")
    } else if let groups {
      List {
        ForEach(groups) { group in
          if group.isRoot {
            ForEach(group.rows) { row in rowView(row) }
          } else {
            Section {
              ForEach(group.rows) { row in rowView(row) }
            } header: {
              folderHeader(group)
            }
          }
        }
      }
      .listStyle(.plain)
    } else {
      List(rows) { row in rowView(row) }
        .listStyle(.plain)
    }
  }

  private func folderHeader(_ group: TrashBrowserGrouping.Group) -> some View {
    HStack {
      Text(group.id)
        .font(MapleTokens.Typography.eyebrow)
        .foregroundStyle(MapleTokens.textMuted)
      Spacer()
      if busyFolderIDs.contains(group.id) {
        ProgressView().controlSize(.small)
      } else {
        Button("Restore Folder") { Task { await restoreFolder(group) } }
          .buttonStyle(.bordered)
          .controlSize(.small)
          .accessibilityIdentifier("trashBrowser.restoreFolder.\(group.id)")
      }
    }
  }

  @ViewBuilder
  private func rowView(_ row: TrashBrowserRow) -> some View {
    HStack(spacing: 10) {
      VStack(alignment: .leading, spacing: 2) {
        Text(row.displayName)
          .font(MapleTokens.Typography.rowLabel)
          .foregroundStyle(MapleTokens.textMain)
        if let date = row.trashedDate {
          Text("Trashed \(date, format: Self.dateStyle)")
            .font(MapleTokens.Typography.body)
            .foregroundStyle(MapleTokens.textMuted)
        }
      }
      Spacer()
      if busyID == row.id {
        ProgressView().controlSize(.small)
      } else {
        Button("Restore") { Task { await restore(row) } }
          .buttonStyle(.bordered)
          .accessibilityIdentifier("trashBrowser.restore.\(row.id)")
        Button(role: .destructive) {
          pendingPermanentDelete = row
        } label: {
          MuiIcon(name: "delete", size: .sm)
        }
        .buttonStyle(.bordered)
        .accessibilityIdentifier("trashBrowser.deletePermanently.\(row.id)")
        .accessibilityLabel("Delete Permanently")
      }
    }
    .accessibilityIdentifier("trashBrowser.row.\(row.displayName)")
  }

  // @MainActor on every async method below that touches @State: a
  // SwiftUI View is not globally actor-isolated in Swift 5 mode
  // (`Package.swift` pins `swiftLanguageModes: [.v5]`) and `.task`/`Task {
  // }` take @Sendable closures, so an unannotated async method resuming
  // after an `await` can mutate `@State` off the main actor and trigger
  // "Publishing changes from background thread" (Copilot review, PR
  // #3178).

  @MainActor
  private func reload() async {
    isLoading = true
    // Two folders restored at once each load the list again, and a row can
    // be restored meanwhile: an older listing must not bring either back.
    guard let loaded = await loads.latest(onLoad) else { return }
    rows = loaded
    isLoading = false
  }

  @MainActor
  private func restore(_ row: TrashBrowserRow) async {
    busyID = row.id
    let outcome = await onRestore(row)
    busyID = nil
    apply(
      outcome, to: row,
      failureFallback:
        "Couldn't restore \"\(row.displayName)\" — the original location may no longer be reachable."
    )
  }

  @MainActor
  private func permanentlyDelete(_ row: TrashBrowserRow) async {
    busyID = row.id
    let outcome = await onPermanentlyDelete(row)
    busyID = nil
    apply(outcome, to: row, failureFallback: "Couldn't permanently delete \"\(row.displayName)\".")
  }

  /// A folder restore can succeed for some of its items and fail for the
  /// rest, so the list is loaded again whatever the outcome. The folder stays
  /// busy through that reload, or a second tap could restore it twice.
  @MainActor
  private func restoreFolder(_ group: TrashBrowserGrouping.Group) async {
    guard let onRestoreFolder, !busyFolderIDs.contains(group.id) else { return }
    busyFolderIDs.insert(group.id)
    let outcome = await onRestoreFolder(group.id)
    notice = nil
    switch outcome {
    case .succeeded:
      errorMessage = nil
    case .kept(let message):
      errorMessage = nil
      notice = message
    case .stale(let reason):
      errorMessage = reason
    case .failed(let message):
      errorMessage = message.isEmpty ? "Couldn't restore \"\(group.id)\"." : message
    }
    await reload()
    busyFolderIDs.remove(group.id)
  }

  /// Shared outcome handling for both single-row actions.
  @MainActor
  private func apply(
    _ outcome: TrashRowActionOutcome, to row: TrashBrowserRow, failureFallback: String
  ) {
    notice = nil
    switch outcome {
    case .succeeded:
      remove(row)
      errorMessage = nil
    case .kept(let message):
      remove(row)
      errorMessage = nil
      notice = message
    case .stale(let reason):
      remove(row)
      errorMessage = reason
    case .failed(let message):
      errorMessage = message.isEmpty ? failureFallback : message
    }
  }

  @MainActor
  private func remove(_ row: TrashBrowserRow) {
    rows.removeAll { $0.id == row.id }
    loads.noteRemoved(row)
  }
}

// MARK: - Previews

#Preview("SMB") {
  TrashBrowserSheet(
    context: .smb(.init(host: "nas.local", share: "Photos", username: "user")),
    onLoad: {
      [
        TrashBrowserRow(
          local: TrashedItem(
            id: "1", primaryPath: "/trash/IMG_1.dng", sidecarPath: nil,
            originalRelativePath: "2024/Paris/IMG_1.dng", trashedDate: Date(), size: 1024
          ))
      ]
    },
    onRestore: { _ in .succeeded },
    onPermanentlyDelete: { _ in .succeeded },
    onDismiss: {}
  )
}
