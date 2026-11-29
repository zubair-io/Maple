// AppShell+PhotoKitActions.swift — PhotoKit + SMB source loading, lifted
// out of AppShell.swift as part of the multi-PR split tracked in #123
// (slice 3).
//
// Contents:
//   • requestPhotosAccess / loadPhotos / grantPhotosAccessAndLoad — the
//     PhotoKit-library filter flow (deferred-permission style: clicking a
//     filter never ambushes the user with a system dialog; the request
//     fires from the empty-state "Grant Access" button)
//   • openLocalTimelineAsset — open a merged timeline's local-only cell (a
//     PhotoKit asset or a saved Folder's file) in the editor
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
                NotificationCenter.default.post(name: .maplePhotosAccessGranted, object: nil)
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
            do {
                let source = try PhotoKitSource()
                try await source.fetchAssets(for: filter)
                guard !Task.isCancelled else {
                    model.finishAbandonedLoad(startedLoad)
                    return
                }
                // PhotoKit-library view is always single-source. The merged
                // Photos+Cloud view belongs on the cloud-library timeline
                // (where the user is browsing the backup destination), not
                // here. Keep mergedCloudSource nil for consistency.
                mergedCloudSource = nil
                await browseVM.loadPhotoKitSource(source)
                guard !Task.isCancelled else { return }
                // The filter just replaced the visible asset list wholesale —
                // drop any session left over from whatever was open before (#2038).
                pruneSessionsForNewAssetList()
                guard GridScrollRunRequest.current == nil else { return }
                SourceSelectionStore.save(.photoKitFilter(filter))
            } catch {
                guard !Task.isCancelled else {
                    model.finishAbandonedLoad(startedLoad)
                    return
                }
                browseVM.loadError = error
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
            // And let app-level launch-gated work (the backup boot) start now
            // instead of on the next cold launch (#2851).
            NotificationCenter.default.post(name: .maplePhotosAccessGranted, object: nil)
            // User may have selected a filter before granting; fall back to .all.
            let filter: PhotoKitFilter
            if case .photosFilter(let f) = librarySelection { filter = f }
            else { filter = .all }
            loadPhotos(filter: filter)
        }
    }

    /// Build a PhotoKit-backed `AssetRef` for a `.localOnly` cell selected
    /// from the merged cloud timeline and ensure its `EditSession` exists.
    /// These are PhotoKit photos that haven't been uploaded yet, so there is
    /// no `SearchAsset` to route through `prepareCloudSession` — but edits
    /// still need to be durable (#2555): the session is wired with a
    /// `PhotoKitSidecarStore` so they land in `AppSupportSidecarStore`
    /// (matches the regular PhotoKit-filter flow's `ensureSession`) instead
    /// of living only in this session's in-memory state.
    ///
    /// Synchronous + throwing: the failable calls are `PhotoKitSource()` and
    /// `PhotoKitSidecarStore.init(phassetLocalId:)` — both fail only on the
    /// same rare condition (Application Support unavailable).
    /// Reached through `prepareLocalTimelineSession`, shared by the Mac / iPad
    /// `openLocalTimelineAsset` (flips `mode = imageOpenMode`, i.e.
    /// `.preview`) and the iPhone tap that pushes the S5 editor onto the
    /// Library tab's `NavigationStack` (#809).
    @MainActor
    func prepareLocalPhotoKitSession(_ ref: ImageRef) throws -> AssetRef {
        let source = try PhotoKitSource()
        let displayName = ref.displayName
        let ext = (displayName as NSString).pathExtension.lowercased()
        let assetRef = AssetRef(
            displayName: displayName,
            hintExtension: ext.isEmpty ? nil : ext,
            stableID: ref.id,
            thumbnailProvenance: .photoKit,
            bytesProvider: { [source, ref] in
                try await source.rawBytes(for: ref)
            }
        )
        if existingSession(for: assetRef.id) == nil {
            let sidecarStore = try PhotoKitSidecarStore(phassetLocalId: ref.id)
            let session = EditSession(asset: assetRef, remoteSidecarStore: sidecarStore)
            sessions[assetRef.id] = session
            Task { await session.loadSidecar() }
        }
        return assetRef
    }

    /// A `.localOnly` Timeline cell's asset and edit session: a saved Folder's
    /// file gets the same XMP-sidecar session as the folder grid (#5033), a
    /// PhotoKit asset its PhotoKit one.
    @MainActor
    func prepareLocalTimelineSession(_ ref: ImageRef) throws -> AssetRef {
        guard let file = AssetRef(fileBacked: ref) else {
            return try prepareLocalPhotoKitSession(ref)
        }
        _ = browseSession(for: file)
        return file
    }

    /// Open a `.localOnly` Timeline cell. Mac / iPad pane-shell entry point —
    /// flips `mode` to `imageOpenMode` (the Fast Preview `.preview` surface,
    /// #815). iPhone routes the same tap to the S5 `EditorView` via the
    /// Library tab's `NavigationStack` push instead (#809) and never calls
    /// this.
    @MainActor
    func openLocalTimelineAsset(_ ref: ImageRef) {
        do {
            let assetRef = try prepareLocalTimelineSession(ref)
            browseVM.loadSingleCloudAsset(assetRef)
            mode = imageOpenMode
        } catch {
            browseVM.loadError = error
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
