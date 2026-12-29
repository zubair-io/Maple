// NonRawAsShotWhiteBalanceTests.swift — #6882: an unedited JPEG, PNG, TIFF or
// HEIC opens at the default white balance and renders the file's own colors.

import CoreGraphics
import CoreImage
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleRender

@MainActor
final class NonRawAsShotWhiteBalanceTests: XCTestCase {
  /// The sky at the top of the photo in #6882.
  private let sky: [UInt8] = [77, 132, 188]

  private func writeSky(as type: UTType, extension ext: String) throws -> URL {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    let side = 64
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
        space: XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB)),
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    context.setFillColor(
      red: CGFloat(sky[0]) / 255, green: CGFloat(sky[1]) / 255, blue: CGFloat(sky[2]) / 255,
      alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: side, height: side))
    let url = dir.appendingPathComponent("sky.\(ext)")
    let destination = try XCTUnwrap(
      CGImageDestinationCreateWithURL(url as CFURL, type.identifier as CFString, 1, nil))
    CGImageDestinationAddImage(
      destination, try XCTUnwrap(context.makeImage()),
      [kCGImageDestinationLossyCompressionQuality: 1.0] as CFDictionary)
    XCTAssertTrue(CGImageDestinationFinalize(destination))
    return url
  }

  private func openedSession(_ url: URL) async -> EditSession {
    let session = EditSession(asset: AssetRef(url: url))
    await session.loadSidecar()
    return session
  }

  func testUneditedPhotosOpenAtTheDefaultWhiteBalance() async throws {
    for (type, ext) in [(UTType.jpeg, "jpg"), (.png, "png"), (.tiff, "tif"), (.heic, "heic")] {
      let session = await openedSession(try writeSky(as: type, extension: ext))
      XCTAssertTrue(session.hasLoadedSidecar, ext)
      XCTAssertEqual(session.model.temperature, 6500, ext)
      XCTAssertEqual(session.model.tint, 0, ext)
      XCTAssertEqual(session.asShotCCT, 6500, ext)
      XCTAssertEqual(session.asShotTint, 0, ext)
      XCTAssertFalse(session.hasEdits(in: .color), ext)
    }
  }

  func testAnUneditedJpegRendersTheFilesOwnColor() async throws {
    let session = await openedSession(try writeSky(as: .jpeg, extension: "jpg"))
    let decodedImage = await session.pipeline.decodeSceneLinearNonRaw(asset: session.asset)
    let decoded = try XCTUnwrap(decodedImage)
    let rendered = session.pipeline.processSceneLinearNonRaw(
      decoded: decoded, model: session.model, targetPrimariesOverride: .srgb)

    var pixel = [UInt8](repeating: 0, count: 4)
    CIContext().render(
      rendered, toBitmap: &pixel, rowBytes: 4, bounds: CGRect(x: 32, y: 32, width: 1, height: 1),
      format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB))
    for channel in 0..<3 {
      XCTAssertEqual(
        Int(pixel[channel]), Int(sky[channel]), accuracy: 2, "channel \(channel): \(pixel)")
    }
  }
}
