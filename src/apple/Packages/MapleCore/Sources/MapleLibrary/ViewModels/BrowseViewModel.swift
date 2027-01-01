// BrowseViewModel.swift — observable state for the Browse grid.
//
// Lives in MapleCore per docs/best-practices.md §"Module boundary": no
// business logic in the app target. Observed by SwiftUI through the
// `@Observable` macro; views hold it as `@State` or `@Bindable`.
//
// Folder loads use a generation counter (docs/best-practices.md
// §"Generation counters for async state") so stale writes from a prior
// folder switch cannot overwrite the current UI state.

import Foundation

@MainActor
@Observable
public final class BrowseViewModel {
  public var assets: [AssetRef] = []
  /// Sub-folders directly inside the currently-opened folder. Populated
  /// alongside `assets` by the filesystem `loadFolder(url:)` path so the
  /// explorer can render a Finder-style mix of folders + images at the
  /// current depth. Empty for non-filesystem sources (PhotoKit, SMB,
  /// SelfHosted).
  public var subfolders: [URL] = [] {
    didSet { subfoldersLastFirst = subfolders.reversed() }
  }
  /// The phone's order for `subfolders` (#782).
  public private(set) var subfoldersLastFirst: [URL] = []
  public var selectedID: AssetRef.ID? = nil
  /// Bumps whenever a load publishes a different listing (never on a page
  /// append), so grids know to return to the top.
  public internal(set) var listingGeneration: UInt64 = 0 {
    didSet {
      gridFilterFacts = .empty
      listingFileFacts = [:]
      listingExif = [:]
      listingCullingRead = false
    }
  }
  /// Each listed photo's file size and sidecar change time, once
  /// `loadListingFileFacts()` has read them.
  public internal(set) var listingFileFacts: [AssetRef.ID: ListingFileFacts] = [:] {
    didSet { listingFileFactsRevision &+= 1 }
  }
  /// Each listed photo's EXIF facts, once a prefetch off the draw path
  /// has read them (#6743). Cleared with `listingGeneration`, like
  /// `listingFileFacts`, so a new listing never shows the previous
  /// folder's camera, lens or exposure. Rows read only this cache and
  /// never read a file while drawing.
  public internal(set) var listingExif: [AssetRef.ID: ListExif] = [:] {
    didSet { listingExifRevision &+= 1 }
  }
  /// Observed: a List drawn from its memo reads only this, and must still
  /// redraw when EXIF facts arrive.
  var listingExifRevision: UInt64 = 0
  /// Observed: a grid drawn from its memo reads only this, and must still
  /// redraw when shapes and dates arrive.
  var listingFileFactsRevision: UInt64 = 0
  /// Whether every listed photo's flag is known from its own sidecar.
  var listingCullingRead = false
  /// Each folder's arrangement, by folder path; kept across launches.
  public internal(set) var arrangements: [String: BrowseArrangement] =
    UserDefaults.standard.data(forKey: "browse.arrangements")
    .flatMap { try? JSONDecoder().decode([String: BrowseArrangement].self, from: $0) } ?? [:]
  /// Each folder's List columns (#6743), by folder path; kept across
  /// launches. A folder with no entry shows `BrowseColumn.defaults`.
  public internal(set) var listColumnsByFolder: [String: [BrowseColumn]] =
    UserDefaults.standard.data(forKey: "browse.listColumns")
    .flatMap { try? JSONDecoder().decode([String: [BrowseColumn]].self, from: $0) } ?? [:]
  /// Each folder's search scope, by folder path, for this session (#6736).
  public internal(set) var searchScopes: [String: BrowseSearchScope] = [:]
  /// How many photos the open folder holds itself, whatever the scope.
  public internal(set) var folderOwnPhotoCount = 0
  var searchScopeCounts: (key: SearchScopeCountKey, counts: [BrowseSearchScope: Int])?
  @ObservationIgnored var searchScopeFacts:
    [String: (stamp: GridFilterSidecarStamp?, metadata: GridFilterMetadata)] = [:]
  /// Section ids folded shut in the current folder.
  public internal(set) var foldedSections: Set<String> = []
  /// Each subfolder's own photos, once `loadSubfolderCounts()` counted them.
  public internal(set) var subfolderPhotoCounts: [URL: Int] = [:]
  /// The folders among them that hold one drone panorama, and its originals.
  public internal(set) var subfolderOriginalCounts: [URL: Int] = [:]
  /// Every photo in the folders inside a folder with none of its own.
  public internal(set) var photosInsideCount: Int?
  /// Bumped when files moved into or out of the folders shown as tiles.
  var subfolderCountRequest: UInt64 = 0
  /// Each photo's last read width over height, by path.
  @ObservationIgnored var knownAspects: [String: CGFloat] = [:]
  /// The folder screen's last width, so a grid that comes back starts at the
  /// photo size it had.
  @ObservationIgnored public var folderScreenWidth: CGFloat = 0
  /// The filter field has the keyboard, so the grid leaves its keys alone.
  @ObservationIgnored public var isTypingFilter = false
  @ObservationIgnored var gridLayoutMemo: (key: BrowseGridLayoutKey, layout: BrowseGridLayout)?
  @ObservationIgnored var arrangementMemo:
    (key: BrowseArrangementMemoKey, sections: [BrowseSection], ordered: [AssetRef])?
  @ObservationIgnored var pickedSectionsMemo:
    (placement: BrowseArrangementMemoKey, culling: Int, sections: [BrowseSection])?
  /// The browse query (#6699): the whole filter state, one string of
  /// `key:value` tokens and words. Kept across launches; a stored Show-row
  /// choice from before the query existed becomes its query.
  public internal(set) var query: String =
    UserDefaults.standard.string(forKey: "browse.query")
    ?? (GridFilter(rawValue: UserDefaults.standard.string(forKey: "cm.filter") ?? "all")
    ?? .all).query
  @ObservationIgnored var queryMemo: (key: BrowseQueryMemoKey, outcome: BrowseQuery.Outcome)?
  public var gridFilterMetadata: [AssetRef.ID: GridFilterMetadata] = [:] {
    didSet { gridFilterFactsRevision &+= 1 }
  }
  /// Observed, so the scope counts' task restarts when the facts are read again.
  public internal(set) var gridFilterFactsRevision: UInt64 = 0
  /// Bumped when the query needs facts this listing hasn't read yet; the
  /// filter controls key their read task on it.
  public internal(set) var gridFilterLoadRequest: UInt64 = 0
  public var gridFilterLoading = false
  public var gridFilterError: Error?
  @ObservationIgnored var gridFilterLoadGeneration: UInt64 = 0
  @ObservationIgnored var gridFilterFacts = GridFilterFactCache.empty
  public var gridFilterAssetIdentityGeneration: UInt64 = 0

