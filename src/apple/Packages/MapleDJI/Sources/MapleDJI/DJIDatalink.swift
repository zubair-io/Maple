import Foundation
import Network

/// The drone's media session over UDP, used only to list its photos (#5877).
@MainActor
final class DJIDatalink: DJIPhotoList {
  private func log(_ text: String) {
    djiLog.info("\(text, privacy: .public)")
    trace.note(text)
  }
  private var trace = DJITrace()
  private var connection: NWConnection?
  private var ready = false
  /// The drone has let this session in, which a socket alone does not mean.
  private(set) var isOpen = false
  private let remotePort: NWEndpoint.Port = 9003
  private var error: Error?
  private var generation = UUID()
  private var session: UInt16 = 0
  private var base: UInt16 = 0
  private var beaconSession: UInt16 = 1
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
  private var controlCounts: [UInt8: Int] = [:]
  private var modernRegistrationSeen = false
  private var modernRegistrationAnswered = false
  private var localDeviceID: [UInt8] = []
  private var peerDeviceID: [UInt8]?
  private var peerModes: DJILinkModes?
  private var linkSwitch: DJILinkSwitch?
  private var lastHeard: ContinuousClock.Instant?

  var summary: String {
    let heard = lastHeard.map { "\(Int((ContinuousClock.now - $0) / .seconds(1))) s ago" }
    return "drone last heard \(heard ?? "never"), \(peerModes?.summary ?? "links unknown")"
  }

  private var identityReportID: UInt16?
  private var identityReportAccepted = false

  func open(identity: String) async throws {
    stop()
    let token = generation
    do { try await begin(identity: identity) } catch {
      if generation == token {
        log("The session did not open: \(error.localizedDescription)")
        stop()
      }
      throw error
    }
  }

  /// A drone that lost track of a session is not asked to go on with it.
  private func renumber() {
    session = UInt16.random(in: 0x1000..<0xfffe)
    base = UInt16.random(in: 0x1000..<0xf000) & 0xfff8
    beaconSession = UInt16.random(in: 1...UInt16.max)
    sequence = 0
    dumlSequence = 0xa000
    counter = 0
    tunnelSequence = 0
    identityCounter = 0
  }

