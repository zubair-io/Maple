// BatchMetadataSheet.swift — top-level sheet for the Batch Metadata editor.
// Presented as a modal sheet from AppShell when the user taps "Edit Metadata…"
// in the selecting bar or More. Hosts the two content sections + toolbar.
//
// Ticket #1629 / epic #1575.

import SwiftUI
import MapleLibrary

// MARK: - BatchMetadataSheet

public struct BatchMetadataSheet: View {
    @Bindable var vm: BatchMetadataViewModel
    let onDismiss: () -> Void

    public init(vm: BatchMetadataViewModel, onDismiss: @escaping () -> Void) {
        self.vm = vm
        self.onDismiss = onDismiss
    }

    public var body: some View {
        NavigationStack {
            Group {
                if vm.isLoading {
                    ProgressView("Loading…")
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if !vm.unread.isEmpty {
                    unreadNotice
                } else {
                    content
                }
            }
            .navigationTitle(navigationTitle)
            .toolbar { toolbar }
        }
        .task { await vm.loadExistingMetadata() }
        .interactiveDismissDisabled(vm.isApplying)
        .alert(failedTitle,
               isPresented: Binding(
                   get: { vm.applyError != nil },
                   set: { if !$0 { vm.clearApplyError() } }
               )) {
            Button("Try Again") { save { try await vm.retryFailed() } }
            Button("OK", role: .cancel) {}
        } message: {
            Text(BatchMetadataFailure.summary(vm.failed)
                + (vm.failed.count < vm.assets.count ? "\n\nThe other photos are saved." : ""))
        }
    }

    private var failedTitle: String {
        vm.failed.count == 1 ? "1 photo was not changed" : "\(vm.failed.count) photos were not changed"
    }

    /// The form would show these photos' fields as empty, so it waits until
    /// they are read or left out.
    private var unreadNotice: some View {
        ContentUnavailableView {
            Label(
                vm.unread.count == 1
                    ? "Couldn't read 1 photo" : "Couldn't read \(vm.unread.count) photos",
                systemImage: "exclamationmark.triangle")
        } description: {
            Text(BatchMetadataFailure.summary(vm.unread))
        } actions: {
            Button("Try Again") { Task { await vm.loadExistingMetadata() } }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("batch-metadata-read-again")
            if vm.unread.count < vm.assets.count {
                Button("Edit Without Them") { vm.leaveOutUnread() }
                    .accessibilityIdentifier("batch-metadata-leave-out")
            }
        }
    }

    private func save(_ write: @escaping () async throws -> Void) {
        guard !vm.isApplying else { return }
        Task {
            do {
                try await write()
                if vm.applyError == nil { onDismiss() }
            } catch {
                // Expected on partial failure: the write records `applyError`
                // (which drives the alert) and rethrows. Keep the sheet open.
                // Only a throw WITHOUT a recorded error would be a bug.
                assert(vm.applyError != nil,
                       "the write threw without recording applyError: \(error)")
            }
        }
    }

    // MARK: - Content

    private var content: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                BatchMetadataCaptureSection(vm: vm)
                Divider()
                BatchMetadataTextSection(vm: vm)
            }
            .padding(.bottom, 24)
        }
    }

    // MARK: - Toolbar

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button("Cancel") { onDismiss() }
                .disabled(vm.isApplying)
        }
        ToolbarItem(placement: .confirmationAction) {
            if vm.isApplying {
                ProgressView().accessibilityLabel("Saving")
            } else {
                Button("Apply") { save { try await vm.apply() } }
                    .disabled(!vm.touchedMetadata.hasTouched || vm.isLoading || !vm.unread.isEmpty)
            }
        }
    }

    // MARK: - Helpers

    private var navigationTitle: String {
        let count = vm.assets.count
        return count == 1 ? "Edit Metadata" : "Edit Metadata (\(count) photos)"
    }
}

// MARK: - Preview

#Preview {
    BatchMetadataSheet(
        vm: {
            let assets = (0..<3).map { i in
                AssetRef(url: URL(fileURLWithPath: "/tmp/test_\(i).dng"))
            }
            return BatchMetadataViewModel(assets: assets, sessions: [:])
        }(),
        onDismiss: {}
    )
}
