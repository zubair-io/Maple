import MapleCore
import QuartzCore
import SwiftUI

@MainActor final class FrameLog: NSObject {
  static let shared = FrameLog()
  private var rows: [[Double]] = []
  private var pending: (Double, Double)?
  private var observer: CFRunLoopObserver?
  private var inactive: [Double] = []
  private let out = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(
    "Documents/" + (ProcessInfo.processInfo.environment["MAPLE_FRAME_LOG_NAME"] ?? "frames.json"))

  func start() {
    #if os(iOS)
      rows.reserveCapacity(200_000)
      let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
      let hz = Float(UIScreen.main.maximumFramesPerSecond)
      link.preferredFrameRateRange = CAFrameRateRange(minimum: hz, maximum: hz, preferred: hz)
      link.add(to: .main, forMode: .common)
      observer = CFRunLoopObserverCreateWithHandler(
        nil, CFRunLoopActivity.beforeWaiting.rawValue | CFRunLoopActivity.exit.rawValue, true, CFIndex.max
      ) { [weak self] _, _ in
        MainActor.assumeIsolated {
          guard let self, let p = self.pending else { return }
          self.pending = nil
          self.rows.append([p.0, p.1, CACurrentMediaTime()])
        }
      }
      CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
      UIApplication.shared.isIdleTimerDisabled = true
      NotificationCenter.default.addObserver(
        forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
      ) { _ in
        MainActor.assumeIsolated {
          FrameLog.shared.inactive.append(CACurrentMediaTime())
          FrameLog.shared.save()
        }
      }
      Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
        MainActor.assumeIsolated { FrameLog.shared.save() }
      }
    #endif
  }
  func save() {
    let (rows, inactive, out) = (rows, inactive, out)
    DispatchQueue.global(qos: .utility).async {
      let all = ["frames": rows, "inactive": [inactive]]
      try? JSONEncoder().encode(all).write(to: out, options: .atomic)
    }
  }
  #if os(iOS)
    @objc private func tick(_ link: CADisplayLink) {
      pending = (link.timestamp, link.targetTimestamp - link.timestamp)
    }
  #endif
}

/// Test aid: how many of the sample folder's photos are on the device, from
/// the moment it is picked. Reads file flags only, so it downloads nothing.
enum ICloudLog {
  static func record(_ folder: URL) {
    guard folder.lastPathComponent.hasPrefix("Maple Test Photos") else { return }
    let out = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Documents/icloud.json")
    Thread.detachNewThread {
      var rows: [[Double]] = []
      let start = CACurrentMediaTime()
      for _ in 0..<90 {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        let photos = names.filter { $0.contains("sample-") || $0.contains("raw-") }
        let away = photos.filter { name in
          var info = stat()
          guard lstat(folder.appendingPathComponent(name).path, &info) == 0 else { return true }
          return name.hasSuffix(".icloud") || info.st_flags & 0x4000_0000 != 0
        }
        rows.append([CACurrentMediaTime() - start, Double(photos.count), Double(away.count)])
        try? JSONEncoder().encode(rows).write(to: out, options: .atomic)
        sleep(1)
      }
    }
  }
}

/// Test aid: every frame a grid asks the display for, with when it was asked,
/// how long that took and when it was really shown; and when each tile came.
final class DisplayLog: @unchecked Sendable {
  static let shared = DisplayLog()
  private let lock = NSLock()
  private var draws: [[Double]] = []
  private var tiles: [String: Double] = [:]

  func start() {
    NotificationCenter.default.addObserver(forName: .init("MapleTileShown"), object: nil, queue: nil) { note in
      guard let name = note.object as? String else { return }
      let now = CACurrentMediaTime()
      DisplayLog.shared.lock.withLock {
        if DisplayLog.shared.tiles[name] == nil { DisplayLog.shared.tiles[name] = now }
      }
    }
    #if os(iOS)
      let name = #selector(CAMetalLayer.nextDrawable)
      guard let method = class_getInstanceMethod(CAMetalLayer.self, name) else { return }
      typealias Next = @convention(c) (CAMetalLayer, Selector) -> Unmanaged<AnyObject>?
      let original = unsafeBitCast(method_getImplementation(method), to: Next.self)
      let block: @convention(block) (CAMetalLayer) -> Unmanaged<AnyObject>? = { layer in
        let asked = CACurrentMediaTime()
        let next = original(layer, name)
        let got = CACurrentMediaTime()
        guard let drawable = next?.takeUnretainedValue() as? any CAMetalDrawable else { return next }
        let log = DisplayLog.shared
        let index = log.lock.withLock { () -> Int in
          log.draws.append([asked, got, 0])
          return log.draws.count - 1
        }
        #if !targetEnvironment(simulator)
        drawable.addPresentedHandler { shown in
          let time = shown.presentedTime
          log.lock.withLock { log.draws[index][2] = time }
        }
        #endif
        return next
      }
      method_setImplementation(method, imp_implementationWithBlock(block))
    #endif
  }

  func save(beside report: URL) {
    let (draws, tiles) = lock.withLock { (self.draws, self.tiles) }
    let published = CACurrentMediaTime() - LaunchTimeline.shared.elapsedNow()
      + (LaunchTimeline.shared.elapsed(for: .gridPublished) ?? 0)
    struct Out: Encodable { let draws: [[Double]]; let tiles: [String: Double]; let published: Double }
    let out = report.deletingPathExtension().appendingPathExtension("display.json")
    try? JSONEncoder().encode(Out(draws: draws, tiles: tiles, published: published)).write(to: out)
  }
}
