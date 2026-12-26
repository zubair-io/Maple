import Foundation
import Network

/// A bounded connection experiment with read-only media requests (#5877).
/// Mavic 4 Pro registration/framing follows the owner's working DJI Fly trace.
@MainActor
final class DJIDatalink {
  var log: (String) -> Void = { _ in }
  private var connection: NWConnection?
  private var ready = false
  private let remotePort: NWEndpoint.Port = 9003
  private var error: Error?
  private var generation = UUID()
  private let session = UInt16.random(in: 0x1000..<0xfffe)
  private let base = UInt16.random(in: 0x1000..<0xf000) & 0xfff8
  private let beaconSession = UInt16.random(in: 1...UInt16.max)
  private let startedAt = ProcessInfo.processInfo.systemUptime
  private var sequence: UInt16 = 0
  private var dumlSequence: UInt16 = 0xa000
  private var counter: UInt8 = 0
  private var tunnelSequence: UInt32 = 0
  private var videoCursor: UInt16 = 0
  private var downloadCursor: UInt16 = 0
  private var handshakeReceived = false
  private var frames: [DJIFrame] = []
  private var stream = DJIStream()
  private var heartbeat: Task<Void, Never>?
  private var identity = ""
  private var identityCounter: UInt32 = 0
  private var querySequence: UInt16 = 12
  private var activeTransfer: UInt16?
  private var activeFileTransfer = false
  private var packetCounts: [UInt8: Int] = [:]
  private var controlCounts: [UInt8: Int] = [:]
  private var modernRegistrationSeen = false
  private var modernRegistrationAnswered = false
  private var localDeviceID: [UInt8] = []
  private var peerDeviceID: [UInt8]?
  private var identityReportID: UInt16?
  private var identityReportAccepted = false

  func open(identity: String) async throws {
    stop()
    self.identity = String(identity.prefix(19))
    localDeviceID = try DJIWLM.deviceID(identity: self.identity)
    ready = false
    error = nil
    let parameters = NWParameters.udp
    parameters.requiredInterfaceType = .wifi
    let connection = NWConnection(host: "192.168.2.1", port: remotePort, using: parameters)
    self.connection = connection
    let token = generation
    connection.stateUpdateHandler = { [weak self] state in
      Task { @MainActor in
        guard let self, self.generation == token else { return }
        switch state {
        case .ready: self.ready = true
        case .failed(let error): self.error = error
        case .waiting(let error): self.log("UDP waiting: \(error.localizedDescription)")
        default: break
        }
      }
    }
    connection.start(queue: .main)
    try await wait(seconds: 10) { self.ready }
    receive(connection, token: token)
    log("UDP ready on Wi-Fi; drone port 9003, system-selected phone port.")
    let payload =
      [UInt8].le16(base)
      + Array(
        [UInt8].hex(
          "000064006400c005140000640000019001c005140000640014006400c00514000064000101040102"
        ).dropFirst(2))
    for _ in 0..<10 {
      if handshakeReceived { break }
      send(type: 0, payload: payload)
      try await Task.sleep(for: .milliseconds(350))
    }
    guard handshakeReceived else {
      throw ProbeFailure.message(
        "No UDP handshake reply from the drone. Check the Wi-Fi connection and close DJI Fly.")
    }
    sequence = base &+ 8
    heartbeat = Task { [weak self] in
      var ticks = 0
      while !Task.isCancelled {
        guard let self else { return }
        self.ack()
        if ticks % 10 == 0 { self.sendIdentity() }
        ticks += 1
        try? await Task.sleep(for: .milliseconds(50))
      }
    }
    sendIdentity()
    try await reportIdentity()
    try await wait(seconds: 6) { self.modernRegistrationAnswered }
    log("Answered peer-addressed WLM registration; catalogue access must still be verified.")
    try await Task.sleep(for: .milliseconds(200))
  }

