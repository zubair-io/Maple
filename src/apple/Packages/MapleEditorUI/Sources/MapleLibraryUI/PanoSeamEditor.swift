import MapleLibrary
import MapleUI
import SwiftUI

struct PanoSeamEditor: View {
  let session: PanoMergeSession

  @Environment(\.dismiss) private var dismiss
  @State var frame = "0"
  @State var kind = "include"
  @State private var x = "0"
  @State private var y = "0"
  @State private var width = "1"
  @State private var height = "1"
  @State private var error: String?
  @GestureState var drag: SeamDrag?
  @State var zoom = PanoPreviewZoom()
  // The zoom a pinch began from, and whether a second finger joined the
  // drag in progress (its rectangle is then dropped, not added).
  @State var pinchStart: PinchStart?
  @State var multiTouchDrag = false

  struct PinchStart {
    let zoom: PanoPreviewZoom
    let centroid: CGPoint
    let magnification: CGFloat
    let touchCount: Int
  }

  struct SeamDrag {
    let start: CGPoint
    var end: CGPoint
    let frame: Int
    let kind: SeamConstraintsRequest.Kind
  }

  var canvas: SeamConstraintsRequest.Canvas {
    session.options.seamConstraints?.canvas
      ?? .init(
        width: session.lastPreview?.image.width ?? 0,
        height: session.lastPreview?.image.height ?? 0)
  }

  var regions: [SeamConstraintsRequest.Region] {
    session.options.seamConstraints?.regions ?? []
  }

  var body: some View {
    NavigationStack {
      ScrollView {
        VStack(alignment: .leading, spacing: MuiTokens.spacingMd) {
          if let preview = session.lastPreview {
            previewCanvas(preview)
          }
          Text(
            "Choose a source frame, then drag a rectangle or enter coordinates below. Include uses that frame; Exclude avoids it."
          )
          .font(.subheadline)
          Text(
            "Reference canvas: \(canvas.width) × \(canvas.height) pixels, before Auto Crop. Geometry changes clear regions."
          )
          .font(.caption)
          .foregroundStyle(MuiTokens.textMuted)
          .accessibilityIdentifier("pano-seam-reference")
          Text(
            "Regions use graph-cut seams. Auto projection may refuse tile mosaics; choose Rotation in that case. Create Panorama uses these regions after you close this editor."
          )
          .font(.caption)
          .foregroundStyle(MuiTokens.textMuted)
          if let reason = session.seamAuthoringDisabledReason {
            Text(reason)
              .font(.subheadline)
              .foregroundStyle(MuiTokens.warn)
              .accessibilityIdentifier("pano-seam-disabled-reason")
          }
          selectors
          numericFields
          if let error {
            errorMessage(error)
          }
          actions
          previewStatus
          regionList
        }
        .padding(MuiTokens.spacingMd)
      }
      .accessibilityIdentifier("pano-seam-scroll")
      #if os(iOS)
        .scrollDismissesKeyboard(.interactively)
      #endif
      .foregroundStyle(MuiTokens.textMain)
      .background(MuiTokens.surface)
      .navigationTitle("Seam Regions")
      #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
      #endif
      .toolbar {
        ToolbarItem(placement: .confirmationAction) {
          Button("Done") { dismiss() }
            .accessibilityLabel("Close seam region editor")
            .accessibilityIdentifier("pano-seam-done")
        }
      }
    }
    .frame(minWidth: 300, idealWidth: 560, idealHeight: 700)
    .onChange(of: session.seamFrames.map(\.id)) { _, _ in
      frame = "0"
      error = nil
    }
  }

