// LibraryGridFolderWidthTests.swift — the phone grid's folder tiles reach the right edge, as
// the photos under them do, and end 12 points above them (#6903).

#if os(iOS)
  import MapleCore
  import SwiftUI
  import XCTest

  @testable import Maple
  @testable import MapleLibraryUI

  private actor EmptySource: ImageSource {
    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { Data() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  @MainActor
  final class LibraryGridFolderWidthTests: XCTestCase {
    /// An iPhone, and the open iPhone Duo held upright.
    func testFolderTilesFillTheWidth() async throws {
      for (width, columns) in [(393.0, 2), (669.0, 4)] {
        let picture = try await picture(width: width, folders: columns * 2)
        // Through the second row (the system blurs the top edge), below its corners; and down
        // the first tile's left part.
        let row = picture.runs(horizontalAt: 80)
        XCTAssertEqual(row.count, columns, "\(width): \(row)")
        XCTAssertEqual(try XCTUnwrap(row.first).lowerBound, 2, accuracy: 1)
        XCTAssertEqual(try XCTUnwrap(row.last).upperBound, width - 2, accuracy: 1)
        let column = picture.runs(verticalAt: 8)
        XCTAssertGreaterThanOrEqual(column.count, 3, "\(width): two folder rows, then photos")
        XCTAssertEqual(column[2].lowerBound - column[1].upperBound, 12, accuracy: 1)
      }
    }

    /// A folder on a server has no host header, so without the count its first photo starts
    /// under the filter button. Down the third tile, clear of the button and the count.
    func testThePhotoCountKeepsTheFilterButtonOffThePhotos() async throws {
      for width in [393.0, 669.0] {
        for (counts, selecting) in [(false, false), (true, false), (true, true)] {
          let picture = try await picture(
            width: width, folders: 0, photos: 6, countsPhotos: counts, isSelecting: selecting)
          let photo = try XCTUnwrap(picture.runs(verticalAt: Int(width * 5 / 6)).first)
          if counts {
            XCTAssertGreaterThanOrEqual(photo.lowerBound, GridFilterButton.roomHeight)
          } else {
            XCTAssertLessThan(photo.lowerBound, GridFilterButton.roomHeight / 2)
          }
        }
      }
    }

    private func picture(
      width: CGFloat, folders: Int, photos: Int = 1, countsPhotos: Bool = false,
      isSelecting: Bool = false
    ) async throws -> Picture {
      let root = URL(fileURLWithPath: "/nowhere/Coast", isDirectory: true)
      let browse = BrowseViewModel()
      let names = (0..<folders).map { root.appendingPathComponent("\($0)", isDirectory: true) }
      let assets = (0..<photos).map { index in
        AssetRef(
          displayName: "\(index).dng", hintExtension: "dng", stableID: "\(index).dng",
          bytesProvider: { Data() })
      }
      await browse.loadHostListing(from: EmptySource()) {
        .init(assets: assets, subfolders: names)
      }
      if isSelecting { browse.enterSelectMode() }
      let grid = LibraryGrid(
        vm: browse, sessions: .constant([:]), sessionBuffer: BrowseSessionBuffer(),
        displayMode: .constant(.fill), onOpenEditor: { _, _ in }, onPrimeVisibleCell: { _ in },
        onReadGridFilterMetadata: folders == 0 ? { _ in throw CancellationError() } : nil,
        onNavigateFolder: { _ in }
      )
      .environment(\.libraryHostSlots, LibraryHostSlots(showsPhotoCount: countsPhotos))
      let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
      let window = UIWindow(windowScene: scene)
      window.frame = CGRect(x: 0, y: 0, width: width, height: 700)
      let host = UIHostingController(rootView: grid.ignoresSafeArea())
      host.safeAreaRegions = []
      window.rootViewController = host
      window.isHidden = false
      window.layoutIfNeeded()
      try await Task.sleep(for: .seconds(1))
      defer { window.isHidden = true }
      return try Picture(of: host.view)
    }
  }

  /// A drawn view, one pixel a point: where along a line it is not its background.
  private struct Picture {
    private let width: Int
    private let height: Int
    private var pixels: [UInt8]

    @MainActor init(of view: UIView) throws {
      let format = UIGraphicsImageRendererFormat()
      format.scale = 1
      let image = UIGraphicsImageRenderer(bounds: view.bounds, format: format).image { _ in
        view.drawHierarchy(in: view.bounds, afterScreenUpdates: true)
      }
      let drawn = try XCTUnwrap(image.cgImage)
      (width, height) = (drawn.width, drawn.height)
      pixels = Array(repeating: 0, count: width * height * 4)
      let size = (width, height)
      try pixels.withUnsafeMutableBytes { buffer in
        let context = try XCTUnwrap(
          CGContext(
            data: buffer.baseAddress, width: size.0, height: size.1, bitsPerComponent: 8,
            bytesPerRow: size.0 * 4, space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.draw(drawn, in: CGRect(x: 0, y: 0, width: size.0, height: size.1))
      }
    }

    func runs(horizontalAt y: Int) -> [Range<Double>] { runs(width) { isDrawn(x: $0, y: y) } }
    func runs(verticalAt x: Int) -> [Range<Double>] { runs(height) { isDrawn(x: x, y: $0) } }

    /// The bottom left corner, under the last photo, is background.
    private func isDrawn(x: Int, y: Int) -> Bool {
      let (here, ground) = ((y * width + x) * 4, (height - 1) * width * 4)
      return (0..<3).contains { abs(Int(pixels[here + $0]) - Int(pixels[ground + $0])) > 3 }
    }

    private func runs(_ count: Int, _ isDrawn: (Int) -> Bool) -> [Range<Double>] {
      var runs: [Range<Double>] = []
      var start: Int?
      for index in 0...count {
        let drawn = index < count && isDrawn(index)
        if drawn, start == nil { start = index }
        if !drawn, let from = start {
          runs.append(Double(from)..<Double(index))
          start = nil
        }
      }
      return runs
    }
  }
#endif