  func catalogue(cursor: UInt32 = 1, panoramaChildren: Bool = false) async throws -> DJICatalogue {
    guard ready, connection != nil else {
      throw ProbeFailure.message("Connect the media session first.")
    }
    querySequence &+= 1
    let query = querySequence
    activeTransfer = query
    defer {
      mediaRequest(DJIMedia.transfer(sequence: query, release: true))
      activeTransfer = nil
    }
    frames = []
    stream = DJIStream()
    let requestSequence = mediaRequest(
      DJIMedia.listQuery(sequence: query, cursor: cursor, panoramaChildren: panoramaChildren))
    var manifest = DJIManifest(sequence: query)
    let deadline = ContinuousClock.now.advanced(by: .seconds(12))
    var proceeded = false
    while !manifest.complete {
      try Task.checkCancellation()
      if let error { throw error }
      let incoming = frames
      frames = []
      for frame in incoming where frame.set == 0 {
        if let code = DJIMedia.listRejection(frame, requestSequence: requestSequence) {
          throw ProbeFailure.message(
            String(
              format: "The drone rejected the %@ request (code %02X%@).",
              panoramaChildren ? "panorama source-list" : "photo-list", code,
              code == 0xd6 ? ": invalid parameters" : ""))
        }
        guard frame.command == 0x27 else { continue }
        if frame.payload.count >= 10, frame.payload[0] == 0x4a, frame.payload[1] == 4,
          frame.payload.u16(4) == query
        {
          throw ProbeFailure.message(
            "The drone ended the media-list transfer before returning a complete list.")
        }
        if frame.payload.count >= 6, frame.payload[0] == 0x4a,
          frame.payload[1] == 3, frame.payload.u16(4) == query, !proceeded
        {
          mediaRequest(DJIMedia.transfer(sequence: query, release: false))
          proceeded = true
        }
        try manifest.accept(frame.payload)
      }
      guard ContinuousClock.now < deadline else {
        log(
          "UDP packet counts: \(packetCounts.sorted { $0.key < $1.key }.map { String(format: "%02x=%d", $0.key, $0.value) }.joined(separator: ", "))"
        )
        throw ProbeFailure.message(
          "No complete media list arrived before the request timed out. Export diagnostics to inspect this list request."
        )
      }
      try await Task.sleep(for: .milliseconds(50))
    }
    let catalogue = try manifest.catalogue(panoramaParent: panoramaChildren ? cursor : nil)
    log(
      "Validated \(panoramaChildren ? "panorama children" : "catalogue"): \(catalogue.photos.count) original photo candidates, \(catalogue.panoramas.count) panorama entries."
    )
    return catalogue
  }

