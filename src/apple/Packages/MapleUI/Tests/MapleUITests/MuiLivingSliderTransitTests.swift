import SwiftUI
import XCTest

@testable import MapleUI
@testable import MapleUIAtoms
@testable import MapleUIMolecules

@MainActor
final class MuiLivingSliderTransitTests: XCTestCase {
  func testTheReadoutMatchesTheSlidersOwn() {
    XCTAssertEqual(MuiLivingSlider.readout(value: 0, range: -100...100), "0")
    XCTAssertEqual(
      MuiLivingSlider.readout(value: 0.5, range: -5...5),
      MuiLivingSliderMath.format(value: 0.5, range: -5...5))
  }

  #if os(macOS)
    func testTheLineFillsOnlyBetweenTheDefaultAndTheValue() throws {
      let line = try bitmap(
        MuiSliderLine(pct: 0.8, defaultPct: 0.5, isFocused: false).frame(width: 200, height: 18))
      XCTAssertTrue(isAmber(line, x: 130, y: 9))
      XCTAssertFalse(isAmber(line, x: 60, y: 9))
      let resting = try bitmap(
        MuiSliderLine(pct: 0.5, defaultPct: 0.5, isFocused: false).frame(width: 200, height: 18))
      XCTAssertFalse(isAmber(resting, x: 130, y: 9))
    }

    func testTheTapeKeepsItsNeedleStillWhileTheScaleMoves() throws {
      let tapes = try [0.2, 0.45].map {
        try bitmap(
          MuiSliderTape(pct: $0, defaultPct: 0.5, isFine: false).frame(width: 300, height: 40))
      }
      for tape in tapes {
        let needle = try XCTUnwrap(tape.colorAt(x: 150, y: 1)?.usingColorSpace(.sRGB))
        XCTAssertGreaterThan(needle.alphaComponent, 0.9)
        XCTAssertGreaterThan(needle.redComponent, needle.blueComponent + 0.2)
      }
      XCTAssertNotEqual(tapes[0].tiffRepresentation, tapes[1].tiffRepresentation)
    }

    private func bitmap(_ view: some View) throws -> NSBitmapImageRep {
      let image = try XCTUnwrap(ImageRenderer(content: view).cgImage)
      return NSBitmapImageRep(cgImage: image)
    }

    private func isAmber(_ image: NSBitmapImageRep, x: Int, y: Int) -> Bool {
      guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { return false }
      return color.alphaComponent > 0.5 && color.redComponent > color.blueComponent + 0.2
    }
  #endif
}
