// ExportPanel+VM.swift — view-model for the editor's Export panel (#3403).
//
// Owns the panel's transient state (format, quality, busy flag, surfaced
// error) and the platform-neutral half of an export attempt: rendering the
// session at full quality and staging the bytes on disk as
// `<displayName>.<ext>` so the iOS share sheet can hand a real file to
// Files / Photos / AirDrop. The macOS save-panel path stays in
// `MapleExporter.exportWithSavePanel` — it owns its own destination URL.
//
// #3450 — the render and the encode run OFF the main actor, and an attempt
// is a cancellable task rather than a bare `await`. `EditSession` is
// `@MainActor`, so the first wiring baked a 100MP RAW on the main thread:
// the phone editor froze for the whole export (its own busy state could
// not even animate) and XCUITest's accessibility query gave up with
// "main thread busy for 30.0s". Only the published state below — busy
// flag, error string, staged file — belongs on the main actor; the heavy
// work hops away via `BlockingWork.run` (a Dispatch queue, deliberately
// NOT the cooperative pool, which is core-count sized and would starve
// under repeated exports — PR #3455 review) and hops back once.
//
// Pattern (issue #192): the `+VM.swift` sibling MUST NOT `import SwiftUI`
// (a grep gate in CI enforces it) so every branch here is unit-testable
// from `MapleTests/ExportPanelVMTests` without a live render — both the
// render and the encode are injected seams.

import CoreImage
import Foundation
import MapleLibrary
import Observation

/// A rendered export written to disk, ready for the share sheet.
struct StagedExportFile: Identifiable {
  let url: URL
  var id: URL { url }
}

@MainActor
@Observable
final class ExportPanelVM {
  /// Bakes `session` into a CIImage graph (full-resolution or fast-fit, encoded
  /// to the format's primaries). `@MainActor`
  /// because `EditSession` is; the work here is cheap — the graph is lazy,
  /// and `RenderActor` already owns the decode and the develop.
  typealias Renderer = @MainActor (EditSession, ExportOptions) async throws -> CIImage
  /// Evaluates that graph and encodes it — the expensive half. Synchronous
  /// and unisolated on purpose: `encodeOffPool` below is what moves it off
  /// the main actor, so *where* it runs is decided by this file (and
  /// asserted by `ExportPanelVMTests`) rather than by the closure's own
  /// isolation.
  typealias Encoder = @Sendable (CIImage, ExportOptions) throws -> Data
  /// Puts the encoded bytes on disk. Injected for the same reason the
  /// encode is: it is blocking (a 16-bit TIFF of a 100MP frame is most of a
  /// gigabyte) and its exact ordering against cancellation is what
  /// `testCancelBetweenTheWriteAndThePublishRemovesTheOrphanedFile` pins.
  typealias Writer = @Sendable (Data, URL) throws -> Void
  /// Uploads a staged JPEG (file, name) next to the photo's original in Immich (#6259).
  typealias ImmichSender = @MainActor (URL, String) async throws -> Void

  var format: ExportFileFormat = .jpegSRGB
  var quality: Double = 0.92
  var sizeOption: ExportSizeOption = .fast
  private(set) var isExporting = false
  private(set) var exportError: String?
  /// Non-nil once `stageForSharing` has written the file; the panel binds
  /// its share sheet to it and clears it when the sheet goes away.
  var stagedFile: StagedExportFile?
  /// Resolved output filename cached off the main thread for the iOS/iPadOS
  /// Output section so SwiftUI `body` never performs synchronous disk I/O.
  private(set) var resolvedOutputFileName: String?
  private(set) var sentToImmich = false

  private let render: Renderer
  private let encode: Encoder
  private let writeFile: Writer
  /// Bumped by every start and every cancel. A result whose generation no
  /// longer matches belongs to an attempt the user walked away from — it is
  /// dropped rather than published over whatever replaced it.
  private var generation = 0
  private var exportTask: Task<Void, Never>?

