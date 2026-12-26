import MapleDJI
import MapleLibraryUI
import MapleTheme
import MapleUI
import SwiftUI

#if os(iOS)
  import UIKit
#endif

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
    if let problem = contents.photoProblem {
      DroneListProblem(text: listProblem(contents), problem: problem) { model.tryAgain() }
    }
    searching
    if contents.photoProblem == nil, let report = contents.listReport {
      DroneCopyDetails(text: report.text)
    }
  }

  /// Kept low, so that the photos already listed lead the screen.
  @ViewBuilder private var searching: some View {
    let scan = session.contents.scan
    if let listReading = model.listReading {
      DroneActions {
        DroneFact(text: Text(listReading)) { DroneWaitingDot() }
        stopReading
      }
    } else {
      VStack(alignment: .leading, spacing: TransitTokens.space[0]) {
        DroneActions {
          DroneFact(
            text: Text(model.panoramaSearch),
            detail: "\(scan.checked.formatted()) of \(scan.total.formatted())"
          ) { DroneWaitingDot() }
          stopReading
        }
        DroneProgressLine(
          fraction: Double(scan.checked) / Double(max(scan.total, 1)), label: model.panoramaSearch)
      }
      if scan.listed == nil {
        DroneDetail(
          text: "Maple checks each place a panorama can be. This takes a few minutes.")
      }
    }
  }

  private var stopReading: some View {
    DroneLink(title: "Stop", id: "drone-stop-reading") { session.stopReading() }
  }

  @ViewBuilder private var readingEnded: some View {
    let contents = session.contents
    let place = DroneImportModel.name(of: session.storage)
    if let failure = contents.failure {
      DroneProblem(text: failure)
      BrowsePill("Try again", id: "drone-read-again") { model.tryAgain() }
    } else if contents.isPaused {
      DroneDetail(
        text:
          model.listReading != nil
          ? "Maple stopped before the list was read to its end."
          : "\(model.panoramaSearch) stopped at \(contents.scan.checked.formatted()) of \(contents.scan.total.formatted())."
      )
      if contents.photoProblem == nil {
        DroneLink(title: "Go on", id: "drone-read-on") { model.tryAgain() }
      }
    } else if contents.photoProblem == nil, contents.items.isEmpty, contents.scan.isComplete {
      DroneMessage(
        title: "There are no photos or videos on \(place).",
        detail: "Look on another storage, or take some first.")
    }
    if contents.failure == nil, let problem = contents.photoProblem {
      DroneListProblem(text: listProblem(contents), problem: problem) { model.tryAgain() }
    } else if let report = contents.listReport, contents.items.allSatisfy(\.isPanorama) {
      DroneCopyDetails(text: report.text)
    }
    if session.isScanning { searching }
  }

  private func listProblem(_ contents: DJIDroneSession.Contents) -> String {
    if contents.lacksOnlyShoots { return "Interval and burst photos may not all be listed" }
    if !contents.photosUnavailable {
      return "Some of the drone’s photos or videos could not be listed"
    }
    return contents.items.isEmpty
      ? "The drone’s list of photos could not be read"
      : "The drone’s list of photos could not be read, so only panoramas show"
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
        ? "Nothing was copied." : "Stopped at \(DJICount.plural(count, "file")).",
      detail: model.stoppedDetail)
    DroneActions {
      BrowsePill(
        session.phase == .stopped(.unreachable) ? "Try again" : "Carry on", isFilled: true,
        id: "drone-carry-on"
      ) { model.carryOn() }
      if count == 0 {
        BrowsePill("Choose again", id: "drone-choose-again") { model.importMore() }
      } else {
        BrowsePill("Keep what I have", id: "drone-keep") { session.keepWhatIsHere() }
      }
    }
    if session.phase != .stopped(.byReader), let record = session.importRecord {
      DroneCopyDetails(text: record)
    }
  }

  @ViewBuilder private var done: some View {
    let copying = session.copying
    DroneMessage(
      title:
        "\(DJICount.plural(copying.copiedFiles, "file")) in \(model.destination.name).",
      detail:
        "\(DroneImportModel.size(copying.copiedBytes)) · every file checked against the drone · nothing was changed or removed on the drone."
    )
    if let left = model.leftLine { DroneDetail(text: left) }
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
      if model.leftLine != nil {
        BrowsePill("Carry on", id: "drone-carry-on") { model.carryOn() }
      }
      if let title = model.stitchTitle {
        BrowsePill(title, id: "drone-stitch") {
          model.hooks.onStitch?(session.result.panoramas, model.destination)
        }
      }
    }
    DroneLink(title: "Import more", id: "drone-import-more") { model.importMore() }
    if model.leftLine != nil {
      DroneLink(title: "Find another drone", id: "drone-find-another") { session.find() }
    }
    if !session.copying.skipped.isEmpty, let record = session.importRecord {
      DroneCopyDetails(text: record)
    }
  }
}

private struct DroneListProblem: View {
  let text: String
  let problem: DJIListReport
  let tryAgain: () -> Void

  var body: some View {
    DroneProblem(text: text)
    DroneActions {
      BrowsePill("Try again", id: "drone-list-again", action: tryAgain)
      DroneCopyDetails(text: problem.text)
    }
  }
}

private struct DroneCopyDetails: View {
  let text: String
  @State private var isCopied = false

  var body: some View {
    DroneLink(title: isCopied ? "Copied" : "Copy details", id: "drone-copy-details") {
      #if os(iOS)
        UIPasteboard.general.string = text
      #endif
      isCopied = true
    }
    .onChange(of: text) { isCopied = false }
  }
}
