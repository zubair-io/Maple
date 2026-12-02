import XCTest

@testable import MapleCore
@testable import MapleFormats

final class AssetRefHostReferenceTests: XCTestCase {
  private struct HostAsset: Hashable, Sendable {
    let server: String
    let id: Int
  }

  private func remoteAsset(_ reference: HostAsset?) -> AssetRef {
    AssetRef(
      displayName: "photo.dng", hintExtension: "dng", stableID: "remote-1",
      thumbnailProvenance: .remote(origin: "host.test"), hostReference: reference,
      bytesProvider: { Data() })
  }

  func testAnAssetHasNoHostReferenceUnlessGivenOne() {
    XCTAssertNil(AssetRef(url: URL(fileURLWithPath: "/tmp/photo.dng")).hostReference)
    XCTAssertNil(remoteAsset(nil).hostReference)
  }

  func testAFileAssetCarriesItsHostReference() {
    let reference = HostAsset(server: "host.test", id: 7)
    let asset = AssetRef(url: URL(fileURLWithPath: "/tmp/photo.dng"), hostReference: reference)
    XCTAssertEqual(asset.hostReference as? HostAsset, reference)
  }

  func testACopyWithOtherBytesKeepsTheHostReferenceAndStaysEqual() {
    let reference = HostAsset(server: "host.test", id: 7)
    let asset = remoteAsset(reference)
    let copy = AssetRef(asset, bytesProvider: { Data([1]) })
    XCTAssertEqual(copy.hostReference as? HostAsset, reference)
    XCTAssertEqual(copy.thumbnailProvenance, .remote(origin: "host.test"))
    XCTAssertEqual(copy, asset)
    XCTAssertEqual(copy.hashValue, asset.hashValue)
  }

  func testAnSMBRenameKeepsTheHostReference() throws {
    let reference = HostAsset(server: "host.test", id: 7)
    let renamed = try remoteAsset(reference)
      .renamedSMB(to: "renamed.dng", at: "/renamed.dng", source: SMBSource())
    XCTAssertEqual(renamed.hostReference as? HostAsset, reference)
    XCTAssertEqual(renamed.displayName, "renamed.dng")
  }

  func testTwoOriginsAreDifferentProvenances() {
    XCTAssertNotEqual(
      AssetRef.ThumbnailProvenance.remote(origin: "one.test"), .remote(origin: "two.test"))
  }

  func testASourceGivesNoProvenanceOrReferenceUnlessItSaysSo() async {
    let local = FilesystemSource()
    XCTAssertNil(local.listedProvenance)
    XCTAssertNil(local.hostReference(for: ImageRef(id: "a", displayName: "a.dng")))
    XCTAssertEqual(SMBSource().listedProvenance, .smb)
  }
}
