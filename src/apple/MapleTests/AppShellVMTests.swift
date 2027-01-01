// AppShellVMTests.swift — unit tests for the pure helpers in
// `Maple/Shell/AppShell+VM.swift` (#3402).
//
// Lives in the MapleTests Xcode target (not MapleCore) because `AppShellVM`
// and `AppShell.Mode` are declared in the app target — same host-targeted
// `@testable import Maple` arrangement as PreviewViewVMTests.
//
// Focus: a filmstrip tap lands on the surface that hosts the strip (the
// editor's rail keeps `.editing`, Preview's rail keeps `.preview`), and the
// session bookkeeping behind an in-place selection reuses a primed
// `EditSession` rather than replacing it. The SwiftUI wiring that calls
// these (`AppShell.selectFilmstripSibling`, `AppShellCenterColumn`) is
// verified by building, not here.

import Foundation
import MapleCore
import XCTest

@testable import Maple

@MainActor
final class AppShellVMTests: XCTestCase {
  private let buffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
  private let photo = AssetRef.preview(displayName: "IMG_0001.dng")

  // MARK: - filmstripLandingMode (#3402)

  func testEditorFilmstripSelectionStaysInTheEditor() {
    // The bug #3402 fixes: the editor's rail used to route through
    // `openEditor(for:)`, whose tail sets `mode = imageOpenMode`
    // (= `.preview`), so every sibling pick dropped the user out of the
    // editor.
    XCTAssertEqual(
      AppShellVM.filmstripLandingMode(hosting: .editing, for: photo), .editing,
      "a sibling picked from the editor's rail must stay in the editor")
  }

  func testPreviewFilmstripSelectionStaysInPreview() {
    // Preview's wiring writes `browseVM.selectedID` and never touches
    // `mode`; this pins the contract the shared rail relies on.
    XCTAssertEqual(
      AppShellVM.filmstripLandingMode(hosting: .preview, for: photo), .preview,
      "a sibling picked from Preview's rail must stay in Preview")
  }

  func testFilmstripSelectionOffAnImageSurfaceLandsOnPreview() {
    // No surface hosts a filmstrip in these modes — a tap that still
    // arrives (a callback firing after the surface was dismissed) opens
    // the photo the same way a grid tap or deep link does.
    XCTAssertEqual(AppShellVM.filmstripLandingMode(hosting: .browse, for: photo), .preview)
    XCTAssertEqual(
      AppShellVM.filmstripLandingMode(hosting: .panoramaMerge, for: photo), .preview)
  }

  func testAMovieOpensInPreviewInsteadOfTheEditor() {
    let movie = AssetRef(url: URL(fileURLWithPath: "/a/MOV_0001.MP4"))
    XCTAssertEqual(AppShellVM.editingMode(for: movie), .preview)
    XCTAssertEqual(
      AppShellVM.filmstripLandingMode(hosting: .editing, for: movie), .preview,
      "a movie picked from the editor's rail plays in Preview")
  }

  func testALivePhotoStillOpensInTheEditor() {
    let still = AssetRef(
      url: URL(fileURLWithPath: "/a/IMG_0001.HEIC"),
      livePhoto: LivePhotoLink(role: .still, partner: "IMG_0001.MOV"))
    XCTAssertEqual(AppShellVM.editingMode(for: still), .editing)
  }

  // MARK: - ensureSession

  func testEnsureSessionReusesAPrimedSession() {
    let asset = AssetRef.preview(displayName: "IMG_0001.dng")
    let primed = EditSession(asset: asset)
    var sessions: [AssetRef.ID: EditSession] = [asset.id: primed]

    let result = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: buffer, remoteStore: { nil })

