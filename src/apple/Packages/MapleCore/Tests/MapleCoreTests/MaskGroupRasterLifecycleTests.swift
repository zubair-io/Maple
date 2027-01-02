import CoreGraphics
import XCTest

@testable import MapleCore
@testable import MapleRender

@MainActor
final class MaskGroupRasterLifecycleTests: EditorTestCase {
  private let digests = ["a123456789abcdef", "b123456789abcdef"]
  private func staged() async throws -> URL {
    let source = try XCTUnwrap(
      Bundle.module.url(forResource: "portrait-skin-test", withExtension: "png"))
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(
      "mask-group-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let asset = directory.appendingPathComponent("portrait.png")
    try FileManager.default.copyItem(at: source, to: asset)
    let store = MaskRasterStore(directory: directory.appendingPathComponent(".maple/masks"))
    for (index, digest) in digests.enumerated() {
      let bytes = (0..<64 * 48).map { UInt8(($0 % 64 < 32) == (index == 0) ? 255 : 0) }
      _ = try await store.raster(for: digest, model: "apple-vision-person-instance/1") {
        (64, 48, bytes)
      }
    }
    let components = try digests.enumerated().map { index, digest in
      try XCTUnwrap(
        MaskComponent(
          mask: .bitmap(
            recipe: BitmapRecipe(
              person: index, facialSkin: true, bodySkin: true,
              model: "apple-vision-person-instance/1", digest: digest), rasterId: 0),
          combine: index == 0 ? .add : .subtract))
    }
    var model = AdjustmentModel.default
    model.localAdjustments = [
      LocalAdjustment(
        mask: .group(MaskGroup(components: components, opacity: 0.75)),
        adjustments: PartialAdjustments(exposure: 1))
    ]
    let sidecar = XMPSidecarStore(rawURL: asset)
    await sidecar.update(model: model, culling: CullingState())
    await sidecar.flush()
    return asset
  }

  func testReopenRegistersEveryComponent() async throws {
    let asset = try await staged()
    defer { try? FileManager.default.removeItem(at: asset.deletingLastPathComponent()) }
    let session = EditSession(asset: AssetRef(url: asset))
    await session.loadSidecar()
    let layer = try XCTUnwrap(session.model.localAdjustments.first)
    let ids = layer.mask.bitmapMasks.map(\.rasterId)
    XCTAssertEqual(ids.count, 2)
    XCTAssertEqual(Set(ids).count, 2)
    XCTAssertFalse(ids.contains(0))
    XCTAssertEqual(session.model, session.originalModel)
    let scope = try await EditSession.renderScopeSample(
      asset: session.asset, model: session.model, layerIndex: 0)
    XCTAssertGreaterThan(scope.total, 0)
  }
}
