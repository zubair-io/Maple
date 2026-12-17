import CoreBluetooth
import Foundation

public struct DJIDevice: Identifiable {
  public let id: UUID
  public let name: String
  public let rssi: Int
  public let model: UInt16?
  public let productType: UInt16?
}

struct DJICredentials {
  let ssid: String
  let password: String
}

@MainActor
final class DJIBluetooth: NSObject, @preconcurrency CBCentralManagerDelegate,
  @preconcurrency CBPeripheralDelegate
{
  var onDevices: ([DJIDevice]) -> Void = { _ in }
  var log: (String) -> Void = { _ in }
  var onState: (String) -> Void = { _ in }
  private var central: CBCentralManager!
  private var peripherals: [UUID: CBPeripheral] = [:]
  private var devices: [UUID: DJIDevice] = [:]
  private var selected: CBPeripheral?
  private var write: CBCharacteristic?
  private var arm: CBCharacteristic?
  private var notifying: Set<CBUUID> = []
  private var armed = false
  private var sequence: UInt16 = 0x8000
  private var frames: [DJIFrame] = []
  private var stream = DJIStream()
  private var connectionError: Error?
  private var encrypted = false
  private var scanRequested = false

  func scan() {
    scanRequested = true
    if central == nil {
      central = CBCentralManager(delegate: self, queue: .main)
    } else {
      startScanIfReady()
    }
  }

  func stop() {
    scanRequested = false
    central?.stopScan()
    if let selected { central?.cancelPeripheralConnection(selected) }
    selected = nil
    write = nil
    arm = nil
    frames = []
    stream = DJIStream()
    notifying = []
    armed = false
  }

  func connect(_ id: UUID, identity: String) async throws -> DJICredentials {
    guard let peripheral = peripherals[id] else {
      throw ProbeFailure.message("Scan for the drone again.")
    }
    stop()
    var completed = false
    defer { if !completed { stop() } }
    selected = peripheral
    peripheral.delegate = self
    connectionError = nil
    encrypted = false
    central.connect(peripheral)
    log("BLE connecting; awaiting FFF0 services.")
    try await wait(seconds: 15) { self.armed }
    try await Task.sleep(for: .milliseconds(250))
    let payload = try DJIFrame.pack(identity) + DJIFrame.pack("DJI FLY")
    let pairing = try await request(command: 0x45, payload: payload)
    guard pairing.payload.count >= 2, pairing.payload[0] == 0 else {
      throw ProbeFailure.message(
        "The drone rejected pairing. Export diagnostics for this firmware.")
    }
    switch pairing.payload[1] {
    case 1: log("BLE identity already approved.")
    case 2:
      onState(
        "Confirm on the drone: press and hold its power button for about 2 seconds to approve this device."
      )
      log("BLE awaiting physical approval (60-second limit).")
      let approval = try await receive(set: 7, command: 0x46, seconds: 60)
      // #5877: APK acknowledges the transport notification even when its result
      // does not confirm permission. ACKing a packet does not grant approval.
      try await send(approval.pairingAcknowledgement())
      try approval.validatePairingApproval()
    default: throw ProbeFailure.message("Unsupported pairing status \(pairing.payload[1]).")
    }
    onState("Reading the drone's Wi-Fi configuration…")
    let ssid = try DJIFrame.credential(try await request(command: 7).payload)
    try await Task.sleep(for: .milliseconds(200))
    let password = try DJIFrame.credential(try await request(command: 0x0e).payload)
    guard ssid.utf8.count <= 32, (8...63).contains(password.utf8.count) else {
      throw ProbeFailure.message("Unsupported Wi-Fi credentials; use manual Wi-Fi.")
    }
    log("BLE credentials received (values omitted). Requesting the drone's access point.")
    try await send(
      DJIFrame(
        sequence: nextSequence(), command: 0x47,
        payload: try DJIFrame.pack(ssid) + DJIFrame.pack(password)))
    completed = true
    return DJICredentials(ssid: ssid, password: password)
  }

  private func nextSequence() -> UInt16 {
    sequence &+= 1
    return sequence
  }

  private func request(command: UInt8, payload: [UInt8] = []) async throws -> DJIFrame {
    let id = nextSequence()
    try await send(DJIFrame(sequence: id, command: command, payload: payload))
    return try await receive(set: 7, command: command, sequence: id, seconds: 8)
  }

  private func receive(set: UInt8, command: UInt8, sequence: UInt16? = nil, seconds: Double)
    async throws -> DJIFrame
  {
    try await wait(seconds: seconds) {
      self.frames.contains {
        $0.set == set && $0.command == command && (sequence == nil || $0.sequence == sequence)
      }
    }
    let index = frames.firstIndex {
      $0.set == set && $0.command == command && (sequence == nil || $0.sequence == sequence)
    }!
    return frames.remove(at: index)
  }

  private func wait(seconds: Double, until predicate: () -> Bool) async throws {
    let deadline = ContinuousClock.now.advanced(by: .milliseconds(Int(seconds * 1000)))
    while !predicate() {
      try Task.checkCancellation()
      if encrypted {
        throw ProbeFailure.message(
          "This firmware requested encrypted BLE authentication (12/92). Use manual Wi-Fi; the encrypted exchange is not yet documented for Mavic 4 Pro (#5877)."
        )
      }
      if let connectionError { throw connectionError }
      guard ContinuousClock.now < deadline else {
        throw ProbeFailure.message(
          "Timed out waiting for the drone over Bluetooth. Try manual Wi-Fi or export diagnostics.")
      }
      try await Task.sleep(for: .milliseconds(80))
    }
  }

  private func send(_ frame: DJIFrame) async throws {
    guard let selected, let write else { throw ProbeFailure.message("Bluetooth disconnected.") }
    try await wait(seconds: 5) { selected.canSendWriteWithoutResponse }
    let data = Data(frame.bytes)
    guard data.count <= selected.maximumWriteValueLength(for: .withoutResponse) else {
      throw ProbeFailure.message("Bluetooth write capacity is too small for this pairing frame.")
    }
    selected.writeValue(data, for: write, type: .withoutResponse)
    log(
      String(
        format: "BLE TX %02x/%02x (%d bytes; payload omitted)", frame.set, frame.command,
        frame.payload.count))
  }

  private func startScanIfReady() {
    guard scanRequested else { return }
    guard central.state == .poweredOn else {
      onState(
        central.state == .unauthorized
          ? "Allow Bluetooth access in Settings." : "Turn on Bluetooth to find the drone.")
      return
    }
    onState("Looking for nearby DJI devices…")
    // Broad foreground scan also finds renamed devices and newer manufacturer formats.
    central.scanForPeripherals(withServices: nil)
  }

  func centralManagerDidUpdateState(_ central: CBCentralManager) { startScanIfReady() }
  func centralManager(
    _ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
    advertisementData: [String: Any], rssi rssiValue: NSNumber
  ) {
    let manufacturer = [UInt8](
      advertisementData[CBAdvertisementDataManufacturerDataKey] as? Data ?? Data())
    let services = advertisementData[CBAdvertisementDataServiceUUIDsKey] as? [CBUUID] ?? []
    guard
      (manufacturer.count >= 2 && manufacturer.u16(0) == 0x08aa)
        || services.contains(CBUUID(string: "FFF0"))
    else { return }
    let body = Array(manufacturer.dropFirst(2))
    let product = body.count >= 12 && body[5] & 4 != 0 ? body.u16(10) : nil
    let model = body.count >= 2 && body.u16(0) != 0 ? body.u16(0) : nil
    peripherals[peripheral.identifier] = peripheral
    devices[peripheral.identifier] = DJIDevice(
      id: peripheral.identifier,
      name: advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        ?? "DJI device",
      rssi: rssiValue.intValue, model: model, productType: product)
    onDevices(devices.values.sorted { $0.rssi > $1.rssi })
  }
  func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
    guard peripheral === selected else { return }
    peripheral.discoverServices([CBUUID(string: "FFF0")])
  }
  func centralManager(
    _ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?
  ) {
    guard peripheral === selected else { return }
    connectionError = error ?? ProbeFailure.message("Could not connect over Bluetooth.")
  }
  func centralManager(
    _ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?
  ) {
    guard peripheral === selected else { return }
    connectionError = error ?? ProbeFailure.message("The drone disconnected Bluetooth.")
  }
  func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
    guard peripheral === selected else { return }
    if let error {
      connectionError = error
      return
    }
    guard let service = peripheral.services?.first(where: { $0.uuid == CBUUID(string: "FFF0") })
    else {
      connectionError = ProbeFailure.message("DJI service FFF0 was not found.")
      return
    }
    peripheral.discoverCharacteristics(
      [CBUUID(string: "FFF4"), CBUUID(string: "FFF5")], for: service)
  }
  func peripheral(
    _ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?
  ) {
    guard peripheral === selected else { return }
    if let error {
      connectionError = error
      return
    }
    arm = service.characteristics?.first { $0.uuid == CBUUID(string: "FFF4") }
    write = service.characteristics?.first { $0.uuid == CBUUID(string: "FFF5") }
    guard let arm, let write, write.properties.contains(.writeWithoutResponse),
      arm.properties.contains(.write)
    else {
      connectionError = ProbeFailure.message("Unsupported DJI GATT characteristics.")
      return
    }
    for characteristic in [arm, write] { peripheral.setNotifyValue(true, for: characteristic) }
  }
  func peripheral(
    _ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic,
    error: Error?
  ) {
    guard peripheral === selected else { return }
    if let error {
      connectionError = error
      return
    }
    guard characteristic.isNotifying else { return }
    notifying.insert(characteristic.uuid)
    if notifying.count == 2, let arm {
      peripheral.writeValue(Data([1, 0]), for: arm, type: .withResponse)
    }
  }
  func peripheral(
    _ peripheral: CBPeripheral, didWriteValueFor characteristic: CBCharacteristic, error: Error?
  ) {
    guard peripheral === selected else { return }
    if let error { connectionError = error } else { armed = true }
  }
  func peripheral(
    _ peripheral: CBPeripheral, didUpdateValueFor characteristic: CBCharacteristic, error: Error?
  ) {
    guard peripheral === selected else { return }
    if let error {
      connectionError = error
      return
    }
    let incoming = stream.append([UInt8](characteristic.value ?? Data()))
    for frame in incoming {
      log(
        String(
          format: "BLE RX %02x/%02x (%d bytes; payload omitted)", frame.set, frame.command,
          frame.payload.count))
      if let status = frame.pairingStatusSummary { log(status) }
      if frame.set == 0x12 && frame.command == 0x92 { encrypted = true }
    }
    frames = Array((frames + incoming).suffix(128))
  }
}
