import XCTest

@testable import MapleCore
@testable import MapleLibrary

/// Batch rename carried out by a source that conforms to `SourceFileOperations`.
@MainActor
final class BatchRenameSourceRoutingTests: XCTestCase {
  private actor RenamingSource: ImageSource, SourceFileOperations {
    enum Answer { case complete, reversed, withoutLast, lastTwice }
    private let answer: Answer
    private(set) var batches: [SourceRenameBatch] = []

    init(answer: Answer = .complete) {
      self.answer = answer
    }

    private func shaped<Item>(_ items: [Item]) -> [Item] {
      switch answer {
      case .complete: items
      case .reversed: items.reversed()
      case .withoutLast: Array(items.dropLast())
      case .lastTwice: items + items.suffix(1)
      }
    }

    private func names(_ batch: SourceRenameBatch) -> [String] {
      batch.assets.indices.map { "shot-\(batch.sequenceStart + $0).dng" }
    }

    func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
      shaped(
        zip(batch.assets, names(batch)).map {
          BatchRenamePreviewItem(id: $0.id, oldFilename: $0.displayName, newFilename: $1)
        })
    }

    func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] {
      batches.append(batch)
      return shaped(
        zip(batch.assets, names(batch)).map {
          BatchRenameApplyResult(
            id: $0.id, oldFilename: $0.displayName, outcome: .renamed(newFilename: $1))
        })
    }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private actor ReadOnlySource: ImageSource {
    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private let assets = ["a.dng", "b.dng", "c.dng"].map {
    AssetRef(
      displayName: $0, hintExtension: "dng", stableID: "remote-\($0)",
      thumbnailProvenance: .remote(origin: "host.test"), bytesProvider: { Data() })
  }

  private func renamed(_ results: [BatchRenameApplyResult]?) -> [String?] {
    (results ?? []).map {
      if case .renamed(let name) = $0.outcome { name } else { nil }
    }
  }

  func testTheSourceGetsTheWholeBatchAsTheSheetDescribesIt() async {
    let source = RenamingSource()
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: source)
    XCTAssertEqual(vm.routing, .source)
    vm.template = "shot-{n}.{ext}"
    vm.sequenceStart = 7
    vm.sequencePadWidth = 3
    vm.collision = .skip
    await vm.apply()

    let batches = await source.batches
    XCTAssertEqual(batches.count, 1, "one call for the whole batch")
    XCTAssertEqual(batches.first?.assets.map(\.id), assets.map(\.id))
    XCTAssertEqual(batches.first?.template, "shot-{n}.{ext}")
    XCTAssertEqual(batches.first?.sequenceStart, 7)
    XCTAssertEqual(batches.first?.sequencePadWidth, 3)
    XCTAssertEqual(batches.first?.collision, .skip)
  }

  func testThePreviewAndTheRenameAgree() async {
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: RenamingSource())
    await vm.refreshPreview()
    XCTAssertEqual(vm.preview.map(\.newFilename), ["shot-1.dng", "shot-2.dng", "shot-3.dng"])
    XCTAssertTrue(vm.canApply)
    await vm.apply()
    XCTAssertEqual(renamed(vm.applyResults), vm.preview.map(\.newFilename))
  }

  func testResultsComeBackInSelectionOrderWhateverOrderTheSourceUsed() async {
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: RenamingSource(answer: .reversed))
    await vm.apply()
    XCTAssertEqual(vm.preview.map(\.id), assets.map(\.id))
    XCTAssertEqual(vm.applyResults?.map(\.id), assets.map(\.id))
    XCTAssertEqual(renamed(vm.applyResults), ["shot-1.dng", "shot-2.dng", "shot-3.dng"])
  }

  func testAPhotoTheSourceDidNotAnswerForIsReportedNotDropped() async {
    let vm = BatchRenameViewModel(
      assets: assets, renamingThrough: RenamingSource(answer: .withoutLast))
    await vm.apply()
    XCTAssertEqual(vm.preview.count, 3)
    XCTAssertEqual(vm.preview.last?.error, BatchRenameViewModel.noSourceResult)
    XCTAssertEqual(vm.applyResults?.count, 3)
    XCTAssertEqual(vm.applyResults?.last?.outcome, .failed(BatchRenameViewModel.noSourceResult))
    XCTAssertEqual(renamed(vm.applyResults), ["shot-1.dng", "shot-2.dng", nil])
  }

  func testAPhotoAnsweredTwiceKeepsItsFirstAnswer() async {
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: RenamingSource(answer: .lastTwice))
    await vm.apply()
    XCTAssertEqual(vm.applyResults?.count, 3)
  }

  func testATemplateThatChangesTheExtensionIsRefusedBeforeTheSourceIsAsked() async {
    let source = RenamingSource()
    let jpegs = assets.map {
      AssetRef(
        displayName: ($0.displayName as NSString).deletingPathExtension + ".jpg",
        hintExtension: "jpg", stableID: $0.stableID, bytesProvider: { Data() })
    }
    let vm = BatchRenameViewModel(assets: jpegs, renamingThrough: source)
    await vm.apply()
    let batches = await source.batches
    XCTAssertTrue(batches.isEmpty)
    XCTAssertEqual(
      vm.applyResults?.first?.outcome, .failed(BatchRenameViewModel.extensionSafetyError))
  }

  private actor SlowFirstSource: ImageSource, SourceFileOperations {
    private var held: CheckedContinuation<Void, Never>?
    private(set) var previews = 0

    func releaseTheFirstPreview() {
      held?.resume()
      held = nil
    }

    func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
      previews += 1
      if previews == 1 { await withCheckedContinuation { held = $0 } }
      return batch.assets.map {
        BatchRenamePreviewItem(
          id: $0.id, oldFilename: $0.displayName,
          newFilename: batch.template.replacingOccurrences(of: "{ext}", with: "dng"))
      }
    }

    private(set) var renamedTemplates: [String] = []

    func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] {
      renamedTemplates.append(batch.template)
      return batch.assets.map {
        BatchRenameApplyResult(
          id: $0.id, oldFilename: $0.displayName,
          outcome: .renamed(
            newFilename: batch.template.replacingOccurrences(of: "{ext}", with: "dng")))
      }
    }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  func testATemplateEditedWhileApplyAwaitsItsPreviewIsNotRenamedUnchecked() async {
    let source = SlowFirstSource()
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: source)
    vm.template = "checked.{ext}"
    let apply = Task { await vm.apply() }
    while await source.previews < 1 { await Task.yield() }

    vm.template = "unchecked.jpg"
    vm.sequenceStart = 40
    vm.collision = .replace
    await source.releaseTheFirstPreview()
    await apply.value

    let renamed = await source.renamedTemplates
    XCTAssertEqual(renamed, ["checked.{ext}"], "the rename is of the batch that was checked")
    XCTAssertEqual(
      vm.applyResults?.map(\.outcome),
      assets.map { _ in .renamed(newFilename: "checked.dng") })
  }

  func testATemplateThatWasUnsafeWhenApplyStartedStaysRefusedWhateverItBecomes() async {
    let source = SlowFirstSource()
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: source)
    vm.template = "unsafe.jpg"
    let apply = Task { await vm.apply() }
    while await source.previews < 1 { await Task.yield() }

    vm.template = "safe.{ext}"
    await source.releaseTheFirstPreview()
    await apply.value

    let renamed = await source.renamedTemplates
    XCTAssertTrue(renamed.isEmpty)
    XCTAssertEqual(
      vm.applyResults?.first?.outcome, .failed(BatchRenameViewModel.extensionSafetyError))
  }

  func testAnOlderPreviewThatFinishesLateDoesNotReplaceTheNewerOne() async {
    let source = SlowFirstSource()
    let vm = BatchRenameViewModel(assets: assets, renamingThrough: source)

    vm.template = "older.jpg"
    let older = Task { await vm.refreshPreview() }
    while await source.previews < 1 { await Task.yield() }

    vm.template = "newer.{ext}"
    await vm.refreshPreview()
    XCTAssertEqual(vm.preview.map(\.newFilename), assets.map { _ in "newer.dng" })
    XCTAssertFalse(vm.isPreviewing)
    XCTAssertTrue(vm.canApply)

    await source.releaseTheFirstPreview()
    await older.value
    XCTAssertEqual(
      vm.preview.map(\.newFilename), assets.map { _ in "newer.dng" },
      "the template on screen is the one previewed")
    XCTAssertTrue(vm.preview.allSatisfy { $0.error == nil }, "and its extension check stands")
    XCTAssertTrue(vm.canApply)
    XCTAssertFalse(vm.isPreviewing)
  }

  func testASourceThatCannotRenameOpensTheSheetReadOnly() async {
    for source in [ReadOnlySource() as (any ImageSource)?, nil] {
      let vm = BatchRenameViewModel(assets: assets, renamingThrough: source)
      XCTAssertEqual(vm.routing, .unsupported(BatchRenameViewModel.readOnlySourceReason))
      await vm.refreshPreview()
      XCTAssertFalse(vm.canApply)
      XCTAssertEqual(vm.preview.first?.error, BatchRenameViewModel.readOnlySourceReason)
      await vm.apply()
      XCTAssertEqual(
        vm.applyResults?.map(\.outcome),
        assets.map { _ in .failed(BatchRenameViewModel.readOnlySourceReason) })
    }
  }
}