  func firstPanoramaSource(
    _ group: DJIPanorama, directory: URL, kind: DJIPanoramaData.Kind = .pano,
    progress: @escaping @MainActor (Int64, Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    guard ready, connection != nil, let count = group.sourceCount, count > 0 else {
      throw ProbeFailure.message(
        "Connect and select a panorama with a verified component count first.")
    }
    querySequence &+= 1
    let query = querySequence
    let file = DJIPanoramaFile(sequence: query)
    activeTransfer = query
    activeFileTransfer = true
    defer {
      mediaRequest(DJIPanoramaData.close(sequence: query))
      activeTransfer = nil
      activeFileTransfer = false
      Task { await file.discard() }
    }
    frames = []
    stream = DJIStream()
    let requestID = mediaRequest(
      DJIPanoramaData.request(sequence: query, parent: group.id, subIndex: 1, kind: kind))
    log(
      "Requested native \(kind == .original ? "ORIGIN" : "PANO") component 1; source format and RAW availability are unverified."
    )
    mediaRequest(DJIPanoramaData.ack(sequence: query, next: 0, pending: []))
    let deadline = ContinuousClock.now.advanced(by: .seconds(600))
    var idleDeadline = ContinuousClock.now.advanced(by: .seconds(30))
    var lastBytes: Int64 = 0
    while ContinuousClock.now < deadline && ContinuousClock.now < idleDeadline {
      try Task.checkCancellation()
      if let error { throw error }
      let incoming = frames
      frames = []
      for frame in incoming {
        if let code = DJIMedia.listRejection(frame, requestSequence: requestID) {
          throw ProbeFailure.message(
            String(
              format:
                "The drone rejected the native panorama component request (code %02X). RAW source access remains unconfirmed.",
              code))
        }
        guard frame.set == 0, frame.command == 0x27 else { continue }
        let state = try await file.accept(frame.payload)
        try Task.checkCancellation()
        progress(state.bytes, state.total)
        if state.bytes > lastBytes {
          lastBytes = state.bytes
          idleDeadline = .now.advanced(by: .seconds(30))
        }
        if state.complete {
          mediaRequest(DJIPanoramaData.ack(sequence: query, next: state.next, pending: []))
          log("Native component transfer completed; validating its actual file format.")
          return try await file.finish(directory: directory)
        }
      }
      let state = await file.progress
      mediaRequest(DJIPanoramaData.ack(sequence: query, next: state.next, pending: state.pending))
      try await Task.sleep(for: .milliseconds(50))
    }
    throw ProbeFailure.message(
      "The native panorama component transfer timed out. RAW source access remains unconfirmed.")
  }

  func stop() {
    if let activeTransfer {
      mediaRequest(
        activeFileTransfer
          ? DJIPanoramaData.close(sequence: activeTransfer)
          : DJIMedia.transfer(sequence: activeTransfer, release: true))
    }
    heartbeat?.cancel()
    heartbeat = nil
    connection?.cancel()
    connection = nil
    generation = UUID()
    ready = false
    frames = []
    stream = DJIStream()
    handshakeReceived = false
    activeTransfer = nil
    activeFileTransfer = false
    packetCounts = [:]
    controlCounts = [:]
    modernRegistrationSeen = false
    modernRegistrationAnswered = false
    localDeviceID = []
    peerDeviceID = nil
    identityReportID = nil
    identityReportAccepted = false
  }

  private func receive(_ connection: NWConnection, token: UUID) {
    connection.receiveMessage { [weak self] data, _, _, error in
      Task { @MainActor in
        guard let self, self.generation == token else { return }
        if let error {
          self.error = error
          return
        }
        if let data { self.accept([UInt8](data)) }
        self.receive(connection, token: token)
      }
    }
  }

  private func accept(_ packet: [UInt8]) {
    guard packet.count >= 8, packet.u16(0) & 0x8000 != 0,
      Int(packet.u16(0) & 0x3fff) == packet.count,
      packet.prefix(7).reduce(UInt8(0), ^) == packet[7], packet.u16(2) == session
    else { return }
    let type = packet[6]
    packetCounts[type, default: 0] += 1
    if type == 0 {
      handshakeReceived = true
      return
    }
    if type == 1, packet.count == 34 {
      videoCursor = packet.u16(10)
      downloadCursor = packet.u16(18)
    }
    let incoming =
      type == 3 && packet.count > 20
      ? stream.append(Array(packet.dropFirst(20))) : DJIFrame.scan(Array(packet.dropFirst(8)))
    for frame in incoming {
      if frame.set == 0x51 && frame.command != 1 {
        controlCounts[frame.command, default: 0] += 1
        if controlCounts[frame.command, default: 0] <= 3 {
          log(
            String(
              format: "UDP RX 51/%02x flags=%02x (%d bytes; identity omitted)", frame.command,
              frame.flags, frame.payload.count))
        }
        if frame.command == 0x17 { modernRegistrationSeen = true }
        if let peerID = DJIWLM.peerDeviceID(from: frame) {
          if peerDeviceID != peerID {
            log(
              "Received WLM peer beacon profile \(frame.payload[0]); peer identity retained only in memory."
            )
          }
          peerDeviceID = peerID
        }
        if let peerDeviceID,
          let reply = DJIWLM.registrationReply(
            to: frame, localID: localDeviceID, peerID: peerDeviceID)
        {
          sendTunnel(reply)
          modernRegistrationAnswered = true
        }
        if let peerDeviceID,
          let reply = DJIWLM.capabilityReply(
            to: frame, localID: localDeviceID, peerID: peerDeviceID)
        {
          sendTunnel(reply)
        }
      } else if DJIMedia.isListResponse(frame) && activeTransfer != nil {
        frames.append(frame)
      } else if frame.set == 7, frame.command == 0x93, frame.sequence == identityReportID,
        frame.flags & 0x80 != 0
      {
        if frame.payload == [0] {
          if !identityReportAccepted {
            log("Drone accepted the local identity/port report (07/93).")
          }
          identityReportAccepted = true
        } else {
          error = ProbeFailure.message(
            "The drone rejected or could not decode the identity/port report (07/93).")
        }
      }
    }
    if frames.count > 4096 {
      error = ProbeFailure.message("Media response exceeded the probe's bounded receive queue.")
    }
  }

  private func reportIdentity() async throws {
    let payload = try DJIWLM.identityReport(identity: identity, remotePort: remotePort.rawValue)
    let id = dumlSequence &+ 1
    identityReportID = id
    log("Reporting the local WLM identity and drone UDP port (07/93; identity omitted).")
    for _ in 0..<3 {
      command(set: 7, id: 0x93, payload: payload, receiver: 7, frameID: id)
      let deadline = ContinuousClock.now.advanced(by: .milliseconds(800))
      while !identityReportAccepted && !modernRegistrationAnswered && ContinuousClock.now < deadline
      {
        if let error { throw error }
        try await Task.sleep(for: .milliseconds(50))
      }
      if identityReportAccepted || modernRegistrationAnswered { return }
    }
    throw ProbeFailure.message(
      "The drone did not acknowledge the identity/port report (07/93). Export diagnostics.")
  }

  @discardableResult
  private func mediaRequest(_ payload: [UInt8]) -> UInt16 {
    dumlSequence &+= 1
    let requestSequence = dumlSequence
    sendTunnel(
      DJIFrame(receiver: 1, sequence: requestSequence, set: 0, command: 0x26, payload: payload))
    return requestSequence
  }

  private func send(type: UInt8, payload: [UInt8], zeroSequence: Bool = false) {
    guard let connection else { return }
    let header =
      [UInt8].le16(0x8000 | UInt16(payload.count + 8)) + .le16(session)
      + .le16(zeroSequence ? 0 : sequence) + [type]
    let bytes = header + [header.reduce(UInt8(0), ^)] + payload
    if !zeroSequence { sequence &+= 8 }
    let token = generation
    connection.send(
      content: Data(bytes),
      completion: .contentProcessed { [weak self] error in
        if let error { Task { @MainActor in if self?.generation == token { self?.error = error } } }
      })
  }

  private func ack() {
    let payload: [UInt8] =
      [videoCursor, downloadCursor, base].flatMap { cursor -> [UInt8] in
        [UInt8].le16(cursor) + .le16(cursor) + [0, 0, 0, 0]
      } + [0, 0]
    send(type: 4, payload: payload, zeroSequence: true)
  }

  private func command(
    set: UInt8, id: UInt8, payload: [UInt8], receiver: UInt8 = 1, sender: UInt8 = 2,
    flags: UInt8 = 0x40, frameID: UInt16? = nil
  ) {
    counter &+= 1
    dumlSequence &+= 1
    let routing = [UInt8].le16(sequence &- 8) + .le16(sequence) + [0, 0, 0, 0, counter, 1, 0x60, 0]
    let frame = DJIFrame(
      sender: sender, receiver: receiver, sequence: frameID ?? dumlSequence, flags: flags, set: set,
      command: id, payload: payload)
    send(type: 5, payload: routing + frame.bytes)
  }

  private func sendTunnel(_ inner: DJIFrame) {
    tunnelSequence &+= 1
    do {
      let outer = try DJIWLM.envelope(inner, identity: identity, sequence: tunnelSequence)
      command(
        set: outer.set, id: outer.command, payload: outer.payload, receiver: outer.receiver,
        sender: outer.sender, flags: outer.flags, frameID: outer.sequence)
    } catch { self.error = error }
  }

  private func sendIdentity() {
    guard !identity.isEmpty else { return }
    identityCounter &+= 1
    let elapsed = UInt64((ProcessInfo.processInfo.systemUptime - startedAt) * 1000)
    do {
      let payload = try DJIWLM.identityBeacon(
        identity: identity, counter: identityCounter,
        uptimeMilliseconds: UInt32(truncatingIfNeeded: elapsed), session: beaconSession)
      sendTunnel(
        DJIFrame(
          sender: 0xee, receiver: 0xe9, sequence: 0x7c, flags: 0, set: 0x51, command: 0x13,
          payload: payload))
    } catch { self.error = error }
  }

  private func wait(seconds: Int, until predicate: () -> Bool) async throws {
    let deadline = ContinuousClock.now.advanced(by: .seconds(seconds))
    while !predicate() {
      try Task.checkCancellation()
      if let error { throw error }
      guard ContinuousClock.now < deadline else {
        let census = controlCounts.sorted { $0.key < $1.key }.map {
          String(format: "51/%02x=%d", $0.key, $0.value)
        }.joined(separator: ", ")
        log("WLM command census: \(census.isEmpty ? "none" : census)")
        if modernRegistrationSeen {
          throw ProbeFailure.message(
            "The drone sent WLM registration (51/17), but it did not complete the expected session exchange. Only requests matching this app and the beaconed aircraft are acknowledged. Export this diagnostic report (#5877)."
          )
        }
        throw ProbeFailure.message(
          "No expected media-session response. Export diagnostics; Mavic 4 Pro handshake compatibility is unverified."
        )
      }
      try await Task.sleep(for: .milliseconds(80))
    }
  }
}
