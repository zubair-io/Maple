import XCTest

@testable import MapleEditModel
@testable import MapleFormats

/// `papp:LensFrameVersion` (#6836): which framing a lens-corrected picture has.
final class LensFrameXMPTests: XCTestCase {
  private let crop =
    "crs:HasCrop=\"True\" crs:CropTop=\"0.1\" crs:CropLeft=\"0.1\" crs:CropBottom=\"0.9\" crs:CropRight=\"0.9\""
  private let papp = "xmlns:papp=\"http://ns.justmaple.app/photo/1.0/\""

  private func sidecar(_ attributes: String) -> String {
    """
    <x:xmpmeta xmlns:x="adobe:ns:meta/">
      <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
        <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" \(attributes)/>
      </rdf:RDF>
    </x:xmpmeta>
    """
  }

  private func stamps(_ xml: String) -> [String] {
    xml.components(separatedBy: "papp:LensFrameVersion=\"").dropFirst().map { String($0.prefix(1)) }
  }

  private func save(_ model: AdjustmentModel, over source: String) -> String {
    XMPSerializer.serialize(
      model: model, culling: CullingState(), passthrough: XMPParser.parsePassthrough(source))
  }

  func testAnOlderMapleCropKeepsItsFramingAlsoWhileTheCropIsLifted() throws {
    let source = sidecar("\(papp) papp:Profile=\"Auto\" \(crop)")
    var model = try XMPParser.parse(source).0
    XCTAssertEqual(model.lensFrameIsLegacy, true)
    let saved = save(model, over: source)
    XCTAssertEqual(stamps(saved), ["1"])
    XCTAssertEqual(try XMPParser.parse(saved).0.lensFrameIsLegacy, true)
    model.crop = .identity
    XCTAssertEqual(stamps(save(model, over: source)), ["1"])
  }

  func testStampedAndLightroomCropsGetTheCurrentFraming() throws {
    for source in [sidecar("\(papp) papp:LensFrameVersion=\"2\" \(crop)"), sidecar(crop)] {
      let model = try XMPParser.parse(source).0
      XCTAssertNil(model.lensFrameIsLegacy)
      XCTAssertEqual(stamps(save(model, over: source)), ["2"])
    }
  }

  func testAPictureWithNothingPlacedOnItIsUnstamped() throws {
    let source = sidecar("\(papp) crs:Exposure2012=\"+1.00\"")
    let model = try XMPParser.parse(source).0
    XCTAssertNil(model.lensFrameIsLegacy)
    XCTAssertEqual(stamps(save(model, over: source)), [])
  }

  func testCountsRemovalsThisAppOnlyCarriesThrough() throws {
    let source = sidecar("\(papp) papp:InpaintRemovals=\"[{}]\"")
    let model = try XMPParser.parse(source).0
    XCTAssertEqual(model.lensFrameIsLegacy, true)
    XCTAssertEqual(stamps(save(model, over: source)), ["1"])
  }
}
