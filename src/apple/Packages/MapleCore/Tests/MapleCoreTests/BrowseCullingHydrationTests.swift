// A Browse tile reads only its culling; opening or rating the photo still
// hydrates the whole sidecar and keeps its develop settings (#6464).

import XCTest

@testable import MapleCore
@testable import MapleRender

@MainActor
final class BrowseCullingHydrationTests: EditorTestCase {
  private static let syntheticDNG: URL = {
    var url = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 { url.deleteLastPathComponent() }
    return url.appendingPathComponent("MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng")
  }()

  private func makeRawWithSidecar(exposure: Double, stars: Int) async throws -> URL {
    let dir = try SidecarContractIO.makeTempDirectory(prefix: "browse-culling")
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    let raw = dir.appendingPathComponent("grey.dng")
    try FileManager.default.copyItem(at: Self.syntheticDNG, to: raw)
    var model = AdjustmentModel.default
    model.exposure = exposure
    let store = XMPSidecarStore(rawURL: raw)
    await store.update(model: model, culling: CullingState(stars: stars))
    await store.flush()
    return raw
  }

  func test_browseCullingShowsTheSavedRatingWithoutHydratingTheEdit() async throws {
    let raw = try await makeRawWithSidecar(exposure: 1.5, stars: 4)
    let session = EditSession(asset: AssetRef(url: raw))

    await session.loadCullingForBrowse()

    XCTAssertEqual(session.culling.stars, 4)
    XCTAssertFalse(session.hasLoadedSidecar)
    XCTAssertNil(session.asShotCCT)
  }

  func test_aRatingAfterBrowseCullingKeepsTheSavedDevelopSettings() async throws {
    let raw = try await makeRawWithSidecar(exposure: 1.5, stars: 4)
    let session = EditSession(asset: AssetRef(url: raw))
    await session.loadCullingForBrowse()

    try await session.setCulling { $0.flag = .pick }
    await session.flushPendingSidecarWrite()

    let xml = try String(contentsOf: SidecarPath.sidecarURL(for: raw), encoding: .utf8)
    let (model, culling) = try XMPParser.parse(xml)
    XCTAssertEqual(model.exposure, 1.5, accuracy: 1e-9)
    XCTAssertEqual(culling.stars, 4)
    XCTAssertEqual(culling.flag, .pick)
  }

  func test_aPhotoWithoutASidecarKeepsDefaultCulling() async throws {
    let dir = try SidecarContractIO.makeTempDirectory(prefix: "browse-culling-none")
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    let raw = dir.appendingPathComponent("grey.dng")
    try FileManager.default.copyItem(at: Self.syntheticDNG, to: raw)
    let session = EditSession(asset: AssetRef(url: raw))

    await session.loadCullingForBrowse()

    XCTAssertEqual(session.culling, CullingState())
    XCTAssertFalse(session.hasLoadedSidecar)
  }

  func test_aFailedReadIsRetriedOnTheNextAppearance() async throws {
    let raw = try await makeRawWithSidecar(exposure: 0, stars: 3)
    let sidecar = SidecarPath.sidecarURL(for: raw)
    let saved = try Data(contentsOf: sidecar)
    try Data([0xFF, 0xFE, 0xFD, 0x00, 0xC3]).write(to: sidecar)
    let session = EditSession(asset: AssetRef(url: raw))

    await session.loadCullingForBrowse()
    XCTAssertEqual(session.culling.stars, 0)

    try saved.write(to: sidecar)
    await session.loadCullingForBrowse()
    XCTAssertEqual(session.culling.stars, 3)
  }
}
