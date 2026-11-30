import Foundation

/// `multipart/form-data` for Immich's upload endpoint. Immutable: each part returns a new form.
struct ImmichMultipartForm: Sendable {
  let boundary: String
  private let parts: [Data]

  init(boundary: String = "maple-\(UUID().uuidString)") {
    self.init(boundary: boundary, parts: [])
  }

  private init(boundary: String, parts: [Data]) {
    self.boundary = boundary
    self.parts = parts
  }

  var contentType: String { "multipart/form-data; boundary=\(boundary)" }

  var body: Data {
    parts.reduce(into: Data()) { $0.append($1) } + Data("--\(boundary)--\r\n".utf8)
  }

  func field(_ name: String, _ value: String) -> ImmichMultipartForm {
    appending(
      header: "Content-Disposition: form-data; name=\"\(name)\"\r\n\r\n", payload: Data(value.utf8))
  }

  func file(_ name: String, fileName: String, mimeType: String, data: Data) -> ImmichMultipartForm {
    let safeName = fileName.replacingOccurrences(of: "\"", with: "_")
    return appending(
      header: "Content-Disposition: form-data; name=\"\(name)\"; filename=\"\(safeName)\"\r\n"
        + "Content-Type: \(mimeType)\r\n\r\n",
      payload: data)
  }

  private func appending(header: String, payload: Data) -> ImmichMultipartForm {
    let part = Data("--\(boundary)\r\n\(header)".utf8) + payload + Data("\r\n".utf8)
    return ImmichMultipartForm(boundary: boundary, parts: parts + [part])
  }
}
