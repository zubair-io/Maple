import Foundation

public struct DJIDevice: Identifiable, Equatable, Sendable {
  public let id: UUID
  public let name: String
  let strength: Int
}

public enum DJIBluetoothState: Equatable, Sendable {
  case starting, off, unauthorized, looking
}

struct DJICredentials: Equatable, Sendable {
  let ssid: String
  let password: String
}

/// Finds a drone over Bluetooth and asks it for its Wi-Fi.
@MainActor
protocol DJIPairing: AnyObject {
  var onDevices: ([DJIDevice]) -> Void { get set }
  var onState: (DJIBluetoothState) -> Void { get set }
  func scan()
  func stop()
  /// `onApproval` runs only when the drone wants its power button held, with
  /// the time it stops waiting.
  func connect(_ id: UUID, identity: String, onApproval: (Date) -> Void) async throws
    -> DJICredentials
}

@MainActor
protocol DJIWiFi: AnyObject {
  func join(_ credentials: DJICredentials) async throws
  /// Forgets the drone's network, which puts the reader's own back.
  func leave()
}

@MainActor
protocol DJIPhotoList: AnyObject {
  var isOpen: Bool { get }
  func open(identity: String) async throws
  func files(storage: Int, mode: DJIListMode, identity: String) async throws -> DJIPhotoListing
  func stop()
  /// How the connection stands, for a record of what went wrong.
  var summary: String { get }
}

/// What keeps an import going while the screen or the app would stop it.
@MainActor
protocol DJIWakefulness: AnyObject {
  /// `expired` runs when the system will wait no longer.
  func begin(expired: @escaping @MainActor () -> Void)
  func end()
}

/// Everything outside the package that a drone session touches, so tests and
/// the design audit can run one with no drone.
@MainActor
struct DJIEnvironment {
  let pairing: any DJIPairing
  let wifi: any DJIWiFi
  let list: any DJIPhotoList
  let http: any DJIHTTP
  let wakefulness: any DJIWakefulness
  /// The room left where this folder is, or nil when it can't be told.
  let freeBytes: @Sendable (URL) -> Int64?
  let ledgerFolder: URL
  /// Where a video waits until all of it is here.
  let partsFolder: URL
  let defaults: UserDefaults

  nonisolated static func freeBytes(at folder: URL) -> Int64? {
    var folder = folder
    folder.removeAllCachedResourceValues()
    let values = try? folder.resourceValues(forKeys: [
      .volumeAvailableCapacityForImportantUsageKey, .volumeAvailableCapacityKey,
    ])
    if let important = values?.volumeAvailableCapacityForImportantUsage, important > 0 {
      return important
    }
    return values?.volumeAvailableCapacity.map(Int64.init)
  }
}

#if os(iOS)
  import NetworkExtension
  import UIKit

  extension DJIEnvironment {
    static func live() -> DJIEnvironment {
      DJIEnvironment(
        pairing: DJIBluetooth(), wifi: DJIHotspot(), list: DJIDatalink(), http: DJIDroneHTTP(),
        wakefulness: DJIAwake(), freeBytes: { freeBytes(at: $0) },
        ledgerFolder: URL.applicationSupportDirectory.appending(path: "Drone Imports"),
        partsFolder: URL.cachesDirectory.appending(path: "Drone Imports"),
        defaults: .standard)
    }
  }

  @MainActor
  final class DJIHotspot: DJIWiFi {
    private var joined: String?

    func join(_ credentials: DJICredentials) async throws {
      let configuration = NEHotspotConfiguration(
        ssid: credentials.ssid, passphrase: credentials.password, isWEP: false)
      configuration.joinOnce = true
      joined = credentials.ssid
      let forget = {
        NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: credentials.ssid)
      }
      do {
        try await NEHotspotConfigurationManager.shared.apply(configuration)
        try Task.checkCancellation()
      } catch {
        let code = (error as NSError).code
        if (error as NSError).domain == NEHotspotConfigurationErrorDomain {
          if code == NEHotspotConfigurationError.alreadyAssociated.rawValue, !Task.isCancelled {
            return
          }
          forget()
          throw code == NEHotspotConfigurationError.userDenied.rawValue
            ? DJIFailure.wifiDeclined : DJIFailure.message("Could not join the drone's Wi-Fi.")
        }
        forget()
        throw error
      }
    }

    deinit {
      if let joined {
        NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: joined)
      }
    }

    func leave() {
      guard let joined else { return }
      NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: joined)
      self.joined = nil
    }
  }

  @MainActor
  final class DJIAwake: DJIWakefulness {
    private var task = UIBackgroundTaskIdentifier.invalid

    func begin(expired: @escaping @MainActor () -> Void) {
      end()
      UIApplication.shared.isIdleTimerDisabled = true
      task = UIApplication.shared.beginBackgroundTask(withName: "Drone import") { [weak self] in
        MainActor.assumeIsolated {
          expired()
          self?.end()
        }
      }
    }

    func end() {
      UIApplication.shared.isIdleTimerDisabled = false
      guard task != .invalid else { return }
      UIApplication.shared.endBackgroundTask(task)
      task = .invalid
    }
  }
#endif
