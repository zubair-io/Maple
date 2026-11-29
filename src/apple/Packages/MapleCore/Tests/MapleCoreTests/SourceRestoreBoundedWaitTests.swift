import XCTest

@testable import MapleCore

@MainActor
private final class RestoringShell {
  let gate = SourceRestoreGate()
  let handle = SourceRestoreHandle()
  var mode = "browse"
  var selection: String?
  var assets: [String] = []
  var lateResultsApplied = 0
  var staleResultsRejected = 0
  var loadTask: Task<Void, Never>?
  var accessGate: SourceRestoreGate?
  var startedAfterCheck: [String] = []

  func openQueuedFile() {
    selection = "opened.dng"
    mode = "preview"
  }

  var actions: SourceRestoreActions {
    SourceRestoreActions(
      openFolder: { _, _ in },
      connectSMB: { [self] _ in
        handle.supersede()
        let task = Task { @MainActor in
          handle.supersede()
          await gate.wait()
          guard !Task.isCancelled else {
            staleResultsRejected += 1
            return
          }
          lateResultsApplied += 1
          mode = "browse"
          selection = nil
          assets = ["library.dng"]
        }
        loadTask = task
        return task
      },
      loadCloudLibrary: { [self] _, _, _ in
        startedAfterCheck.append("loadCloudLibrary")
        return nil
      },
      cloudLibraryHasFileAccess: { [self] _ in
        await accessGate?.wait()
        return false
      },
      openAllSourcesTimeline: { [self] in
        startedAfterCheck.append("openAllSourcesTimeline")
        return nil
      },
      autoPickInitialSource: { [self] in await gate.wait() }
    )
  }
}

private actor SlowSource: ImageSource {
  let gate: SourceRestoreGate
  init(gate: SourceRestoreGate) { self.gate = gate }

  func images() async throws -> [ImageRef] {
    await gate.wait()
    return []
  }
  func thumb(for ref: ImageRef) async throws -> Data? { nil }
  func preview(for ref: ImageRef) async throws -> Data? { nil }
  func rawBytes(for ref: ImageRef) async throws -> Data { Data() }
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  func search(_ query: SearchQuery) async throws -> [ImageRef]? { nil }
}