  // MARK: - Multi-select (M1 — #1236 / #1234)

  /// True when the grid is in multi-select mode. Entering this mode keeps
  /// the existing single `selectedID` intact so switching back to normal
  /// browse restores the prior highlight without any extra bookkeeping.
  public var isSelecting: Bool = false

  /// IDs of all assets currently checked in multi-select mode. Only
  /// meaningful while `isSelecting == true`; always cleared when leaving
  /// select mode.
  public var selectedIDs: Set<AssetRef.ID> = []

  /// Non-nil while an async `loadFolder` is in flight.
  public var isLoading: Bool = false
  /// Last load error; views can surface a banner when non-nil.
  public var loadError: Error?
  /// When non-nil the user selected a Photos-library filter but the app
  /// doesn't yet have PhotoKit permission. Views should surface the
  /// permission panel rather than silently loading zero assets.
  public var photosAuthNeeded: Bool = false
  /// True while PhotoKit authorization is `.notDetermined` — the only state
  /// in which the system prompt can still be raised. Once the user declines,
  /// iOS never shows it again, so the panel must offer Settings rather than
  /// a Connect button that would silently do nothing (#2454). Only
  /// meaningful while `photosAuthNeeded` is true.
  public var photosAuthCanRequest: Bool = true
  /// The local folder on screen, from the moment `loadFolder(url:)` starts
  /// listing it. Nil for every other source, as soon as any other load
  /// begins, and when the listing fails. For a host app that shows something
  /// of its own beside a folder's photos.
  public internal(set) var currentFolderURL: URL? {
    didSet { if oldValue != currentFolderURL { foldedSections = [] } }
  }
  /// The source feeding the grid. Nil until the user picks one.
  /// `@ObservationIgnored` — callers interested in changes should observe
  /// `assets` / `selectedID` which change together with the source.
  @ObservationIgnored public internal(set) var currentSource: (any ImageSource)?

