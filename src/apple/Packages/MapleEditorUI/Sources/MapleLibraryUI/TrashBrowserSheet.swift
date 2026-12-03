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
  let onDismiss: () -> Void
  @State private var rows: [TrashBrowserRow] = []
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
        Text(
          "Restored items go back to their original folder — 30-day auto-purge applies here (not to your OS Trash)."
        )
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
    .frame(minWidth: 460, minHeight: 380)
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
    } else {
      List(rows) { row in rowView(row) }
        .listStyle(.plain)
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
    rows = await onLoad()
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

  /// Shared outcome handling for both single-row actions.
  @MainActor
  private func apply(
    _ outcome: TrashRowActionOutcome, to row: TrashBrowserRow, failureFallback: String
  ) {
    switch outcome {
    case .succeeded:
      rows.removeAll { $0.id == row.id }
      errorMessage = nil
    case .failed(let message):
      errorMessage = message.isEmpty ? failureFallback : message
    }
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
