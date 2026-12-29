import MapleCore
import XCTest

@testable import Maple
@testable import MapleCanvasUI
@testable import MapleEditorUI

/// #5710: which screens draw the editor and Preview photo edge to edge.
final class FullBleedCanvasTests: XCTestCase {
  func testOpenDuoIsFullBleedInBothOrientations() {
    for screen in [CGSize(width: 669, height: 951), CGSize(width: 951, height: 669)] {
      XCTAssertTrue(FullBleedCanvas.isAllowed(idiom: .phone, screen: screen), "\(screen)")
    }
  }

  func testConventionalLandscapeIPhoneKeepsItsInset() {
    for screen in [
      CGSize(width: 932, height: 430), CGSize(width: 874, height: 402),
      CGSize(width: 667, height: 375),
    ] {
      XCTAssertFalse(FullBleedCanvas.isAllowed(idiom: .phone, screen: screen), "\(screen)")
    }
  }

  func testPortraitIPhoneIsFullBleed() {
    XCTAssertTrue(FullBleedCanvas.isAllowed(idiom: .phone, screen: CGSize(width: 402, height: 874)))
  }

  func testIPadAndMacAreFullBleedAtAnyShape() {
    for idiom: MapleDeviceIdiom in [.pad, .mac] {
      XCTAssertTrue(
        FullBleedCanvas.isAllowed(idiom: idiom, screen: CGSize(width: 2000, height: 400)))
    }
  }

  func testAnUnmeasuredScreenDoesNotDisableFullBleed() {
    XCTAssertTrue(FullBleedCanvas.isAllowed(idiom: .phone, screen: .zero))
  }

  /// A host whose bars come and go over the photo: one frame at every size.
  func testAPhotoThatFillsTheWindowDoesSoAtEverySize() {
    for (idiom, screen) in [
      (.phone, CGSize(width: 402, height: 874)), (.phone, CGSize(width: 874, height: 402)),
      (.phone, CGSize(width: 466, height: 678)), (.phone, CGSize(width: 951, height: 669)),
      (.pad, CGSize(width: 320, height: 1180)), (.mac, CGSize(width: 500, height: 800)),
    ] as [(MapleDeviceIdiom, CGSize)] {
      let area = PhotoCanvasArea(
        width: screen.width, screen: screen, idiom: idiom, fillsWindow: true)
      XCTAssertFalse(area.isCompact, "\(screen)")
      XCTAssertTrue(area.reachesEdges, "\(screen)")
    }
  }

  func testOtherwiseANarrowScreenKeepsTheCompactFrame() {
    let phone = PhotoCanvasArea(
      width: 402, screen: CGSize(width: 402, height: 874), idiom: .phone, fillsWindow: false)
    XCTAssertTrue(phone.isCompact)
    XCTAssertFalse(phone.reachesEdges)
    let sideways = PhotoCanvasArea(
      width: 874, screen: CGSize(width: 874, height: 402), idiom: .phone, fillsWindow: false)
    XCTAssertFalse(sideways.isCompact)
    XCTAssertFalse(sideways.reachesEdges)
    let mac = PhotoCanvasArea(
      width: 500, screen: CGSize(width: 500, height: 800), idiom: .mac, fillsWindow: false)
    XCTAssertTrue(mac.reachesEdges)
  }
}