  init(
    render: @escaping Renderer = {
      try await $0.renderForExport(sizeOption: $1.sizeOption, primaries: $1.format.encodePrimaries)
    },
    encode: @escaping Encoder = { try MapleExporter.encode($0, options: $1) },
    write: @escaping Writer = { try $0.write(to: $1, options: .atomic) }
  ) {
    self.render = render
    self.encode = encode
    self.writeFile = write
  }

  /// Convenience initializer for tests or callers that do not inspect `ExportOptions`.
  convenience init(
    render: @escaping @MainActor (EditSession) async throws -> CIImage,
    encode: @escaping Encoder = { try MapleExporter.encode($0, options: $1) },
    write: @escaping Writer = { try $0.write(to: $1, options: .atomic) }
  ) {
    self.init(
      render: { session, _ in try await render(session) },
      encode: encode,
      write: write
    )
  }

  var options: ExportOptions {
    ExportOptions(format: format, quality: quality, sizeOption: sizeOption)
  }

  /// Lossy formats expose the quality slider; TIFF and PNG are lossless.
  var showsQualityControl: Bool {
    switch format {
    case .jpegSRGB, .jpegP3, .heicP3: return true
    case .tiff16, .png: return false
    }
  }

  nonisolated static func uniqueOutputFileName(
    stem: String,
    ext: String,
    in directory: URL? = nil
  ) -> String {
    let baseName = "\(stem).\(ext)"
    guard let directory else { return baseName }
    var suffix = 1
    var candidate = baseName
    while FileManager.default.fileExists(
      atPath: directory.appendingPathComponent(candidate).path
    ) {
      suffix += 1
      candidate = "\(stem)-\(suffix).\(ext)"
    }
    return candidate
  }

  private func sanitizedStem(for asset: AssetRef) -> String {
    // PhotoKit uses its slash-bearing localIdentifier as the display name
    // until the original filename is looked up. Keep that identity in the
    // name, but never let it create subdirectories in the staging location.
    let safeName = asset.displayName
      .components(separatedBy: CharacterSet(charactersIn: "/\\:"))
      .joined(separator: "_")
      .trimmingCharacters(in: .whitespacesAndNewlines)
    return safeName.isEmpty ? "Untitled" : safeName
  }

  func outputFileName(for asset: AssetRef, in directory: URL? = nil) -> String {
    Self.uniqueOutputFileName(
      stem: sanitizedStem(for: asset),
      ext: format.fileExtension,
      in: directory
    )
  }

  func refreshOutputFileName(
    for asset: AssetRef,
    in directory: URL = FileManager.default.temporaryDirectory
  ) async {
    let stem = sanitizedStem(for: asset)
    let ext = format.fileExtension
    guard
      let resolved = try? await BlockingWork.run({
        Self.uniqueOutputFileName(stem: stem, ext: ext, in: directory)
      })
    else { return }
    if sanitizedStem(for: asset) == stem, format.fileExtension == ext {
      resolvedOutputFileName = resolved
    }
  }

  // MARK: - Resolution & Dimensions

  /// Returns the estimated target long edge in pixels for `.fast` export.
  func fastExportLongEdge(for session: EditSession) -> Int {
    let rawTarget =
      session.fastTargetSize
      ?? (session.nativeImageSize != .zero
        ? CanvasMath(
          viewportPx: CGSize(width: 1920, height: 1080), nativeImageSize: session.nativeImageSize,
          pixelScale: 0
        ).fastTargetSize : nil)
    let maxEdge = max(rawTarget?.width ?? 0, rawTarget?.height ?? 0)
    return maxEdge > 0 ? Int(maxEdge.rounded()) : 2040
  }

  /// Resolution label for a size option, e.g. "2040px" or "Full Size".
  func sizeOptionTitle(_ option: ExportSizeOption, session: EditSession? = nil) -> String {
    switch option {
    case .fast:
      if let session {
        let edge = fastExportLongEdge(for: session)
        return "\(edge)px"
      }
      return option.displayName
    case .full:
      return option.displayName
    }
  }

