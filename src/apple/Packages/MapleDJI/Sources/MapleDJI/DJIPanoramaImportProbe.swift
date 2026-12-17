import Foundation
import Observation

@MainActor
@Observable
public final class DJIPanoramaImportProbe {
  public private(set) var items: [DJIImportItem] = []
  public private(set) var selected: Set<String> = []
  public private(set) var busy = false
  public private(set) var status = "Connect to the drone’s Wi-Fi, then find originals."
  public private(set) var failure: String?
  public private(set) var done: Int64 = 0
  public private(set) var total: Int64 = 0
  public private(set) var completedFiles = 0
  public private(set) var exportDirectory: URL?
  public private(set) var complete = false
  public var storage = 1
  @ObservationIgnored private let library = DJIPanoramaLibrary()
  @ObservationIgnored private let importer = DJIPanoramaBatch()
  @ObservationIgnored private var operation: Task<Void, Never>?
  @ObservationIgnored private var generation = UUID()

  public init() {}

  public func findFolders(connection: DJIConnectionProbe) {
    guard !busy else { return }
    items = []
    selected = []
    exportDirectory = nil
    complete = false
    completedFiles = 0
    start()
    status = "Finding panorama folders…"
    let token = generation
    let storage = storage
    operation = Task { [self] in
      do {
        let folders = try await library.folders(storage: storage) { [weak self] done, total in
          guard let self, self.generation == token else { return }
          self.done = Int64(done)
          self.total = Int64(total)
        }
        try Task.checkCancellation()
        guard generation == token else { return }
        self.items = folders.map(DJIImportItem.panorama)
        do {
          let raw = try await connection.allRawPhotos(storage: storage)
          let normal = try await library.datedPhotos(raw)
          guard generation == token else { return }
          self.items += normal
        } catch is CancellationError { throw CancellationError() } catch {
          guard generation == token else { return }
          self.failure =
            "Panoramas are available, but normal photos could not be fully loaded. Reconnect and scan again to include them."
        }
        busy = false
        status =
          items.isEmpty
          ? "No original photos or standard panorama folders found."
          : "\(folders.count) panorama folders and \(items.filter { !$0.isPanorama }.count) normal DNGs found. Select a date or individual items."
      } catch { failed(error, token: token) }
    }
  }

  public func toggle(_ ids: Set<String>) {
    guard !busy else { return }
    selected = ids.isSubset(of: selected) ? selected.subtracting(ids) : selected.union(ids)
  }

  public func selectAll() {
    guard !busy else { return }
    let all = Set(items.map(\.id))
    selected = selected == all ? [] : all
  }

  public func storageChanged() {
    guard !busy else { return }
    items = []
    selected = []
    failure = nil
    status = "Find originals in the selected storage."
  }

  public func download(name: String) {
    guard !busy, !selected.isEmpty else { return }
    let chosen = items.filter { selected.contains($0.id) }
    start()
    exportDirectory = nil
    complete = false
    completedFiles = 0
    status = "Preparing the import…"
    let token = generation
    operation = Task { [self] in
      do {
        let receipt = try await importer.download(items: chosen, name: name) {
          [weak self] progress in
          guard let self, self.generation == token else { return }
          self.exportDirectory = progress.directory
          self.status = progress.status
          self.done = progress.done
          self.total = progress.total
          self.completedFiles = progress.completedFiles
        }
        try Task.checkCancellation()
        guard generation == token else { return }
        exportDirectory = receipt.directory
        completedFiles = receipt.files
        complete = true
        busy = false
        let empty =
          receipt.emptyFolders > 0 ? " \(receipt.emptyFolders) folders contained no DNGs." : ""
        status =
          "Downloaded \(receipt.files) validated originals (\(ByteCountFormatter.string(fromByteCount: receipt.bytes, countStyle: .file))).\(empty)"
      } catch { failed(error, token: token) }
    }
  }

  public func cancel() {
    generation = UUID()
    operation?.cancel()
    operation = nil
    busy = false
    status = "Stopped. Completed files remain in DJI Imports; the set is incomplete."
    complete = false
    done = 0
    total = 0
  }

  private func start() {
    generation = UUID()
    failure = nil
    busy = true
    done = 0
    total = 0
  }

  private func failed(_ error: Error, token: UUID) {
    guard generation == token else { return }
    busy = false
    failure = error.localizedDescription
    status = "The operation did not complete. Any validated files already copied remain available."
  }
}
