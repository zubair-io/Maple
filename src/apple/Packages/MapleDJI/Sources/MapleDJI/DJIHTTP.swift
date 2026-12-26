import Foundation

/// The three kinds of read the drone's file server is asked for. Nothing here
/// can write to the drone.
protocol DJIHTTP: Sendable {
  func head(_ url: URL) async throws -> HTTPURLResponse
  /// The first `limit` bytes, or the whole file when it is shorter.
  func prefix(of url: URL, limit: Int) async throws -> Data
  /// Downloads to a temporary file the caller removes. `progress` gets the
  /// bytes received so far.
  func download(_ url: URL, progress: @escaping @Sendable (Int64) -> Void) async throws
    -> (file: URL, response: HTTPURLResponse)
}

final class DJIDroneHTTP: DJIHTTP {
  private let session: URLSession

  init() {
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 20
    configuration.timeoutIntervalForResource = 600
    configuration.httpMaximumConnectionsPerHost = 4
    configuration.allowsCellularAccess = false
    configuration.urlCache = nil
    session = URLSession(configuration: configuration, delegate: NoRedirects(), delegateQueue: nil)
  }

  deinit { session.invalidateAndCancel() }

  func head(_ url: URL) async throws -> HTTPURLResponse {
    var request = URLRequest(url: url, timeoutInterval: 5)
    request.httpMethod = "HEAD"
    return try await Self.http(connected { try await self.session.data(for: request).1 })
  }

  func prefix(of url: URL, limit: Int) async throws -> Data {
    var request = URLRequest(url: url, timeoutInterval: 10)
    request.setValue("bytes=0-\(limit - 1)", forHTTPHeaderField: "Range")
    return try await connected {
      let (bytes, response) = try await self.session.bytes(for: request)
      // A server that ignores Range answers 200 with the whole original, so
      // the read ends at the limit either way.
      defer { bytes.task.cancel() }
      guard [200, 206].contains(try Self.http(response).statusCode) else { return Data() }
      var data = Data(capacity: limit)
      for try await byte in bytes {
        data.append(byte)
        if data.count == limit { break }
      }
      return data
    }
  }

  func download(_ url: URL, progress: @escaping @Sendable (Int64) -> Void) async throws
    -> (file: URL, response: HTTPURLResponse)
  {
    let (file, response) = try await connected {
      try await self.session.download(from: url, delegate: DownloadObserver(progress: progress))
    }
    return (file, try Self.http(response))
  }

  private func connected<T>(_ request: () async throws -> T) async throws -> T {
    do { return try await request() } catch let error as URLError {
      switch error.code {
      case .cancelled: throw CancellationError()
      case .cannotCreateFile, .cannotOpenFile, .cannotWriteToFile, .cannotCloseFile,
        .cannotMoveFile:
        throw DJIFailure.message(
          "This device could not store the copy. Check how much room is left.")
      default: throw DJIFailure.connectionLost
      }
    }
  }

  private static func http(_ response: URLResponse) throws -> HTTPURLResponse {
    guard let response = response as? HTTPURLResponse else {
      throw DJIFailure.message("The drone returned an invalid file response.")
    }
    return response
  }
}

/// A redirect is the drone's way of saying a folder exists; following it is
/// refused by its server.
private class NoRedirects: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest
  ) async -> URLRequest? { nil }
}

/// The async download never calls `didWriteData`, so the task's own count is
/// watched instead.
private final class DownloadObserver: NoRedirects, @unchecked Sendable {
  private let progress: @Sendable (Int64) -> Void
  private var watching: NSKeyValueObservation?

  init(progress: @escaping @Sendable (Int64) -> Void) { self.progress = progress }

  func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) {
    watching = task.observe(\.countOfBytesReceived) { [progress] task, _ in
      progress(task.countOfBytesReceived)
    }
  }
}