  /// Estimated output pixel dimensions for the current asset and size option.
  func outputDimensions(for session: EditSession) -> CGSize? {
    let native = session.nativeImageSize
    guard native.width > 0, native.height > 0 else { return nil }
    let uncropped: CGSize
    switch sizeOption {
    case .full:
      uncropped = native
    case .fast:
      let edge = CGFloat(fastExportLongEdge(for: session))
      let maxNative = max(native.width, native.height)
      guard maxNative > 0 else { return nil }
      let scale = min(edge / maxNative, 1.0)
      uncropped = CGSize(
        width: (native.width * scale).rounded(),
        height: (native.height * scale).rounded()
      )
    }
    return CropImageStage.exportOutputSize(session.model.crop, uncroppedSize: uncropped)
  }

  /// Formatted description for the Output section, e.g. "Size: 2040 × 1360 px".
  func outputDimensionsDescription(for session: EditSession) -> String {
    if let dims = outputDimensions(for: session) {
      let w = Int(dims.width)
      let h = Int(dims.height)
      switch sizeOption {
      case .fast:
        return "Size: \(w) × \(h) px"
      case .full:
        return "Size: \(w) × \(h) px (Full)"
      }
    }
    return sizeOption == .fast ? "Size: 2040px" : "Size: Full resolution"
  }

  // MARK: - Attempts

  /// Runs one export attempt as a cancellable task, owning the busy flag
  /// and surfacing any thrown error on `exportError` for the panel to
  /// display. This is the macOS save-panel path's entry point; the returned
  /// task is its join point (and the unit tests').
  @discardableResult
  func begin(_ work: @escaping @MainActor () async throws -> Void) -> Task<Void, Never> {
    let gen = startAttempt()
    let task = Task { @MainActor [weak self] in
      do {
        try await work()
        self?.finish(gen, with: nil)
      } catch {
        self?.finish(gen, with: error)
      }
    }
    exportTask = task
    return task
  }

  /// Full-quality render of `session`, written into `directory` and
  /// published on `stagedFile` for the share sheet. Leaves `stagedFile` nil
  /// (and `exportError` set) when the render, the encode, or the write
  /// fails, and publishes nothing at all when the attempt was cancelled or
  /// superseded by a newer one.
  @discardableResult
  func beginStagingForSharing(
    session: EditSession,
    in directory: URL = FileManager.default.temporaryDirectory
  ) -> Task<Void, Never> {
    let gen = startAttempt()
    let task = Task { @MainActor [weak self] in
      guard let self else { return }
      await self.runStaging(session: session, directory: directory, gen: gen)
    }
    exportTask = task
    return task
  }

  /// `beginStagingForSharing` plus the join — the shape the tests and any
  /// `async` call site read best.
  func stageForSharing(
    session: EditSession,
    in directory: URL = FileManager.default.temporaryDirectory
  ) async {
    await beginStagingForSharing(session: session, in: directory).value
  }

