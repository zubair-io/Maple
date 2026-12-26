import XCTest

@testable import MapleDJI

final class DJICaptureReplayTests: XCTestCase {
  func testOwnerCaptureStreamingAndAllCompleteCatalogues() throws {
    guard let path = ProcessInfo.processInfo.environment["MAPLE_DJI_CAPTURE_PCAP"] else {
      throw XCTSkip("Private owner trace is not bundled; synthetic wire fixtures run in CI.")
    }
    let bytes = [UInt8](try Data(contentsOf: URL(fileURLWithPath: path)))
    XCTAssertEqual(Array(bytes.prefix(4)), [0xd4, 0xc3, 0xb2, 0xa1])
    var streams: [UInt16: DJIStream] = [:]
    var manifests: [String: DJIManifest] = [:]
    var frameCount = 0
    var offset = 24
    while offset + 16 <= bytes.count {
      let size = Int(bytes.u32(offset + 8))
      offset += 16
      guard offset + size <= bytes.count else {
        XCTFail("Truncated capture")
        return
      }
      let frame = Array(bytes[offset..<(offset + size)])
      offset += size
      guard frame.count >= 42, frame[12] == 8, frame[13] == 0, frame[23] == 17,
        Array(frame[26..<30]) == [192, 168, 2, 1]
      else { continue }
      let header = 14 + Int(frame[14] & 15) * 4 + 8
      guard header + 20 <= frame.count else { continue }
      let packet = Array(frame.dropFirst(header))
      guard packet[6] == 3 else { continue }
      let session = packet.u16(2)
      var stream = streams[session] ?? DJIStream()
      let incoming = stream.append(Array(packet.dropFirst(20)))
      streams[session] = stream
      for message in incoming where message.set == 0 && message.command == 0x27 {
        guard message.payload.count >= 10, message.payload[1] == 1 else { continue }
        frameCount += 1
        let query = message.payload.u16(4)
        let key = "\(session)-\(query)"
        var manifest = manifests[key] ?? DJIManifest(sequence: query)
        try manifest.accept(message.payload)
        manifests[key] = manifest
      }
    }
    XCTAssertEqual(frameCount, 98)
    XCTAssertEqual(manifests.count, 16)
    var rawCount = 0
    var recordCount = 0
    for manifest in manifests.values {
      XCTAssertTrue(manifest.complete)
      let photos = try manifest.photos()
      if manifest.chunks[0]?.count == 45 {
        let panoramas = try manifest.catalogue().panoramas
        XCTAssertEqual(panoramas.count, 10)
        XCTAssertTrue(panoramas.allSatisfy { $0.sourceCount == 1 })
      }
      rawCount += photos.count
      recordCount += Int(try XCTUnwrap(manifest.chunks[0]?.count))
      for photo in photos {
        XCTAssertEqual(photo.storage, 1)
        XCTAssertGreaterThan(photo.listedBytes, 0)
        XCTAssertTrue(photo.dngPath.hasPrefix("DCIM/"))
        XCTAssertTrue(photo.dngPath.hasSuffix(".DNG"))
      }
    }
    XCTAssertEqual(recordCount, 320)
    XCTAssertEqual(rawCount, 86)
  }
}
