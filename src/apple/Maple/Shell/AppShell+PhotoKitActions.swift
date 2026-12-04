// AppShell+PhotoKitActions.swift — PhotoKit + SMB source loading, lifted
// out of AppShell.swift as part of the multi-PR split tracked in #123
// (slice 3).
//
// Contents:
//   • requestPhotosAccess / loadPhotos / grantPhotosAccessAndLoad — the
//     PhotoKit-library filter flow (deferred-permission style: clicking a
//     filter never ambushes the user with a system dialog; the request
//     fires from the empty-state "Grant Access" button)
//   • connectSMB / connectSavedSMB — SMB share connect flow (lives here
//     alongside PhotoKit as a sibling "local-but-not-folder" source path)
//
// `grantPhotosAccessAndLoad` was `fileprivate` in the original file (it's
// invoked from BrowseGrid via a closure captured in AppShell.body). With
// the move to a sibling file it's now default-internal so the closure
// still resolves; the BrowseGrid call site is unchanged.

import SwiftUI
import MapleCore

@MainActor
extension AppShell {
    // MARK: - PhotoKit

    @MainActor
    func requestPhotosAccess() {
        Task { @MainActor in
            let status = await PhotoKitLibrary.requestAuthorization()
            if status == .authorized || status == .limited {
                loadPhotos(filter: .all)
            }
        }
    }

    @MainActor
    @discardableResult
    func loadPhotos(filter: PhotoKitFilter) -> Task<Void, Never>? {
        restoreHandle.supersede()
        librarySelection = .photosFilter(filter)
        libraryTitle = filter.title
        mode = .browse
        currentRootBookmark = nil
        // Selecting a Photos filter must not ambush the user with a permission
        // dialog. If PhotoKit isn't authorised yet, put the grid into the
        // permission-panel state; the actual request happens when the user
        // taps that panel's "Connect" button.
        let status = PhotoKitLibrary.authorizationStatus()
        guard status == .authorized || status == .limited else {
            browseVM.setPhotosAuthNeeded(canRequest: status == .notDetermined)
            return nil
        }
        return startPhotoKitLoad(filter: filter) {
            let source = try PhotoKitSource()
            try await source.fetchAssets(for: filter)
            return source
        }
    }

    func startPhotoKitLoad(
        filter: PhotoKitFilter, prepareSource: @escaping @MainActor () async throws -> PhotoKitSource
    ) -> Task<Void, Never> {
        // Clear the prior source's assets immediately so the user sees the
        // grid flip to "Loading…" the moment they click a Photos filter,
        // instead of staring at the previous folder's tiles while the
        // PhotoKit fetch + enumeration runs in the background. Without this,
        // a user clicking "All Photos" from a populated filesystem folder
        // perceives the click as having done nothing for several seconds —
        // particularly painful on libraries large enough to make
        // `images()` enumeration take noticeable wall time.
        let model = browseVM
        model.beginLoadingPhotosFilter()
        let startedLoad = model.beginNavigation()
        return Task { @MainActor in
            defer { model.finishAbandonedLoad(startedLoad) }
            guard !Task.isCancelled, model.isCurrent(startedLoad) else { return }
            do {
                let source = try await prepareSource()
                guard !Task.isCancelled, model.isCurrent(startedLoad) else { return }
                await model.loadPhotoKitSource(source)
                guard !Task.isCancelled, librarySelection == .photosFilter(filter) else { return }
                // The filter just replaced the visible asset list wholesale —
                // drop any session left over from whatever was open before (#2038).
                pruneSessionsForNewAssetList()
                guard GridScrollRunRequest.current == nil else { return }
                SourceSelectionStore.save(.photoKitFilter(filter))
            } catch {
                guard !Task.isCancelled, !error.isCancellation, model.isCurrent(startedLoad)
                else { return }
                model.loadError = error
            }
        }
    }

    /// Fired by the grid's empty-state "Grant Access" button. Requests
    /// PhotoKit authorisation, then loads the currently-selected filter.
    @MainActor
    func grantPhotosAccessAndLoad() {
        Task { @MainActor in
            let status = await PhotoKitLibrary.requestAuthorization()
            guard status == .authorized || status == .limited else {
                // Declined. Re-render the panel in its Settings state — the
                // prompt is now spent and can't be raised again (#2454).
                browseVM.setPhotosAuthNeeded(canRequest: false)
                return
            }
            // Let the sidebar do the PhotoKit work it skipped while undecided
            // (read status, load albums, subscribe to library changes).
            photosAuthGeneration &+= 1
            // User may have selected a filter before granting; fall back to .all.
            let filter: PhotoKitFilter
            if case .photosFilter(let f) = librarySelection { filter = f }
            else { filter = .all }
            loadPhotos(filter: filter)
        }
    }

    // MARK: - SMB

    @MainActor
    @discardableResult
    func connectSMB(credentials: SMBSource.Credentials) -> Task<Void, Never> {
        restoreHandle.supersede()
        return Task { @MainActor in
            try? await SMBCredentialStore.shared.save(credentials)

            let source = SMBSource()
            do {
                try await source.connect(credentials: credentials, remotePath: "/")
                guard !Task.isCancelled else { return }
                await browseVM.loadSource(source)
                guard !Task.isCancelled else { return }
                // Same reasoning as loadFolder / loadPhotos — the connect just
                // replaced the visible asset list (#2038).
                pruneSessionsForNewAssetList()
                let share = SMBCredentialStore.SavedShare(
                    host: credentials.host,
                    share: credentials.share,
                    username: credentials.username
                )
                SourceSelectionStore.save(.smb(share))
                librarySelection = .smbShare(share)
                libraryTitle = "\(credentials.host) / \(credentials.share)"
                mode = .browse
                currentRootBookmark = nil
            } catch {
                guard !Task.isCancelled else { return }
                browseVM.loadError = error
            }
        }
    }

    @MainActor
    @discardableResult
    func connectSavedSMB(_ share: SMBCredentialStore.SavedShare) -> Task<Void, Never> {
        Task { @MainActor in
            let creds = await SMBCredentialStore.shared.credentials(for: share)
            guard !Task.isCancelled else { return }
            if let creds {
                await SourceRestore.finish(connectSMB(credentials: creds))
            } else {
                // Keychain miss — re-prompt.
                showSMBSheet = true
            }
        }
    }
}