  /// Renders a JPEG with the panel's size and quality and hands it to
  /// `send`; the staged file is removed afterwards whatever happens.
  @discardableResult
  func beginSendingToImmich(
    session: EditSession, send: @escaping ImmichSender,
    in directory: URL = FileManager.default.temporaryDirectory
  ) -> Task<Void, Never> {
    let gen = startAttempt()
    sentToImmich = false
    let options = ExportOptions(format: .jpegSRGB, quality: quality, sizeOption: sizeOption)
    let stem = sanitizedStem(for: session.asset)
    let task = Task { @MainActor [weak self] in
      guard let self else { return }
      let staging = directory.appendingPathComponent(UUID().uuidString, isDirectory: true)
      defer { try? FileManager.default.removeItem(at: staging) }
      do {
        let image = try await render(session, options)
        try guardLive(gen)
        let data = try await encodeOffPool(image, options: options)
        try guardLive(gen)
        let fileName = "\(stem).\(options.format.fileExtension)"
        let fileURL = staging.appendingPathComponent(fileName)
        let writeFile = self.writeFile
        try await BlockingWork.run {
          try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true)
          try writeFile(data, fileURL)
        }
        try guardLive(gen)
        try await send(fileURL, fileName)
        try guardLive(gen)
        sentToImmich = true
        finish(gen, with: nil)
      } catch {
        finish(gen, with: error)
      }
    }
    exportTask = task
    return task
  }

  /// The panel's Cancel while an export is running: stop the task, drop
  /// whatever it produces afterwards, and clear the busy state now so the
  /// UI comes back immediately instead of waiting out a bake that has no
  /// interruption point once `CIContext` has entered it.
  func cancelExport() {
    exportTask?.cancel()
    exportTask = nil
    generation &+= 1
    isExporting = false
  }

  /// Clears `stagedFile` when the share sheet closes. If the user dismissed
  /// the share sheet without completing an activity, removes the unshared
  /// temporary file so it neither wastes disk space nor consumes the base
  /// filename for the next export (#5281).
  func finishSharing(completed: Bool) {
    guard let file = stagedFile else { return }
    stagedFile = nil
    if !completed {
      try? FileManager.default.removeItem(at: file.url)
    }
  }

  // MARK: - Internals

  private func startAttempt() -> Int {
    exportTask?.cancel()
    generation &+= 1
    isExporting = true
    exportError = nil
    return generation
  }

  private func finish(_ gen: Int, with error: Error?) {
    guard gen == generation else { return }
    exportTask = nil
    isExporting = false
    guard let error, !(error is CancellationError) else { return }
    exportError = error.localizedDescription
  }

  private func runStaging(session: EditSession, directory: URL, gen: Int) async {
    let options = self.options
    do {
      let image = try await render(session, options)
      try guardLive(gen)
      let data = try await encodeOffPool(image, options: options)
      try guardLive(gen)
      let stem = sanitizedStem(for: session.asset)
      let ext = options.format.fileExtension
      try await publish(data, stem: stem, ext: ext, in: directory, gen: gen)
      finish(gen, with: nil)
    } catch {
      finish(gen, with: error)
    }
  }

  /// Throws `CancellationError` when this attempt has been cancelled or
  /// superseded — the single guard every publish point goes through.
  private func guardLive(_ gen: Int) throws {
    guard gen == generation, !Task.isCancelled else { throw CancellationError() }
  }

  /// The expensive half, off the main actor AND off the cooperative pool.
  /// `BlockingWork.run` hands it to a Dispatch queue: a `Task.detached`
  /// would park a cooperative thread for the whole bake, and a few
  /// start/cancel cycles would exhaust a pool sized to the core count
  /// (PR #3455 review).
  /// `options` is the snapshot the render used, so a format change mid-export
  /// cannot encode a P3 render into an sRGB file.
  private func encodeOffPool(_ image: CIImage, options: ExportOptions) async throws -> Data {
    let encode = self.encode
    return try await BlockingWork.run { try encode(image, options) }
  }

  /// Writes the bytes and publishes them — deleting the file again if the
  /// attempt goes stale in the window between the two. Without that, a
  /// Cancel landing just after the write orphans up to a gigabyte in the
  /// temp directory that nothing ever comes back for (PR #3455 review).
  private func publish(
    _ data: Data,
    stem: String,
    ext: String,
    in directory: URL,
    gen: Int
  ) async throws {
    let writeFile = self.writeFile
    let url = try await BlockingWork.run {
      let fileName = Self.uniqueOutputFileName(stem: stem, ext: ext, in: directory)
      let targetURL = directory.appendingPathComponent(fileName)
      try writeFile(data, targetURL)
      return targetURL
    }
    do {
      try guardLive(gen)
    } catch {
      // Only ever this attempt's orphan: an earlier attempt that already
      // published the same filename still owns that file.
      if stagedFile?.url != url {
        try? FileManager.default.removeItem(at: url)
      }
      throw error
    }
    resolvedOutputFileName = url.lastPathComponent
    stagedFile = StagedExportFile(url: url)
  }
}
