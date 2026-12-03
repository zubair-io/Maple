// SourcelessRevisionScopeTests.swift — the reload that follows a remote
// photo's edit is scoped to the source that listed it (#6392 follow-up).
//
// Two sources may list a photo under the same id. Leaving the editor on one
// of them must reload that photo's tile only, not the other source's.

import XCTest

@testable import MapleFormats
@testable import MapleRender

@MainActor
final class SourcelessRevisionScopeTests: XCTestCase {
  private func asset(
    _ id: String, provenance: AssetRef.ThumbnailProvenance?, smbSourceID: UUID? = nil
  ) -> AssetRef {
    AssetRef(
      displayName: "\(id).dng", hintExtension: "dng", stableID: id,
      thumbnailProvenance: provenance, smbSourceID: smbSourceID,
      bytesProvider: { throw CancellationError() })
  }

  func testEditingAPhotoOnOneServerLeavesTheSameIdOnAnotherServerAlone() {
    let revisions = DevelopedImageRevision()
    let edited = asset("42", provenance: .remote(origin: "https://one.example"))
    let other = asset("42", provenance: .remote(origin: "https://two.example"))
    let editedTile = ThumbnailSource.local(edited, source: nil)
    let otherTile = ThumbnailSource.local(other, source: nil)

    revisions.didReplaceThumbnail(of: edited)

    XCTAssertEqual(revisions.reloadKey(for: "42", source: editedTile), "42:developed:1")
    XCTAssertEqual(
      revisions.reloadKey(for: "42", source: otherTile), "42",
      "the other server's tile keeps its loaded thumbnail")
  }

  func testTwoShareConnectionsListingTheSameIdAreReloadedApart() {
    let revisions = DevelopedImageRevision()
    let first = asset("same-bytes", provenance: .smb, smbSourceID: UUID())
    let second = asset("same-bytes", provenance: .smb, smbSourceID: UUID())

    revisions.didReplaceThumbnail(of: first)

    XCTAssertEqual(revisions.revision(for: ThumbnailSource.local(first, source: nil)), 1)
    XCTAssertEqual(revisions.revision(for: ThumbnailSource.local(second, source: nil)), 0)
  }

  func testTheSamePhotoListedAgainByItsSourceStillReloads() {
    let revisions = DevelopedImageRevision()
    let origin = AssetRef.ThumbnailProvenance.remote(origin: "https://one.example")
    let edited = asset("7", provenance: origin)
    let relisted = asset("7", provenance: origin)

    revisions.didReplaceThumbnail(of: edited)

    XCTAssertEqual(revisions.revision(for: ThumbnailSource.local(relisted, source: nil)), 1)
  }
}