  /// Bookmark-resolved ancestor URL that covers the currently-open folder
  /// tree. AppShell sets this before calling `loadFolder(url:)` so each
  /// `AssetRef` synthesised from the filesystem walk can carry the scope
  /// reference through to `ImageEditPipeline` / `ThumbnailLoader` — which
  /// then wrap their Rust FFI reads in a `startAccessingSecurityScopedResource`
  /// bracket on this URL. Without it the claim is a no-op and sandboxed
  /// reads fail with EPERM.
  @ObservationIgnored public var currentScopeRoot: URL?

  /// Replays the most recent source request when Browse offers Retry.
  /// Kept outside observation and captured weakly by each loader so the
  /// request cannot retain this view model after its screen is dismissed.
  @ObservationIgnored var retryLoader: (@MainActor () async -> Void)?

  /// Whether a listing folds each RAW+JPEG pair into one tile: the Settings switch 'Show one image
  /// for RAW+JPEG pairs' (#5050). Read at each load, so a change takes effect on the next reload.
  @ObservationIgnored public var stacksRawJpegPairs: @Sendable () -> Bool = {
    RawJpegStackPreference.isEnabled()
  }

  public func retryLastLoad() async {
    guard !isLoading, let retryLoader else { return }
    await retryLoader()
  }

  /// Monotonically increasing load generation. Each `loadFolder` bumps it;
  /// stale in-flight tasks check the captured generation before mutating
  /// `assets` / `selectedID`.
  @ObservationIgnored var folderEnumerationCheckpoint: (@Sendable () async -> Void)?
  @ObservationIgnored let folderEnumerationSlots = BoundedAsyncSemaphore(value: 1)
  @ObservationIgnored var folderEnumerationTask:
    Task<(photos: [AssetRef], folders: [URL], ownCount: Int), Error>?
  @ObservationIgnored var loadGeneration: UInt64 = 0 {
    didSet {
      folderEnumerationTask?.cancel()
      folderEnumerationTask = nil
      if currentFolderURL != nil { currentFolderURL = nil }
    }
  }
  @ObservationIgnored var pendingNavigation: UInt64 = 0
  @ObservationIgnored var pagedPhotoKitSource: PhotoKitSource?
  @ObservationIgnored var photoKitNextOffset = 0
  @ObservationIgnored public internal(set) var photoKitTotalCount = 0
  @ObservationIgnored var isLoadingPhotoKitPage = false
  @ObservationIgnored var photoKitPageWaiters: [UUID: AsyncStream<Void>.Continuation] = [:]
  static let photoKitPageSize = 42
  static let photoKitFilterDrainPageSize = 1_000
  static let photoKitPrefetchDistance = 15

  public var selectedAsset: AssetRef? {
    assets.first { $0.id == selectedID }
  }

  public init() {}

  // MARK: - Folder loading

  /// Async variant that delegates directory enumeration to a `FilesystemSource`
  /// actor. Each `await` is followed by a generation check so that a folder
  /// switch mid-load cannot overwrite the newer selection.
  public func loadFolder(_ folderURL: URL, via source: FilesystemSource) async {
    retryLoader = { [weak self] in
      guard let self else { return }
      await self.loadFolder(folderURL, via: source)
    }
    loadGeneration &+= 1
    let gen = loadGeneration
    isLoading = true
    defer {
      if gen == loadGeneration { isLoading = false }
    }

    do {
      try await source.open(folderURL: folderURL)
      guard gen == loadGeneration else { return }  // user switched folders

      let fileAssets = await source.assets
      guard gen == loadGeneration else { return }

      // The source holds the scope-backed ancestor URL; propagate it
      // to each AssetRef so downstream FFI reads can re-claim scope
      // on the right URL.
      let scope = await source.scopedAncestor
      let refs = RawJpegStacking.localRefs(
        fileAssets.map(\.url), scopeParentURL: scope, livePhotoLinks: [:],
        stacksPairs: stacksRawJpegPairs())
      guard gen == loadGeneration else { return }

      assets = refs
      selectedID = refs.first?.id
      currentSource = source
      loadError = nil
      photosAuthNeeded = false
      listingGeneration &+= 1
    } catch {
      guard gen == loadGeneration, !error.isCancellation else { return }
      loadError = error
    }
  }

