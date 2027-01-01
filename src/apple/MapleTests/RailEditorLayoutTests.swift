import MapleEditModel
import XCTest

@testable import MapleEditorUI

@MainActor
final class RailEditorLayoutTests: XCTestCase {
  func testEachScreenGetsItsArrangement() {
    let screens: [(String, CGSize, RailEditorLayout)] = [
      ("Mac window", CGSize(width: 1440, height: 900), .side),
      ("iPad landscape", CGSize(width: 1210, height: 834), .side),
      ("iPad portrait", CGSize(width: 834, height: 1210), .stacked),
      ("open Duo, landscape", CGSize(width: 951, height: 669), .side),
      ("open Duo, portrait", CGSize(width: 669, height: 951), .ruler),
      ("iPhone", CGSize(width: 402, height: 874), .ruler),
      ("iPhone on its side", CGSize(width: 874, height: 402), .short),
      ("narrow Mac window", CGSize(width: 700, height: 800), .ruler),
    ]
    for (name, size, layout) in screens {
      XCTAssertEqual(RailEditorLayout(size: size), layout, name)
    }
  }

  func testTheRailFitsBelowTheHeaderInEverySideWindow() {
    let rail =
      CGFloat(RailEditorTool.allCases.count) * RailEditorLayout.railItemHeight
      + RailEditorLayout.railPadding * 2
    for height: CGFloat in [561, 669, 834, 900, 1400] {
      let top = RailEditorLayout.sideTop(height: height)
      XCTAssertGreaterThanOrEqual(top, RailEditorLayout.headerClearance)
      XCTAssertLessThanOrEqual(top + rail, height, "\(height)")
    }
  }

  /// The open Duo on its side: 951 by 669 points with an 84 point column at
  /// the trailing edge, whose icons end 189 points down.
  func testTheRailStandsUnderTheOpenDuosStatusIcons() {
    let size = CGSize(width: 867, height: 636)
    let status = CGRect(x: 867, y: 0, width: 84, height: 189)
    let top = RailEditorLayout.statusColumnTop(
      size: size, trailingInset: 84, occlusions: [status])
    XCTAssertEqual(top, 201)
    XCTAssertLessThanOrEqual(201 + RailEditorLayout.railHeight, size.height)
  }

  func testTheRailFitsBetweenTheStatusIconsAndThePathLine() {
    let size = CGSize(width: 867, height: 636 - 56)
    let status = CGRect(x: 867, y: 0, width: 84, height: 189)
    XCTAssertEqual(
      RailEditorLayout.statusColumnTop(size: size, trailingInset: 84, occlusions: [status]), 201)
  }

  func testTheRailKeepsItsPlaceWithoutARoomyStatusColumn() {
    let size = CGSize(width: 867, height: 636)
    let status = CGRect(x: 867, y: 0, width: 84, height: 189)
    let tall = CGRect(x: 867, y: 0, width: 84, height: 300)
    let leading = CGRect(x: -84, y: 0, width: 84, height: 189)
    let above = CGRect(x: 867, y: -82, width: 84, height: 82)
    for (inset, occlusions) in [
      (CGFloat(0), [status]), (59, [status]), (84, []), (84, [tall]), (84, [leading]),
      (84, [above]),
    ] {
      XCTAssertNil(
        RailEditorLayout.statusColumnTop(
          size: size, trailingInset: inset, occlusions: occlusions),
        "\(inset) \(occlusions)")
    }
  }

  func testThePanelStaysInsideTheWindow() {
    for size in [
      CGSize(width: 1440, height: 900), CGSize(width: 951, height: 669),
      CGSize(width: 834, height: 1210), CGSize(width: 402, height: 874),
      CGSize(width: 874, height: 402),
    ] {
      let layout = RailEditorLayout(size: size)
      XCTAssertLessThanOrEqual(layout.panelWidth(in: size), size.width)
      let maxHeight = layout.panelMaxHeight(
        in: size, sideTop: RailEditorLayout.sideTop(height: size.height))
      XCTAssertGreaterThan(maxHeight, 150)
      XCTAssertLessThan(maxHeight, size.height)
    }
  }

  func testEveryToolOpensOneRailEntry() {
    for tool in Tool.allCases {
      XCTAssertNotNil(RailEditorTool.open(for: tool), tool.rawValue)
    }
    XCTAssertEqual(RailEditorTool.open(for: .exposure), .light)
    XCTAssertEqual(RailEditorTool.open(for: .hsl), .color)
    XCTAssertEqual(RailEditorTool.open(for: .lensCorrections), .detail)
    XCTAssertEqual(RailEditorTool.open(for: .crop), .crop)
    for tool in RailEditorTool.extras {
      XCTAssertEqual(RailEditorTool.open(for: tool), .more, tool.rawValue)
    }
  }

  func testEveryChangedToolMarksOneRailEntry() {
    for tool in Tool.allCases {
      XCTAssertEqual(
        RailEditorTool.allCases.filter { $0.tools.contains(tool) }.count, 1, tool.rawValue)
    }
  }

  func testThePanelListsTheSlidersOfItsGroup() {
    XCTAssertEqual(
      RailEditorPanel.sliders(in: .light),
      [.exposure, .brightness, .contrast, .highlights, .shadows, .whites, .blacks])
    XCTAssertEqual(
      RailEditorPanel.sliders(in: .color), [.temp, .tint, .vibrance, .saturation, .richness])
    for group in ToolGroup.allCases {
      XCTAssertFalse(RailEditorPanel.sliders(in: group).isEmpty)
      XCTAssertTrue(
        Set(RailEditorPanel.sliders(in: group)).isDisjoint(with: RailEditorTool.extras))
    }
  }
}