  private var selectors: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      Text("Source frame").font(.subheadline)
      MuiSelect(
        value: $frame,
        options: session.seamFrames.enumerated().map { index, asset in
          .init(
            value: String(index),
            label:
              "\(index + 1): \(asset.displayName)"
          )
        },
        accessibilityLabel: "Seam source frame",
        disabled: !session.seamAuthoringAvailable
      )
      .accessibilityIdentifier("pano-seam-frame")
      Text("Region mode").font(.subheadline)
      MuiSelect(
        value: $kind,
        options: [
          .init(value: "include", label: "Include — use this frame"),
          .init(value: "exclude", label: "Exclude — avoid this frame"),
        ],
        accessibilityLabel: "Seam region mode",
        disabled: !session.seamAuthoringAvailable
      )
      .accessibilityIdentifier("pano-seam-kind")
    }
  }

  private var numericFields: some View {
    LazyVGrid(
      columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: MuiTokens.spacingSm
    ) {
      numericField("X", value: $x)
      numericField("Y", value: $y)
      numericField("Width", value: $width)
      numericField("Height", value: $height)
    }
  }

  private func numericField(_ label: String, value: Binding<String>) -> some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingXs) {
      Text(label).font(.subheadline)
      MuiInput(
        value: value, accessibilityLabel: "Seam region \(label)",
        placeholder: "Seam region \(label)",
        disabled: !session.seamAuthoringAvailable, onCommit: addNumeric,
        monospaced: true, keyboard: .numberPad
      )
      .accessibilityIdentifier("pano-seam-\(label.lowercased())")
    }
  }

  private var actions: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      ViewThatFits(in: .horizontal) {
        HStack(spacing: MuiTokens.spacingSm) {
          addButton
          clearButton
        }
        VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
          addButton
          clearButton
        }
      }
      MuiButton(
        label: "Preview Regions", variant: .primary,
        disabled: !session.seamAuthoringAvailable
      ) {
        error = nil
        session.previewSeamConstraints()
      }
      .accessibilityLabel("Preview panorama with seam regions")
      .accessibilityIdentifier("pano-seam-preview")
    }
  }

  private var addButton: some View {
    MuiButton(label: "Add Region", disabled: !session.seamAuthoringAvailable, action: addNumeric)
      .accessibilityLabel("Add seam region from numeric coordinates")
      .accessibilityIdentifier("pano-seam-add")
  }

  private var clearButton: some View {
    MuiButton(
      label: "Clear Regions", variant: .ghost,
      disabled: session.isRunning || session.isPreviewing || regions.isEmpty
    ) {
      session.setSeamConstraints(nil)
      error = nil
    }
    .accessibilityLabel("Clear all seam regions")
    .accessibilityIdentifier("pano-seam-clear")
  }

  @ViewBuilder
  private var previewStatus: some View {
    switch session.previewState {
    case .scheduled, .running:
      ProgressView("Building constrained panorama preview…")
        .accessibilityLabel("Building constrained panorama preview")
    case .failed(let failure):
      errorMessage(failure.message)
    case .idle, .ready:
      EmptyView()
    }
  }

  private func errorMessage(_ message: String) -> some View {
    Text(message)
      .font(.subheadline)
      .foregroundStyle(MuiTokens.errorText)
      .accessibilityLabel("Seam region error: \(message)")
      .accessibilityIdentifier("pano-seam-error")
      .onAppear { AccessibilityNotification.Announcement(message).post() }
  }

  private var regionList: some View {
    VStack(alignment: .leading, spacing: MuiTokens.spacingSm) {
      Text("\(regions.count) seam regions")
        .font(.subheadline)
        .accessibilityIdentifier("pano-seam-count")
      ForEach(Array(regions.enumerated()), id: \.offset) { index, region in
        HStack(alignment: .top) {
          Text(
            "\(index + 1). \(region.kind == .include ? "Include" : "Exclude") frame \(region.frame + 1): X \(region.rect.x), Y \(region.rect.y), width \(region.rect.width), height \(region.rect.height)"
          )
          .font(.caption)
          .frame(maxWidth: .infinity, alignment: .leading)
          MuiButton(
            label: "Remove", variant: .ghost,
            disabled: session.isRunning || session.isPreviewing
          ) {
            var remaining = regions
            remaining.remove(at: index)
            session.setSeamConstraints(
              remaining.isEmpty ? nil : .init(canvas: canvas, regions: remaining))
            error = nil
          }
          .accessibilityLabel("Remove seam region \(index + 1)")
          .accessibilityIdentifier("pano-seam-remove-\(index + 1)")
        }
      }
    }
  }

  private func addNumeric() {
    guard let x = Int(x.trimmingCharacters(in: .whitespacesAndNewlines)),
      let y = Int(y.trimmingCharacters(in: .whitespacesAndNewlines)),
      let width = Int(width.trimmingCharacters(in: .whitespacesAndNewlines)),
      let height = Int(height.trimmingCharacters(in: .whitespacesAndNewlines))
    else {
      error = "Enter X, Y, width and height as whole preview pixels."
      return
    }
    add(
      .init(x: x, y: y, width: width, height: height),
      frame: Int(frame) ?? -1, kind: kind == "include" ? .include : .exclude)
  }

  func add(
    _ rect: SeamConstraintsRequest.Rect, frame: Int, kind: SeamConstraintsRequest.Kind
  ) {
    guard session.seamAuthoringAvailable else { return }
    let request = SeamConstraintsRequest(
      canvas: canvas, regions: regions + [.init(frame: frame, kind: kind, rect: rect)])
    do {
      try request.validate(frameCount: session.seamFrames.count)
      session.setSeamConstraints(request)
      error = nil
    } catch {
      self.error = error.localizedDescription
    }
  }
}