  /// Source-agnostic loader. Works for any `ImageSource` implementation
  /// (Filesystem, PhotoKit, SMB, SelfHosted). `ImageRef.url` maps to an
  /// `AssetRef` when the source is file-shaped; sources without a URL
  /// (PhotoKit, SelfHosted) build a bytes-provider-backed AssetRef that
  /// calls `source.rawBytes(for:)` on demand — no synthetic URL kludge.
  public func loadSource(_ source: any ImageSource) async {
    retryLoader = { [weak self] in
      guard let self else { return }
      await self.loadSource(source)
    }
    loadGeneration &+= 1
    let gen = loadGeneration
    isLoading = true
    defer {
      if gen == loadGeneration { isLoading = false }
    }

    do {
      let listed = try await source.images()
      guard gen == loadGeneration else { return }
      let livePhotoLinks = await (source as? SMBSource)?.livePhotoLinks() ?? [:]
      let smbSizes = Dictionary(
        (await (source as? SMBSource)?.assets ?? []).map { ($0.path, $0.size) },
        uniquingKeysWith: { first, _ in first })
      guard gen == loadGeneration else { return }
      let (refs, smbStacks) = RawJpegStacking.smbFold(
        listed, sizes: smbSizes, stacksPairs: stacksRawJpegPairs())

      let assetRefs = refs.map { ref -> AssetRef in
        if let url = ref.url {
          return AssetRef(
            url: url, scopeParentURL: ref.scopeParentURL, captureDate: ref.captureDate,
            hostReference: source.hostReference(for: ref))
        }
        // Sourceless asset — build a bytes-backed ref. The closure
        // captures the source actor and the stable ref so the Rust
        // pipeline can request bytes at decode time.
        let capturedRef = ref
        let capturedSource = source
        let displayName = ref.displayName
        // Best-effort extension hint from the display name.
        let ext = (ref.displayName as NSString).pathExtension.lowercased()
        // #2674: SMB-sourced refs must carry `.smb` provenance so
        // `AppShell+FolderActions.ensureSession` wires a real
        // `SMBSidecarStore` for them.
        return AssetRef(
          displayName: displayName,
          hintExtension: ext.isEmpty ? nil : ext,
          stableID: capturedRef.id,
          captureDate: capturedRef.captureDate,
          thumbnailProvenance: source.listedProvenance,
          hostReference: source.hostReference(for: capturedRef),
          livePhoto: RawJpegStacking.smbLivePhoto(
            rawPath: capturedRef.smbPath,
            stack: capturedRef.smbPath.flatMap { smbStacks[$0] }, links: livePhotoLinks),
          stack: capturedRef.smbPath.flatMap { smbStacks[$0] },
          smbPath: capturedRef.smbPath,
          smbSourceID: capturedRef.smbSourceID,
          originalFileWriter: Self.originalFileWriter(of: capturedSource, for: capturedRef),
          bytesProvider: { [capturedSource, capturedRef] in
            try await capturedSource.rawBytes(for: capturedRef)
          }
        )
      }
      guard gen == loadGeneration else { return }

      assets = assetRefs
      subfolders = []
      selectedID = nil
      currentSource = source
      loadError = nil
      photosAuthNeeded = false
      listingGeneration &+= 1
    } catch {
      guard gen == loadGeneration, !error.isCancellation else { return }
      loadError = error
    }
  }

  private static func originalFileWriter(
    of source: any ImageSource, for ref: ImageRef
  ) -> AssetRef.OriginalFileWriter? {
    if let smb = source as? SMBSource {
      return { destination, onProgress in
        try await smb.writeOriginal(for: ref, to: destination, onProgress: onProgress)
      }
    }
    if let immich = source as? ImmichSource {
      return { destination, onProgress in
        try await immich.writeOriginal(for: ref, to: destination, onProgress: onProgress)
      }
    }
    return nil
  }

  /// Empty the grid and forget the current source. Used when the shell
  /// switches into a mode that doesn't have a source attached yet.
  public func clear() {
    loadGeneration &+= 1
    retryLoader = nil
    assets = []
    subfolders = []
    selectedID = nil
    currentSource = nil
    loadError = nil
    isLoading = false
    photosAuthNeeded = false
    isSelecting = false
    selectedIDs = []
  }