@MainActor
final class SourceRestoreBoundedWaitTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private let share = SMBCredentialStore.SavedShare(host: "nas", share: "photos", username: "me")
  private let shortBound = Duration.milliseconds(60)

  override func setUp() {
    defaultsName = "SourceRestoreBoundedWaitTests-\(UUID().uuidString)"
    defaults = UserDefaults(suiteName: defaultsName)
    defaults.removePersistentDomain(forName: defaultsName)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: defaultsName)
  }

  private func yieldUntil(_ condition: () -> Bool) async {
    for _ in 0..<1000 where !condition() { await Task.yield() }
  }

  private func finishing(
    within seconds: Double, _ body: @escaping @MainActor () async -> Void
  ) async -> Bool {
    await withTaskGroup(of: Bool.self) { group in
      group.addTask { @MainActor in
        await body()
        return true
      }
      group.addTask {
        try? await Task.sleep(for: .seconds(seconds))
        return false
      }
      let first = await group.next() ?? false
      group.cancelAll()
      return first
    }
  }

  private func runWithShortBound(_ shell: RestoringShell) async -> Bool {
    await finishing(within: 5) { [self] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults, queuedOpenWait: shortBound)
    }
  }

  func testTheWaitForTheRestoredSourceIsAboutThreeSeconds() {
    XCTAssertEqual(SourceRestore.queuedOpenWait, .seconds(3))
  }

  func testAnOfflineSourceReleasesTheQueuedOpenWithinTheBound() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()

    let released = await runWithShortBound(shell)

    XCTAssertTrue(released, "the load never finishes, so only the bound can release the queue")
    shell.gate.open()
  }

  func testTheFallbackPathIsBoundedToo() async {
    let shell = RestoringShell()

    let released = await runWithShortBound(shell)

    XCTAssertTrue(released)
    shell.gate.open()
  }

  func testALateResultAfterTheQueuedOpenIsRejectedAndTheOpenedFileStays() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let released = await runWithShortBound(shell)
    XCTAssertTrue(released)

    shell.openQueuedFile()
    shell.handle.supersede()
    shell.gate.open()
    await shell.loadTask?.value

    XCTAssertEqual(shell.staleResultsRejected, 1)
    XCTAssertEqual(shell.lateResultsApplied, 0)
    XCTAssertEqual(shell.mode, "preview")
    XCTAssertEqual(shell.selection, "opened.dng")
  }

  func testAResultThatArrivesWithoutAQueuedOpenIsStillApplied() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let released = await runWithShortBound(shell)
    XCTAssertTrue(released)

    shell.gate.open()
    await shell.loadTask?.value

    XCTAssertEqual(shell.lateResultsApplied, 1, "nothing was opened: the slow library still loads")
    XCTAssertEqual(shell.staleResultsRejected, 0)
  }

  func testALoadThatFinishesInsideTheBoundStillHoldsTheQueuedOpenUntilItIsDone() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    var finished = false
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
      finished = true
    }
    await yieldUntil { shell.gate.isWaiting }
    XCTAssertTrue(shell.gate.isWaiting)
    for _ in 0..<50 { await Task.yield() }
    XCTAssertFalse(finished, "queued opens wait for a load that is still within the bound")

    shell.gate.open()
    await run.value

    XCTAssertTrue(finished)
    XCTAssertEqual(shell.lateResultsApplied, 1)
  }

  func testCancellingTheCallerReleasesAtOnceAndCancelsTheLoad() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { shell.gate.isWaiting }
    XCTAssertTrue(shell.gate.isWaiting)

    run.cancel()
    let released = await finishing(within: 5) { _ = await run.value }

    XCTAssertTrue(released, "a cancelled startup must not hold the queue")
    shell.gate.open()
    await shell.loadTask?.value
    XCTAssertEqual(shell.staleResultsRejected, 1, "the load was cancelled along with it")
  }

  func testASourcePickedByTheUserCancelsTheRunningRestoreAndReleasesIt() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { shell.gate.isWaiting }
    XCTAssertTrue(shell.gate.isWaiting)

    shell.handle.supersede()
    shell.gate.open()
    let released = await finishing(within: 5) { _ = await run.value }

    XCTAssertTrue(released)
    XCTAssertEqual(shell.staleResultsRejected, 1)
    XCTAssertEqual(shell.lateResultsApplied, 0)
  }

  func testTheRestoresOwnLoadersAndTheSignInReplayNeverSupersedeIt() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { shell.gate.isWaiting }

    SourceRestore.asRestore { shell.handle.supersede() }
    shell.gate.open()
    await run.value

    XCTAssertEqual(shell.lateResultsApplied, 1, "a replay is not the user choosing a source")
    XCTAssertEqual(shell.staleResultsRejected, 0)
  }

  func testNoLoaderStartsAfterTheRestoreWasSupersededDuringTheAccessCheck() async throws {
    let server = try XCTUnwrap(URL(string: "https://maple.example"))
    let saved = SourceSelection.cloudLibrary(
      serverID: server, folderID: "lib", libraryPath: "/photos")
    SourceSelectionStore.save(saved, to: defaults)
    let shell = RestoringShell()
    let accessGate = SourceRestoreGate()
    shell.accessGate = accessGate
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { accessGate.isWaiting }
    XCTAssertTrue(accessGate.isWaiting)

    shell.handle.supersede()
    accessGate.open()
    await run.value

    XCTAssertEqual(shell.startedAfterCheck, [], "a superseded restore starts nothing")
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), saved)
  }

  func testACancelledLoadLeavesTheGridNotSpinningUnlessANewerLoadOwnsIt() {
    let model = BrowseViewModel()
    model.beginLoadingPhotosFilter()
    let abandoned = model.beginNavigation()
    XCTAssertTrue(model.isLoading)

    model.finishAbandonedLoad(abandoned)
    XCTAssertFalse(model.isLoading)

    model.beginLoadingPhotosFilter()
    let stale = model.beginNavigation()
    model.beginLoadingFilesystemFolder()
    model.finishAbandonedLoad(stale)
    XCTAssertTrue(model.isLoading, "the newer load still owns the spinner")
  }

  func testANavigationThatNeverStartsALoadDoesNotKeepTheSpinnerOn() {
    let model = BrowseViewModel()
    model.beginLoadingPhotosFilter()
    let cancelledLoad = model.beginNavigation()
    _ = model.beginNavigation()

    model.finishAbandonedLoad(cancelledLoad)

    XCTAssertFalse(
      model.isLoading, "a sign-in prompt that loads nothing owns no spinner")
  }

  func testAnImageLinkFollowsTheRestoreToItsEndEvenAfterTheQueuedOpensWereReleased() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let released = await runWithShortBound(shell)
    XCTAssertTrue(released, "documents are released at the bound")
    XCTAssertTrue(shell.assets.isEmpty, "the library has not arrived")

    var resolved: Bool?
    let link = Task { @MainActor in
      await shell.handle.waitForRunningRestore(upTo: .seconds(30))
      resolved = shell.assets.contains("library.dng")
    }
    for _ in 0..<50 { await Task.yield() }
    XCTAssertNil(resolved, "the link keeps waiting while the restore is still loading")

    shell.gate.open()
    await link.value

    XCTAssertEqual(resolved, true, "the library arrived before the link looked for its image")
  }

  func testASupersededRestoreReleasesAnImageLinkAtOnceNotAtTheCap() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let released = await runWithShortBound(shell)
    XCTAssertTrue(released)

    let waiting = Task { @MainActor in
      await shell.handle.waitForRunningRestore(upTo: .seconds(30))
    }
    for _ in 0..<20 { await Task.yield() }
    shell.handle.supersede()
    let returned = await finishing(within: 5) { await waiting.value }
    XCTAssertTrue(returned, "a link already waiting is released by the supersede")

    let after = await finishing(within: 5) {
      await shell.handle.waitForRunningRestore(upTo: .seconds(30))
    }
    XCTAssertTrue(after, "a link arriving later finds no restore to wait for")
    shell.gate.open()
  }

  func testSupersedingOneWindowsRestoreLeavesAnotherWindowsRestoreRunning() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let windowA = RestoringShell()
    let windowB = RestoringShell()
    let runA = Task { @MainActor [defaults] in
      await SourceRestore.run(
        windowA.actions, handle: windowA.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    let runB = Task { @MainActor [defaults] in
      await SourceRestore.run(
        windowB.actions, handle: windowB.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { windowA.gate.isWaiting && windowB.gate.isWaiting }
    XCTAssertTrue(windowA.gate.isWaiting && windowB.gate.isWaiting)

    windowA.handle.supersede()
    windowA.gate.open()
    windowB.gate.open()
    await runA.value
    await runB.value

    XCTAssertEqual(windowA.staleResultsRejected, 1)
    XCTAssertEqual(windowB.lateResultsApplied, 1, "another window's pick is not this window's")
    XCTAssertEqual(windowB.staleResultsRejected, 0)
  }

  func testAnImageLinkGivesUpAfterItsCap() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    _ = await runWithShortBound(shell)

    let gaveUp = await finishing(within: 5) {
      await shell.handle.waitForRunningRestore(upTo: .milliseconds(60))
    }

    XCTAssertTrue(gaveUp, "an offline server cannot hold the link for ever")
    XCTAssertEqual(SourceRestore.imageLinkWait, .seconds(30))
    shell.gate.open()
  }

  func testTheRestoresOwnLoadersInheritTheScopeAndNeverCancelTheirOwnRestore() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let shell = RestoringShell()
    let run = Task { @MainActor [defaults] in
      await SourceRestore.run(
        shell.actions, handle: shell.handle, defaults: defaults!, queuedOpenWait: .seconds(30))
    }
    await yieldUntil { shell.gate.isWaiting }
    XCTAssertTrue(shell.gate.isWaiting)

    shell.gate.open()
    await run.value

    XCTAssertEqual(shell.lateResultsApplied, 1, "its own supersede() calls are not a user pick")
    XCTAssertEqual(shell.staleResultsRejected, 0)
  }

  func testALateListingCannotReplaceTheOpenedFileInTheRealBrowseModel() async throws {
    let gate = SourceRestoreGate()
    let model = BrowseViewModel()
    let load = Task { @MainActor in await model.loadSource(SlowSource(gate: gate)) }
    await yieldUntil { gate.isWaiting }
    XCTAssertTrue(model.isLoading)
    let file = URL(fileURLWithPath: "/tmp/opened.dng")

    model.loadSingleAsset(url: file, scopeParentURL: file)
    gate.open()
    await load.value

    XCTAssertEqual(model.assets.count, 1)
    XCTAssertEqual(model.selectedAsset?.primaryURL, file)
    XCTAssertFalse(model.isLoading, "the abandoned load must not leave the grid spinning")
  }
}