  private func begin(identity: String) async throws {
    renumber()
    trace.beginSession()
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
        case .failed(let error): self.fail(error)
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
      throw DJIFailure.noAnswer
    }
    log("The drone answered the handshake.")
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
    try await wait(seconds: 6) { self.modernRegistrationAnswered || self.answersByRadio }
    if answersByRadio {
      try await moveFilesToWiFi()
    } else {
      log("The drone sends its files over Wi-Fi: \(peerModes?.summary ?? "unknown").")
      try await Task.sleep(for: .milliseconds(200))
    }
    guard generation == token else { throw CancellationError() }
    isOpen = true
  }

  /// A drone on its radio may never answer the identity report, so nothing is
  /// gained by waiting for that before it is moved.
  private var answersByRadio: Bool { peerModes.map { !$0.filesUseWiFi } ?? false }

  /// A drone that registered this phone but does not say it moved is asked for
  /// its list all the same, as only the list tells whether it can answer.
  private func moveFilesToWiFi() async throws {
    try await pause(.milliseconds(300)) { !self.modernRegistrationAnswered }
    let wasRegistered = modernRegistrationAnswered
    try await askForWiFi()
    if linkSwitch?.step != .done, !wasRegistered {
      try await pause(.seconds(3)) { !self.modernRegistrationAnswered }
      if modernRegistrationAnswered { try await askForWiFi() }
    }
    guard modernRegistrationAnswered || linkSwitch?.step == .done else {
      throw DJIFailure.message(Self.unanswered)
    }
  }

  private func askForWiFi() async throws {
    guard let peerDeviceID, let modes = peerModes else { return }
    log("Asking the drone to send its files over Wi-Fi: \(modes.summary).")
    linkSwitch = DJILinkSwitch(
      localID: localDeviceID, peerID: peerDeviceID, modes: modes, sequence: dumlSequence &+ 1)
    dumlSequence &+= 2
    while let turn = linkSwitch?.turn(), turn != .over {
      if case .send(let message) = turn { sendTunnel(message) }
      let step = linkSwitch?.step
      if step == .ask, !modernRegistrationAnswered { try sendIdentityReport() }
      try await pause(.seconds(1)) { self.linkSwitch?.step == step }
    }
    if linkSwitch?.step == .done {
      try await pause(.seconds(2)) { self.answersByRadio || !self.modernRegistrationAnswered }
    }
    log(
      "The change to Wi-Fi: \(linkSwitch.map { "\($0.step)" } ?? "none"), now \(peerModes?.summary ?? "unknown")."
    )
  }

  private func pause(_ limit: Duration, while condition: () -> Bool) async throws {
    let deadline = ContinuousClock.now.advanced(by: limit)
    while condition(), ContinuousClock.now < deadline {
      if let error { throw error }
      try await Task.sleep(for: .milliseconds(50))
    }
  }

  private func catalogue(cursor: UInt32, mode: DJIListMode) async throws -> DJICatalogue {
    guard isOpen, connection != nil else {
      throw DJIFailure.message("Connect the media session first.")
    }
    querySequence &+= 1
    let query = querySequence
    activeTransfer = query
    trace.beginPage()
    defer {
      mediaRequest(DJIMedia.transfer(sequence: query, release: true))
      // A cancelled query can end after the next one has begun.
      if activeTransfer == query { activeTransfer = nil }
    }
    frames = []
    stream = DJIStream()
    let request = DJIMedia.listQuery(sequence: query, cursor: cursor, mode: mode)
    let requestSequence = mediaRequest(request)
    log("Asked for a page of the list: " + request.map { String(format: "%02x", $0) }.joined())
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
          throw DJIFailure.message(
            String(format: "The drone refused to list its photos (code %02X).", code))
        }
        guard frame.command == 0x27 else { continue }
        if frame.payload.count >= 10, frame.payload[0] == 0x4a, frame.payload[1] == 4,
          frame.payload.u16(4) == query
        {
          throw DJIFailure.message(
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
        log("The page did not end: \(manifest.summary)")
        throw DJIFailure.message(
          "No complete media list arrived before the request timed out. Try again."
        )
      }
      try await Task.sleep(for: .milliseconds(50))
    }
    let catalogue = try manifest.catalogue()
    log("Read a page of \(catalogue.recordCount) records, \(catalogue.unreadCount) unread.")
    return catalogue
  }

  func files(storage: Int, mode: DJIListMode, identity: String) async throws -> DJIPhotoListing {
    log("Reading the list of storage \(storage), mode \(mode.rawValue).")
    let listing = try await DJIPhotoListing.read(storage: storage, mode: mode) { cursor, attempt in
      if attempt > 1 || !self.isOpen || self.error != nil {
        try await self.open(identity: identity)
      }
      do { return try await self.catalogue(cursor: cursor, mode: mode) } catch {
        self.log("Try \(attempt) of a page failed: \(error.localizedDescription)")
        throw error
      }
    } facts: {
      self.trace.facts
    }
    if let problem = listing.problem {
      stop()
      djiLog.error("Photo list: \(problem.details, privacy: .public)")
    }
    return listing
  }

  func stop() {
    if let activeTransfer {
      mediaRequest(DJIMedia.transfer(sequence: activeTransfer, release: true))
    }
    heartbeat?.cancel()
    heartbeat = nil
    connection?.cancel()
    connection = nil
    generation = UUID()
    ready = false
    isOpen = false
    frames = []
    stream = DJIStream()
    videoCursor = 0
    downloadCursor = 0
    handshakeReceived = false
    activeTransfer = nil
    controlCounts = [:]
    modernRegistrationSeen = false
    modernRegistrationAnswered = false
    localDeviceID = []
    peerDeviceID = nil
    peerModes = nil
    linkSwitch = nil
    lastHeard = nil
    identityReportID = nil
    identityReportAccepted = false
  }

  private func fail(_ error: NWError) {
    self.error = DJIFailure.message(error.localizedDescription)
  }

  private func receive(_ connection: NWConnection, token: UUID) {
    connection.receiveMessage { [weak self] data, _, _, error in
      Task { @MainActor in
        guard let self, self.generation == token else { return }
        if let error {
          self.fail(error)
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
    trace.receive(packet: packet)
    lastHeard = .now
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
      trace.receive(frame: frame)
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
          let modes = DJILinkModes(beacon: frame)
          if let modes, modes != peerModes { log("The drone's beacon: \(modes.summary).") }
          peerModes = modes
        }
        for answer in linkSwitch?.accept(frame) ?? [] { sendTunnel(answer) }
        if let peerDeviceID,
          let reply = DJIWLM.registrationReply(
            to: frame, localID: localDeviceID, peerID: peerDeviceID)
        {
          sendTunnel(reply)
          if !modernRegistrationAnswered { log("Answered the drone's registration (51/17).") }
          modernRegistrationAnswered = true
        }
        if let peerDeviceID,
          let reply = DJIWLM.capabilityReply(
            to: frame, localID: localDeviceID, peerID: peerDeviceID)
        {
          sendTunnel(reply)
        }
      } else if DJIMedia.isListResponse(frame) && activeTransfer != nil {
        trace.receive(message: frame)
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
          error = DJIFailure.message(
            "The drone rejected or could not decode the identity/port report (07/93).")
        }
      }
    }
    if frames.count > 4096 {
      error = DJIFailure.message("The drone sent more than Maple can take in at once.")
    }
  }

  private static let unanswered = "The drone did not answer Maple. Close DJI Fly and try again."

  private func sendIdentityReport() throws {
    let payload = try DJIWLM.identityReport(identity: identity, remotePort: remotePort.rawValue)
    let id = identityReportID ?? dumlSequence &+ 1
    identityReportID = id
    command(set: 7, id: 0x93, payload: payload, receiver: 7, frameID: id)
  }

  private func reportIdentity() async throws {
    log("Reporting the local WLM identity and drone UDP port (07/93; identity omitted).")
    for _ in 0..<3 {
      try sendIdentityReport()
      func isWaiting() -> Bool {
        !identityReportAccepted && !modernRegistrationAnswered && !answersByRadio
      }
      try await pause(.milliseconds(800), while: isWaiting)
      if !isWaiting() { return }
    }
    throw DJIFailure.message(Self.unanswered)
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
        if let error { Task { @MainActor in if self?.generation == token { self?.fail(error) } } }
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
          throw DJIFailure.message(
            "The drone started to open its photo list, then stopped. Close DJI Fly and try again."
          )
        }
        throw DJIFailure.message(
          "The drone did not open its photo list. Close DJI Fly and try again."
        )
      }
      try await Task.sleep(for: .milliseconds(80))
    }
  }
}