  /// Put the grid into the "Photos Library selected but access not granted"
  /// state — no source, no assets, but `photosAuthNeeded` flips on so the
  /// permission panel takes over. Called by AppShell when the user clicks a
  /// Photos filter while PhotoKit is unauthorised.
  ///
  /// `canRequest` is true only while authorization is `.notDetermined`; it
  /// decides whether the panel offers Connect or sends the user to Settings
  /// (#2454).
  ///
  /// Wipes `subfolders` too, not just `assets`: `BrowseGrid` mounts the
  /// empty-state overlay only when BOTH lists are empty, so a leftover
  /// folder listing hid the Connect button (#3386).
  public func setPhotosAuthNeeded(canRequest: Bool) {
    loadGeneration &+= 1
    assets = []
    subfolders = []
    selectedID = nil
    currentSource = nil
    loadError = nil
    isLoading = false
    photosAuthNeeded = true
    photosAuthCanRequest = canRequest
  }

  /// Wipe the prior source's grid state and flip into the loading-spinner
  /// empty state ahead of an async PhotoKit fetch. Without this the user
  /// keeps seeing the previous folder's tiles for as long as the PhotoKit
  /// fetch + enumeration takes (seconds on large libraries) and assumes
  /// the click did nothing. Bumping `loadGeneration` here cancels any
  /// stale folder-load that's still resolving from a previous click.
  public func beginLoadingPhotosFilter() {
    loadGeneration &+= 1
    assets = []
    subfolders = []
    selectedID = nil
    currentSource = nil
    loadError = nil
    isLoading = true
    photosAuthNeeded = false
  }

  /// Seed the grid with a single filesystem asset and select it. Two
  /// callers: the UITest harness (env-var fixture, bypassing folder
  /// browsing) and the document-open path ("Open With Maple" / `open -a`).
  ///
  /// `scopeParentURL` is the URL the sandboxed FFI read claims security
  /// scope on. A LaunchServices-opened document carries a security-scoped
  /// grant on the FILE itself, so that caller passes the file URL; pass it
  /// explicitly there. It defaults to the parent directory for callers whose
  /// scope sits on a bookmarked ancestor (folder walks) or who run
  /// unsandboxed. Without a valid scoped URL the sandbox denies the read and
  /// the canvas can't decode (#1589).
  public func loadSingleAsset(url: URL, scopeParentURL: URL? = nil) {
    loadGeneration &+= 1
    let ref = AssetRef(
      url: url, scopeParentURL: scopeParentURL ?? url.deletingLastPathComponent())
    assets = [ref]
    subfolders = []
    selectedID = ref.id
    currentSource = nil
    loadError = nil
    photosAuthNeeded = false
    isLoading = false
  }

  /// Inject a completed panorama result into the library and select it.
  ///
  /// Called by the pano merge view (M5 of #1234) after a successful
  /// `RustPanoStitcher` run writes the PNG to `url`. Appends the new
  /// asset to the current `assets` list and sets it as the selected item
  /// so it appears highlighted in Browse. Does NOT reload the containing
  /// folder — the panorama output is treated as a first-class asset in the
  /// current library context without disrupting the user's scroll position.
  ///
  /// The `scopeParentURL` is set to the output file's parent directory so
  /// downstream FFI reads can re-claim the security scope on the right URL.
  /// NEVER modifies or touches the source RAWs — this method only registers
  /// the output.
  public func injectPanoResult(url: URL) {
    let ref = AssetRef(url: url, scopeParentURL: url.deletingLastPathComponent())
    assets.append(ref)
    selectedID = ref.id
  }

  // MARK: - Preview

  /// Sample `BrowseViewModel` for SwiftUI `#Preview` blocks. Skips the
  /// async loader plumbing entirely — assets are inserted directly so the
  /// grid can render its populated layout without touching any source
  /// actor. Issue #139.
  public enum PreviewState: Sendable {
    case empty
    case loaded(count: Int)
    case loading
    case error
    case photosAuthNeeded
  }

  public static func preview(_ state: PreviewState = .loaded(count: 12)) -> BrowseViewModel {
    let vm = BrowseViewModel()
    switch state {
    case .empty:
      break
    case .loaded(let count):
      vm.assets = (0..<count).map { i in
        AssetRef.preview(displayName: String(format: "IMG_%04d.dng", i + 1))
      }
      vm.selectedID = vm.assets.first?.id
    case .loading:
      vm.isLoading = true
    case .error:
      vm.loadError = NSError(
        domain: "MapleCore.BrowseViewModel.preview",
        code: -1,
        userInfo: [NSLocalizedDescriptionKey: "Couldn't load this folder."]
      )
    case .photosAuthNeeded:
      vm.photosAuthNeeded = true
    }
    return vm
  }
}
