#if DEBUG
  import CoreGraphics
  import Foundation
  import ImageIO

  /// A drone that is not there, for tests and the design audit. It answers the
  /// same reads as the real file server, down to its redirects.
  final class DJIPretendDrone: DJIHTTP, @unchecked Sendable {
    struct File: Sendable {
      let head: Data
      /// Padded with zeros to this length, as a file with a hole.
      let bytes: Int64
      let date: Date
    }

    struct Behaviour: Sendable {
      var answerDelay: Duration = .zero
      var downloadDelay: Duration = .zero
      /// Downloads after this many never finish.
      var holdsAfter = Int.max
      /// Downloads after this many fail as a dropped Wi-Fi would.
      var dropsAfter = Int.max { didSet { isGone = false } }
      /// Files that never come, though the drone still answers for them.
      var broken: Set<String> = []
      /// The whole file does not come, but its parts do.
      var needsParts: Set<String> = []
      /// Nothing is answered at all.
      var isGone = false
      /// Scan requests after this many are never answered.
      var holdsScanAfter = Int.max
      /// Whether a part of a file can be asked for.
      var sendsParts = true
    }

    private let lock = NSLock()
    private var held: [String: File] = [:]
    private var rules = Behaviour()
    private var downloads = 0
    private var folderReads = 0
    private var asked = 0
    private var log: [String] = []

    var behaviour: Behaviour {
      get { lock.withLock { rules } }
      set { lock.withLock { rules = newValue } }
    }
    /// How often a file or folder was asked about.
    var questions: Int { lock.withLock { asked } }
    var downloadedPaths: [String] { lock.withLock { log } }

    func add(_ path: String, _ file: File) { lock.withLock { held[path] = file } }
    func remove(_ path: String) { lock.withLock { held[path] = nil } }

    private func path(_ url: URL) -> String {
      URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?
        .first { $0.name == "path" }?.value ?? ""
    }

    private func hold() async throws -> Never {
      while true { try await Task.sleep(for: .seconds(60)) }
    }

    func head(_ url: URL) async throws -> HTTPURLResponse {
      lock.withLock { asked += 1 }
      let path = path(url)
      let rules = behaviour
      if rules.isGone { throw DJIFailure.connectionLost }
      if path.hasPrefix("DCIM/PANORAMA/"), path.hasSuffix("/") {
        let count = lock.withLock {
          folderReads += 1
          return folderReads
        }
        if count > rules.holdsScanAfter { try await hold() }
      }
      if rules.answerDelay > .zero { try await Task.sleep(for: rules.answerDelay) }
      if path.hasSuffix("/") {
        let exists = lock.withLock { held.keys.contains { $0.hasPrefix(path) } }
        return response(
          url, exists ? 301 : 404,
          exists
            ? ["Location": url.absoluteString.replacingOccurrences(of: "/v2?", with: "/v2/?")]
            : [:])
      }
      guard let file = lock.withLock({ held[path] }) else { return response(url, 404, [:]) }
      let formatter = DateFormatter()
      formatter.locale = Locale(identifier: "en_US_POSIX")
      formatter.timeZone = .gmt
      formatter.dateFormat = "EEE, dd MMM yyyy HH:mm:ss 'GMT'"
      return response(
        url, 200,
        [
          "Content-Length": String(file.bytes), "Content-Type": "application/octet-stream",
          "Last-Modified": formatter.string(from: file.date),
        ])
    }

    func read(_ url: URL, from start: Int64, limit: Int) async throws -> Data {
      if behaviour.isGone { throw DJIFailure.connectionLost }
      guard let file = lock.withLock({ held[path(url)] }), start < file.bytes else { return Data() }
      return file.head.dropFirst(Int(start)).prefix(limit)
    }

    func download(
      _ url: URL, part: Range<Int64>?, progress: @escaping @Sendable (Int64) -> Void
    ) async throws -> (file: URL, response: HTTPURLResponse) {
      let path = path(url)
      let rules = behaviour
      let (count, file) = lock.withLock {
        downloads += 1
        return (downloads, held[path])
      }
      guard let file else { return (temporary(), response(url, 404, [:])) }
      let range = (rules.sendsParts ? part : nil)?.clamped(to: 0..<file.bytes) ?? 0..<file.bytes
      let bytes = Int64(range.count)
      progress(bytes / 3)
      if count > rules.dropsAfter {
        behaviour.isGone = true
        throw DJIFailure.connectionLost
      }
      if rules.broken.contains(path) || part == nil && rules.needsParts.contains(path) {
        throw DJIFailure.connectionLost
      }
      progress(bytes * 5 / 8)
      if count > rules.holdsAfter { try await hold() }
      if rules.downloadDelay > .zero { try await Task.sleep(for: rules.downloadDelay) }
      let copy = temporary()
      try file.head.dropFirst(Int(range.lowerBound)).prefix(range.count).write(to: copy)
      let handle = try FileHandle(forWritingTo: copy)
      try handle.truncate(atOffset: UInt64(bytes))
      try handle.close()
      lock.withLock { log.append(path) }
      let isPart = part != nil && rules.sendsParts
      let place = "bytes \(range.lowerBound)-\(range.upperBound - 1)/\(file.bytes)"
      return (
        copy,
        response(
          url, isPart ? 206 : 200,
          ["Content-Length": String(bytes)].merging(isPart ? ["Content-Range": place] : [:]) { $1 })
      )
    }

    private func temporary() -> URL {
      FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    }

    private func response(_ url: URL, _ status: Int, _ headers: [String: String])
      -> HTTPURLResponse
    {
      HTTPURLResponse(
        url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: headers)!
    }
  }

  extension DJIPretendDrone {
    /// The smallest file that passes for a whole DNG, with a preview after its
    /// raw data where this camera's own files keep one.
    static func dng(preview: Data = Data(), taken: Date? = nil) -> Data {
      let written = DateFormatter()
      written.locale = Locale(identifier: "en_US_POSIX")
      written.timeZone = .gmt
      written.dateFormat = "yyyy:MM:dd HH:mm:ss"
      let time = Data((taken.map(written.string(from:)) ?? "").utf8)
      let tags: [(UInt16, UInt16, UInt32, [UInt8])] = [
        (256, 4, 1, .le32(2)), (257, 4, 1, .le32(2)), (258, 3, 1, .le16(16) + [0, 0]),
        (259, 3, 1, .le16(1) + [0, 0]), (262, 3, 1, .le16(32803) + [0, 0]),
        (273, 4, 1, .le32(182)), (277, 3, 1, .le16(1) + [0, 0]),
        (278, 4, 1, .le32(2)), (279, 4, 1, .le32(8)),
        (33421, 3, 2, [2, 0, 2, 0]), (33422, 1, 4, [0, 1, 1, 2]),
        (50706, 1, 4, [1, 4, 0, 0]), (50707, 1, 4, [1, 1, 0, 0]),
        (50717, 4, 1, .le32(65535)),
      ]
      let entries = tags.flatMap { tag, type, count, value -> [UInt8] in
        .le16(tag) + .le16(type) + .le32(count) + value
      }
      let head: [UInt8] = [0x49, 0x49, 42, 0] + .le32(8) + .le16(UInt16(tags.count)) + entries
      return Data(head + [0, 0, 0, 0, 16, 0, 32, 0, 48, 0, 64, 0]) + time + preview
    }

    /// The start of an MP4 of `bytes` that holds a picture, and where that is.
    static func mp4(bytes: Int64, picture: Data) -> (head: Data, picture: Range<Int64>) {
      func box(_ kind: String, _ length: Int) -> Data {
        Data([UInt8]([UInt8].le32(UInt32(length)).reversed()) + Array(kind.utf8))
      }
      let index = box("ftyp", 16) + Data("isom".utf8) + Data(count: 4) + box("moov", 8)
      let start = Int64(index.count + 8)
      let head = index + box("mdat", Int(bytes) - index.count) + picture
      return (head, start..<(start + Int64(picture.count)))
    }

    /// A plain landscape, one for each number.
    static func preview(_ number: Int, width: Int = 480) -> Data {
      let size = CGSize(width: width, height: 320)
      let space = CGColorSpaceCreateDeviceRGB()
      guard
        let context = CGContext(
          data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8,
          bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
      else { return Data() }
      func colour(_ red: Double, _ green: Double, _ blue: Double) -> CGColor {
        CGColor(red: red, green: green, blue: blue, alpha: 1)
      }
      let warmth = Double((number * 37) % 100) / 100
      let sky = [
        colour(0.85, 0.55 + 0.2 * warmth, 0.4 + 0.3 * warmth),
        colour(0.25 + 0.2 * warmth, 0.35, 0.5),
      ]
      if let gradient = CGGradient(colorsSpace: space, colors: sky as CFArray, locations: [0, 1]) {
        context.drawLinearGradient(
          gradient, start: CGPoint(x: 0, y: 110), end: CGPoint(x: 0, y: 320),
          options: [
            .drawsBeforeStartLocation
          ])
      }
      for ridge in 0..<3 {
        let shade = 0.3 - Double(ridge) * 0.09
        context.setFillColor(colour(shade * (0.8 + warmth * 0.4), shade, shade * 0.9))
        context.move(to: .zero)
        for x in stride(from: 0.0, through: size.width, by: 8) {
          let wave = sin(x / (70 - Double(ridge) * 14) + Double(number * (ridge + 2)))
          context.addLine(to: CGPoint(x: x, y: 170 - Double(ridge) * 50 + wave * 26))
        }
        context.addLine(to: CGPoint(x: size.width, y: 0))
        context.fillPath()
      }
      let data = NSMutableData()
      guard let image = context.makeImage(),
        let destination = CGImageDestinationCreateWithData(
          data, "public.jpeg" as CFString, 1, nil)
      else { return Data() }
      CGImageDestinationAddImage(destination, image, nil)
      CGImageDestinationFinalize(destination)
      return data as Data
    }
  }
#endif