    XCTAssertTrue(
      result.session === primed,
      "the grid-primed session must be reused, not replaced")
    XCTAssertFalse(result.created)
    XCTAssertEqual(sessions.count, 1)
  }

  func testEnsureSessionAdoptsASessionStagedByAScrolledPastCell() {
    let asset = AssetRef.preview(displayName: "IMG_0005.dng")
    let staged = EditSession(asset: asset)
    buffer.stage(staged, for: asset.id)
    var sessions: [AssetRef.ID: EditSession] = [:]

    let result = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: buffer, remoteStore: { nil })

    XCTAssertTrue(result.session === staged, "the buffered session must be reused, not rebuilt")
    XCTAssertFalse(result.created)
    XCTAssertTrue(sessions[asset.id] === staged)
  }

  func testEnsureSessionCreatesAndCachesWhenAbsent() {
    let asset = AssetRef.preview(displayName: "IMG_0002.dng")
    var sessions: [AssetRef.ID: EditSession] = [:]

    let result = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: buffer, remoteStore: { nil })

    XCTAssertTrue(result.created, "an unprimed asset owes the caller a sidecar load")
    XCTAssertTrue(
      sessions[asset.id] === result.session,
      "the new session must be cached under the asset id so the grid and a later editor open share it"
    )
    XCTAssertEqual(result.session.asset.id, asset.id)
  }

  func testEnsureSessionLeavesOtherSessionsResident() {
    // Switching siblings must not evict anything itself — eviction is the
    // shell's `pruneInactiveSessions` job, keyed off the selection change.
    let first = AssetRef.preview(displayName: "IMG_0003.dng")
    let second = AssetRef.preview(displayName: "IMG_0004.dng")
    let firstSession = EditSession(asset: first)
    var sessions: [AssetRef.ID: EditSession] = [first.id: firstSession]

    _ = AppShellVM.ensureSession(for: second, in: &sessions, adopting: buffer, remoteStore: { nil })

    XCTAssertTrue(sessions[first.id] === firstSession)
    XCTAssertNotNil(sessions[second.id])
    XCTAssertEqual(sessions.count, 2)
  }

  // MARK: - ensureSession wires the source-aware store (#4712)

  /// The bug: filmstrip sibling navigation and `openEditor(for:)` built
  /// `EditSession(asset:downloadProgress:)` with no remote store, so a
  /// PhotoKit / SMB sibling opened on defaults and every edit to
  /// it was session-local — gone on the next selection change. The
  /// helper must hand the caller's store to the session it creates, and
  /// an edit must reach that store.
  func testEnsureSessionRoutesEditsOnANewSessionThroughTheRemoteStore() async throws {
    // A real XMP store on a temp path stands in for the remote store: the
    // sidecar is the contract, so the proof is the `.xmp` on disk, not a
    // fake's bookkeeping.
    let dir = FileManager.default.temporaryDirectory
      .appendingPathComponent("AppShellVMTests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    let rawURL = dir.appendingPathComponent("b.dng")
    let asset = shareRef(path: "/lib/b.dng")
    var sessions: [AssetRef.ID: EditSession] = [:]

    let result = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: buffer, remoteStore: { XMPSidecarStore(rawURL: rawURL) })
    await result.session.loadSidecar()
    var edited = result.session.model
    edited.exposure = 1.5
    result.session.model = edited
    for _ in 0..<5 { await Task.yield() }
    await result.session.flushPendingSidecarWrite()

    let (persisted, _) = try await XMPSidecarStore(rawURL: rawURL).load()
    XCTAssertEqual(
      persisted.exposure, 1.5,
      "an edit on a sourced sibling must round-trip through its remote sidecar store")
  }

  func testEnsureSessionDoesNotResolveAStoreForAPrimedSession() {
    let asset = shareRef(path: "/lib/c.dng")
    let primed = EditSession(asset: asset)
    var sessions: [AssetRef.ID: EditSession] = [asset.id: primed]

    let result = AppShellVM.ensureSession(
      for: asset, in: &sessions, adopting: buffer,
      remoteStore: {
        XCTFail("a primed session already owns its store — resolving another is wasted work")
        return nil
      })

    XCTAssertTrue(result.session === primed)
  }

  private func shareRef(path: String) -> AssetRef {
    let name = (path as NSString).lastPathComponent
    return AssetRef(
      displayName: name, hintExtension: "dng", stableID: "smb:\(path)",
      bytesProvider: { Data() })
  }
}
