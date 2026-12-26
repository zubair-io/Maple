import MapleDJI
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

/// The words over the grid: how the search goes, how the copy goes, and how
/// it ended.
struct DroneStatus: View {
  let model: DroneImportModel

  private var session: DJIDroneSession { model.session }

  var body: some View {
    VStack(alignment: .leading, spacing: TransitTokens.space[3]) {
      switch session.phase {
      case .browsing: if model.isReading { reading } else { readingEnded }
      case .lost(let reason): lost(reason)
      case .copying: copying
      case .stopped: stopped
      case .done: done
      case .finding, .pairing, .approving, .notApproved, .joining, .joinYourself: EmptyView()
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  @ViewBuilder private var reading: some View {
    let contents = session.contents
    DroneMessage(title: "Reading the drone.")
    VStack(alignment: .leading, spacing: TransitTokens.space[2]) {
      if contents.photosUnavailable {
        DroneProblem(text: "The drone’s list of photos could not be read")
      } else if contents.hasReadPhotos {
        DroneFact(
          text: Text("\(DJICount.plural(DJICount(contents.items).photos, "photo")) found")
        ) { DroneTick() }
      } else {
        DroneFact(text: Text("Reading the list of photos")) { DroneWaitingDot() }
      }
      if contents.hasReadPhotos || contents.photosUnavailable {
        DroneFact(
          text: Text("Looking for panoramas"),
          detail:
            "\(contents.scan.checked.formatted()) of \(contents.scan.total.formatted()) checked"
        ) { DroneWaitingDot() }
      }
    }
    DroneProgressLine(
      fraction: Double(contents.scan.checked) / Double(max(contents.scan.total, 1)),
      label: "Looking for panoramas")
    DroneDetail(
      text:
        "Panoramas take a few minutes: the drone has no list of them, so Maple checks each possible place. You can start choosing photos now."
    )
    DroneActions {
      BrowsePill("Stop", id: "drone-stop-reading") { session.stopReading() }
      DroneLink(title: "Skip to the result", id: "drone-skip-reading") { model.skipReading() }
    }
  }

  @ViewBuilder private var readingEnded: some View {
    let contents = session.contents
    let place = DroneImportModel.name(of: session.storage)
    if let failure = contents.failure {
      DroneProblem(text: failure)
      BrowsePill("Try again", id: "drone-read-again") { session.tryAgain() }
    } else if contents.isPaused {
      DroneDetail(
        text:
          "The search for panoramas stopped at \(contents.scan.checked.formatted()) of \(contents.scan.total.formatted()) places."
      )
      DroneLink(title: "Go on looking", id: "drone-read-on") { session.tryAgain() }
    } else if contents.items.isEmpty, contents.scan.isComplete {
      DroneMessage(
        title: "There are no photos on \(place).",
        detail: "Look on another storage, or take some first. Videos stay on the drone.")
    } else if contents.photosUnavailable {
      DroneProblem(text: "The drone’s list of photos could not be read, so only panoramas show")
    }
  }

  @ViewBuilder private func lost(_ reason: String) -> some View {
    DroneMessage(
      title: "The drone is out of reach.",
      detail: "\(reason) What you chose is still chosen.")
    BrowsePill("Connect again", isFilled: true, id: "drone-reconnect") { session.reconnect() }
  }

  @ViewBuilder private var copying: some View {
    let copying = session.copying
    DroneMessage(title: model.copiedLine)
    let line = Text(model.currentLine).font(
      MuiTokens.transitFont(TransitTokens.Typography.callout))
    let size = Text(" · \(DroneImportModel.size(copying.copiedBytes + copying.received))").font(
      MuiTokens.transitFont(TransitTokens.Typography.value))
    Text("\(line)\(size)")
      .foregroundStyle(MuiTokens.textMuted)
      .fixedSize(horizontal: false, vertical: true)
    DroneProgressLine(fraction: copying.fraction, label: "Copied")
    DroneDetail(
      text: "Keep Maple open and the drone switched on. Each file is checked before it counts.")
    BrowsePill("Stop", id: "drone-stop-import") { session.stopImport() }
  }

  @ViewBuilder private var stopped: some View {
    let count = session.copying.copiedFiles
    DroneMessage(
      title: count == 0
        ? "Nothing was copied." : "Stopped at \(DJICount.plural(count, "original")).",
      detail: model.stoppedDetail)
    DroneActions {
      BrowsePill("Carry on", isFilled: true, id: "drone-carry-on") { model.carryOn() }
      BrowsePill("Keep what I have", id: "drone-keep") { session.keepWhatIsHere() }
    }
  }

  @ViewBuilder private var done: some View {
    let copying = session.copying
    DroneMessage(
      title:
        "\(DJICount.plural(copying.copiedFiles, "original")) in \(model.destination.name).",
      detail:
        "\(DroneImportModel.size(copying.copiedBytes)) · every file checked against the drone · nothing was changed or removed on the drone."
    )
    if session.joinsForYou {
      DroneFact(text: Text("Back on your Wi-Fi")) {
        MuiIcon(name: "wifi", size: .sm, color: MuiTokens.successText)
      }
    } else {
      DroneFact(text: Text("Switch back to your own Wi-Fi in Settings")) {
        MuiIcon(name: "wifi_off", size: .sm, color: MuiTokens.textMain)
      }
    }
    DroneActions {
      BrowsePill("Show them", isFilled: true, id: "drone-show") {
        model.hooks.onShow(model.destination)
      }
      if let title = model.stitchTitle {
        BrowsePill(title, id: "drone-stitch") {
          model.hooks.onStitch?(session.result.panoramas, model.destination)
        }
      }
    }
    DroneLink(title: "Import more", id: "drone-import-more") { model.importMore() }
  }
}

private struct DroneTick: View {
  var body: some View { MuiIcon(name: "check", size: .sm, color: MuiTokens.successText) }
}
