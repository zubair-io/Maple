// PreviewView.swift — fast static-image Preview surface (Fast Preview epic,
// design doc 2026-07-06-fast-preview-and-phone-card-editor-design.md §1/§2/§4/§6).
//
// The lightweight surface inserted between the grid and the heavy editor. A
// grid tap lands HERE, not in the editor; the editor is reachable only via the
// Edit button. The whole point is speed:
//
//   • It decodes nothing to open or page. The photo is drawn through the
//     editor's shared canvas (`PreviewCanvasPager`, #5762), which shows a
//     cached JPEG fetched through the SAME `ThumbnailProvider` /
//     `ThumbnailLoader` path the grid + filmstrip already use — so opening a
//     photo paints in ~1 frame — then the display tier (spec §3 / slice A1):
//     `.maple/previews` for local assets, PHImageManager high-quality for
//     PhotoKit. The RAW renders only
//     once the photo is zoomed past that still's resolution.
//   • The canvas and Info use the asset's `EditSession`, whose init decodes
//     nothing; Edit hands the editor the canvas as shown (#5764).
//
// Layout (spec §4):
//   ┌──────────────────────────────────────────────┐
//   │  ‹  filename                Edit       Info    │  ← one floating header,
//   │                                              │    over the photo (#5435)
//   │  ┌──────┐                                     │
//   │  │ film │      FIT IMAGE (full-bleed)         │  ← body + Preview rail
//   │  │ rail │                                     │    (larger widths; list toggle)
//   │  └──────┘                                     │
//   └──────────────────────────────────────────────┘
// On compact displays the filmstrip is the horizontal `AssetFilmstrip` below
// the image. Info holds the editable rating and flag controls.
//
// Prev/next: horizontal swipe (touch) and ←/→ (desktop) move through the
// current folder's assets, wrapping. Pure selection logic lives in
// `PreviewView+VM.swift` and is unit-tested.

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI

#if os(iOS)
  import UIKit
#endif

// MARK: - PreviewView

public struct PreviewView: View {
  /// The asset currently shown. Drives the image, filmstrip highlight, and
  /// the Info session lookup.
  let asset: AssetRef
  /// Ordered assets in the current folder — the filmstrip contents and the
  /// prev/next navigation domain (spec §4 "wraps selection through
  /// `assetsInSelectedFolder()`").
  let assets: [AssetRef]
  /// Source the assets came from — forwarded to `ThumbnailProvider` /
  /// `AssetFilmstrip` so the sourceless thumb path (PhotoKit / SMB)
  /// resolves. `nil` for filesystem assets.
  let source: (any ImageSource)?
  /// The per-asset session cache (owned by `AppShell`). Preview reads an
  /// already-primed session for Info; it does NOT create renders. A
  /// binding (not a value) so a lazily-created session is written back.
  @Binding var sessions: [AssetRef.ID: EditSession]

  /// Back — pop Preview (iPhone) / return to Browse (Mac/iPad).
  let onDismiss: () -> Void
  /// iPhone: a pull-down committed. Carries where the photo's pixels are
  /// on screen right now (window space) so the hero can shrink it from
  /// there into its tile. `nil` (default) means plain `onDismiss`.
  var onPullDownCommitted: ((CGRect?) -> Void)? = nil
  /// iPhone: whether the chrome may show yet. The hero keeps it `false`
  /// while the photo is growing out of its tile and flips it once the
  /// open lands, so the header / filmstrip / bar fade in late, after the
  /// photo — as in Photos — instead of arriving with it.
  var chromeRevealed: Bool = true
  /// Enter the editor for the current asset (the ONLY editor entry point).
  let onEdit: (AssetRef) -> Void
  /// Move Preview to a sibling asset (filmstrip tap, swipe, arrow key). The
  /// parent updates its selection + navigation state and re-renders Preview
  /// with the new `asset`.
  let onSelectAsset: (AssetRef) -> Void

  public init(
    asset: AssetRef,
    assets: [AssetRef],
    source: (any ImageSource)?,
    sessions: Binding<[AssetRef.ID: EditSession]>,
    onDismiss: @escaping () -> Void,
    onPullDownCommitted: ((CGRect?) -> Void)? = nil,
    chromeRevealed: Bool = true,
    onEdit: @escaping (AssetRef) -> Void,
    onSelectAsset: @escaping (AssetRef) -> Void
  ) {
    self.asset = asset
    self.assets = assets
    self.source = source
    self._sessions = sessions
    self.onDismiss = onDismiss
    self.onPullDownCommitted = onPullDownCommitted
    self.chromeRevealed = chromeRevealed
    self.onEdit = onEdit
    self.onSelectAsset = onSelectAsset
  }

  /// Info presentation on every iPhone/Duo width and on compact iPad.
  /// A new Preview starts closed so the photo is never covered on entry.
  @State private var showInfo = false
  /// Roomy iPad/Mac inspector preference. An iPhone/Duo never reads or
  /// writes this value, even when its open display uses an inline pane.
  @AppStorage("cm.preview.infoOpen") private var infoPaneOpenPreference = true
  /// The session backing Info. Primed by a `.task` keyed on the pane's
  /// open state (which can default to open on a regular display) — never during
  /// `body`, so opening Preview to look at a photo costs nothing when the
  /// pane is closed.
  @State private var infoSession: EditSession?
  /// Kept above the adaptive rail so folding to compact and reopening does
  /// not reset its mode or either scroll position.
  /// Finger travel of the pull-down (iPhone) — the still follows it.
  @State private var plainPullTranslation: CGSize = .zero
  /// The photo area at rest, in window space (`photoAreaAtRestReporter`).
  @State private var photoArea: CGRect = .zero
  @State private var isPlainPullDismissing = false
  @State private var canvasOnScreen = PreviewCanvasOnScreen()
  /// Whether the user asked to play this Live Photo still's clip.
  @State private var playsMotionClip = false
  /// The open Duo can retain a compact size class. Use available width for
  /// Preview's rail/Info adaptation, not the size class or reference pixels.
  private func usesWideLayout(_ width: CGFloat) -> Bool {
    #if os(iOS)
      !CompactPhotoFrame.applies(toWidth: width)
    #else
      true
    #endif
  }

  private func isFullBleedAllowed(in geometry: GeometryProxy) -> Bool {
    FullBleedCanvas.isAllowed(
      idiom: MapleShellKind.currentIdiom, screen: FullBleedCanvas.screen(of: geometry))
  }

  private func usesInfoInspector(_ width: CGFloat) -> Bool {
    #if os(iOS)
      // An open portrait Duo has room for the rail OR an inspector beside
      // the photo, not both. Keep Info in a sheet until landscape width.
      width >= 900
    #else
      true
    #endif
  }

  private var isPhoneShell: Bool { MapleShellKind.current == .phoneTab }

  /// The Mac draws Airport 5.4's viewer: the photo across the window, Close
  /// at the top right and the bottom bar; Info opens with ⌘I.
  private var usesViewerBar: Bool {
    #if os(macOS)
      true
    #else
      false
    #endif
  }

  private var orderedIDs: [AssetRef.ID] { assets.map(\.id) }

  /// Chrome (header and strips) visibility: fades out over the
  /// first stretch of a pull-down so the photo is alone on the backdrop.
  private var chromeOpacity: Double {
    chromeRevealed
      ? PreviewViewVM.plainPullChromeOpacity(translationY: plainPullTranslation.height) : 0
  }

  public var body: some View {
    GeometryReader { geometry in
      previewContent(
        width: geometry.size.width,
        isWide: usesWideLayout(geometry.size.width),
        hasInspector: usesInfoInspector(geometry.size.width),
        isFullBleedAllowed: isFullBleedAllowed(in: geometry)
      )
      .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
    // The photo editor and preview keep the dark Pro palette in a light app.
    .environment(\.colorScheme, .dark)
  }

  private func previewContent(
    width: CGFloat, isWide: Bool, hasInspector: Bool, isFullBleedAllowed: Bool
  ) -> some View {
    ZStack {
      MapleTokens.bg
        .opacity(PreviewViewVM.plainPullBackdropOpacity(translationY: plainPullTranslation.height))
        .ignoresSafeArea()

      // Body: fit-to-screen still. Larger widths use Preview's vertical
      // navigation rail (thumbnail/list modes); compact widths use the
      // horizontal `AssetFilmstrip` at the bottom. A sibling tap remains
      // in Preview on both surfaces.
      //
      // The strips are OVERLAYS on the still, not stacked siblings, and
      // the still is inset by the compact strip's fixed height —
      // the same layout, but the chrome can fade independently of the
      // still during a pull-down.
      //
      // The prev/next swipe is scoped to the IMAGE area only — NOT
      // the whole container — so it doesn't compete with either
      // strip's own `ScrollView` (a container-wide DragGesture
      // would swallow the strip's drags and make it un-scrollable).
      // Copilot review #1810. The rail is a ZStack sibling sized to
      // its own glass panel: the `.frame(maxWidth:maxHeight:)`
      // wrapper carries no background or content shape, so hits
      // outside the panel fall straight through to the image body's
      // swipe / pager.
      ZStack {
        imageBody
          .copyPhotoContextMenu(asset, identifier: "preview-copy")
          .overlay {
            if playsMotionClip {
              MotionClipPlayerView {
                await PreviewMotionClip.clipURL(for: asset, source: source)
              } onFinished: {
                playsMotionClip = false
              }
              .id(asset.id)
              .background(MapleTokens.bg)
            }
          }
          .background(photoAreaReporter)
          .padding(.horizontal, Self.photoAreaInset(isWide: isWide))
          // Wider layouts draw the photo edge to edge, beneath the status
          // bar, header and rail, so fit is the whole screen (#5710).
          .ignoresSafeArea(edges: isWide && isFullBleedAllowed ? .all : [])
          .scaleEffect(PreviewViewVM.plainPullScale(translationY: plainPullTranslation.height))
          .offset(plainPullTranslation)
          .background(photoAreaAtRestReporter(inset: Self.photoAreaInset(isWide: isWide)))

        if isWide && !usesViewerBar {
          // The editor's rail, placed as the editor places it, so it does
          // not change when the user taps Edit.
          AssetFilmstripRail(
            assets: assets,
            activeID: asset.id,
            source: source,
            identifierPrefix: "preview",
            onSelect: onSelectAsset
          )
          .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
          .padding(.leading, MuiFilmstripRailMetrics.leadingInset)
          .ignoresSafeArea(edges: .bottom)
          .opacity(chromeOpacity)
        }
      }
      .padding(.bottom, isWide ? 0 : AssetFilmstrip.height)
    }
    .onChange(of: hasInspector) { wasInspector, nowInspector in
      // Carry Info's open/closed state across the sheet ↔ inspector swap.
      // Only one presentation is mounted for the new width.
      guard !isPhoneShell, !usesViewerBar else { return }
      if nowInspector {
        infoPaneOpenPreference = showInfo
      } else if wasInspector {
        showInfo = infoPaneOpenPreference
      }
    }
    .onChange(of: asset.id) { _, _ in
      // A committed pull is tied to the photo it started on.
      isPlainPullDismissing = false
    }
    .overlay(alignment: .bottom) {
      VStack(spacing: 0) {
        if usesViewerBar {
          PreviewBar(
            asset: asset, assets: assets, source: source, session: sessions[asset.id],
            width: width, onSelect: onSelectAsset, onEdit: edit)
        } else if !isWide {
          AssetFilmstrip(
            assets: assets,
            activeID: asset.id,
            source: source,
            onSelect: onSelectAsset
          )
        }

      }
      .opacity(chromeOpacity)
    }
    .overlay(alignment: .topTrailing) {
      if usesViewerBar {
        PreviewTopControls(
          hasClip: PreviewMotionClip.hasClip(for: asset), playsMotionClip: $playsMotionClip,
          onClose: onDismiss,
          onToggleInfo: { infoPresented(hasInspector: hasInspector).wrappedValue.toggle() }
        )
        .opacity(chromeOpacity)
      }
    }
    .overlay(alignment: .top) {
      if !usesViewerBar {
        floatingHeader(hasInspector: hasInspector)
      }
    }
    // After the chrome overlays, so the reveal fades them.
    .animation(MapleTokens.Motion.chromeHide, value: chromeRevealed)
    // Keyboard prev/next (desktop). `.focusable()` makes the surface a key
    // target; the arrow handlers move selection through the folder. (The
    // touch prev/next swipe is attached to `imageBody` above, not here, so
    // it doesn't steal either filmstrip's scroll.)
    .focusable(isWide)
    .onKeyPress(.leftArrow) {
      stepPrevious()
      return .handled
    }
    .onKeyPress(.rightArrow) {
      stepNext()
      return .handled
    }
    .modifier(PreviewViewerKeys(isOn: usesViewerBar, onEdit: edit, onClose: onDismiss))
    // Drop the primed Info session when the shown asset changes
    // (swipe / arrow / filmstrip) so a re-open primes against the new
    // asset rather than reusing the previous one's session.
    .onChange(of: asset.id) { _, _ in
      infoSession = nil
      playsMotionClip = false
    }
    // Re-prime the Info session whenever the pane is open — on first
    // appearance (the pane defaults to open, so no tap ever fires) and
    // again whenever `asset.id` changes while the pane stays open. A
    // closed pane primes nothing: the task body bails via
    // `needsSessionPriming` before touching `sessions`. This keeps the
    // write out of `body` (the hazard the comments above call out) while
    // covering the case the old tap-only priming could not.
    .task(
      id: InfoPrimeTrigger(
        assetID: asset.id, isOpen: infoPresented(hasInspector: hasInspector).wrappedValue)
    ) {
      guard
        PreviewViewVM.needsSessionPriming(
          isPaneOpen: infoPresented(hasInspector: hasInspector).wrappedValue,
          hasSession: infoSession != nil
        )
      else { return }
      let requestedID = asset.id
      let session = await ensureInfoSession()
      guard !Task.isCancelled, requestedID == asset.id else { return }
      infoSession = session
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("preview-view")
    // Before Info so the inspector column keeps its own safe area.
    .modifier(PreviewTopBleed(isPhoneShell: isPhoneShell))
    // Info: inspector column (regular) / bottom sheet (compact), mirroring
    // how `AppShellMacLayout` / `DetailPanel` present the editor's own
    // Info inspector.
    .modifier(
      InfoPresentation(
        isPresented: infoPresented(hasInspector: hasInspector),
        isRegular: hasInspector,
        session: infoSession
      )
    )
  }

  private func floatingHeader(hasInspector: Bool) -> some View {
    FloatingImageHeader(
      identifierPrefix: "preview",
      onBack: onDismiss
    ) {
      Text(asset.displayName)
        .font(.system(size: 16, weight: .medium))
        .lineLimit(1)
        .truncationMode(.middle)
        .padding(.horizontal, 12)
        .accessibilityIdentifier("preview-filename")
    } trailing: {
      if PreviewMotionClip.hasClip(for: asset) {
        Button {
          playsMotionClip.toggle()
        } label: {
          Image(systemName: playsMotionClip ? "stop.circle" : "play.circle")
            .font(.system(size: 22))
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(ProTokens.text)
        .accessibilityLabel(
          playsMotionClip ? "Show still photo" : PreviewMotionClip.playLabel
        )
        .accessibilityIdentifier("preview-motion")
      }

      Button(action: edit) {
        Image(systemName: "pencil")
          .font(.system(size: 22))
          .frame(minWidth: 44, minHeight: 44)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .foregroundStyle(ProTokens.text)
      .accessibilityLabel("Edit photo")
      .accessibilityIdentifier("preview-edit")

      Button {
        infoPresented(hasInspector: hasInspector).wrappedValue.toggle()
      } label: {
        Image(systemName: "info.circle")
          .font(.system(size: 22))
          .frame(minWidth: 44, minHeight: 44)
          .contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .foregroundStyle(ProTokens.text)
      .accessibilityLabel("Photo information")
      .accessibilityAddTraits(
        infoPresented(hasInspector: hasInspector).wrappedValue ? .isSelected : []
      )
      .accessibilityIdentifier("preview-info")
    }
    .statusRowHeaderPlacement(surface: "preview")
    .opacity(chromeOpacity)
  }

  private func edit() {
    canvasOnScreen.handOff(to: sessions[asset.id])
    onEdit(asset)
  }

  /// Phone/Duo uses transient state at every width, including the wide
  /// inline pane. Other idioms retain the existing compact-sheet versus
  /// persisted-inspector behavior.
  private func infoPresented(hasInspector: Bool) -> Binding<Bool> {
    let usesTransientInfo =
      usesViewerBar
      || PreviewViewVM.usesTransientInfoState(
        isPhoneShell: isPhoneShell, hasInspector: hasInspector)
    return Binding(
      get: { usesTransientInfo ? showInfo : infoPaneOpenPreference },
      set: { newValue in
        if usesTransientInfo {
          showInfo = newValue
        } else {
          infoPaneOpenPreference = newValue
        }
      }
    )
  }

  // MARK: - Image body

  /// The photo through the editor's shared canvas (#5762, #5764).
  @ViewBuilder
  private var imageBody: some View {
    if asset.isVideo {
      PreviewVideoView(asset: asset, source: source)
    } else {
      PreviewCanvasPager(
        asset: asset,
        assets: assets,
        source: source,
        provider: provider,
        session: sessions[asset.id],
        onScreen: canvasOnScreen,
        onSelectAsset: onSelectAsset,
        onPlainPullChanged: updatePlainPull,
        onPlainPullEnded: finishPlainPull
      )
      .accessibilityIdentifier("preview-image")
      // The canvas needs the photo's session; priming one decodes nothing.
      .task(id: asset.id) { _ = await ensureInfoSession() }
    }
  }

  /// One provider for the whole Preview lifetime. Sourceless assets thread
  /// their `source` through the `.local(AssetRef, source:)` case, which
  /// `ThumbnailLoader` dispatches on.
  @State private var provider = ThumbnailProvider.local()

  // MARK: - Session priming (pipeline-free)

  /// Return a session for Info, creating one only if the grid didn't
  /// already prime it. Called from the Info-pane `.task` above — NEVER from
  /// `body` — so the `sessions` write
  /// never happens during a view update. The `EditSession` is lightweight —
  /// it allocates a pipeline object but performs no decode or render
  /// (`ensureRenderStarted()` is never called here), so priming it for
  /// Info doesn't boot the pipeline Preview exists to avoid. Writes go
  /// back into `sessions` so the grid badges + a later editor open share
  /// the same instance.
  private func ensureInfoSession() async -> EditSession? {
    if let existing = sessions[asset.id] {
      await existing.loadSidecar()
      return existing
    }
    // A sourceless asset needs the host's injected remote sidecar store.
    // Do not create a new session-local fallback with enabled controls.
    guard asset.primaryURL != nil else { return nil }
    let session = EditSession(asset: asset)
    sessions[asset.id] = session
    await session.loadSidecar()
    return session
  }

  // MARK: - Navigation

  private func stepNext() {
    guard let id = PreviewViewVM.nextID(after: asset.id, in: orderedIDs),
      let next = assets.first(where: { $0.id == id })
    else { return }
    onSelectAsset(next)
  }

  private func stepPrevious() {
    guard let id = PreviewViewVM.previousID(before: asset.id, in: orderedIDs),
      let prev = assets.first(where: { $0.id == id })
    else { return }
    onSelectAsset(prev)
  }

  private static func photoAreaInset(isWide: Bool) -> CGFloat {
    isWide ? 0 : CompactPhotoFrame.sideInset
  }

  /// Publishes where the photo is drawn (window space) so the iPhone hero
  /// can land its still exactly on Preview's own.
  @ViewBuilder private var photoAreaReporter: some View {
    #if os(iOS)
      GeometryReader { geometry in
        Color.clear.preference(key: PreviewPhotoAreaKey.self, value: geometry.frame(in: .global))
      }
    #else
      Color.clear
    #endif
  }

  /// The photo area at rest: measured outside the pull's scale and offset,
  /// so a pull, or its spring back, never moves it.
  @ViewBuilder private func photoAreaAtRestReporter(inset: CGFloat) -> some View {
    #if os(iOS)
      GeometryReader { geometry in
        Color.clear.onChange(of: geometry.frame(in: .global), initial: true) {
          photoArea = $1.insetBy(dx: inset, dy: 0)
        }
      }
    #else
      Color.clear
    #endif
  }

  // MARK: - Pull-down (iPhone)

  private func updatePlainPull(_ translation: CGSize) {
    guard !isPlainPullDismissing else { return }
    plainPullTranslation = translation
  }

  private func finishPlainPull(_ translation: CGSize, _ velocity: CGSize, _ photoRect: CGRect?) {
    guard !isPlainPullDismissing else { return }
    if PreviewViewVM.shouldCommitPlainPull(
      translationY: translation.height, velocityY: velocity.height)
    {
      isPlainPullDismissing = true
      if let onPullDownCommitted {
        // Hand the hero the photo where the finger left it: the pager
        // reports the photo's rect within the photo area, which is drawn
        // scaled and offset by the pull. The hero hides this whole view the
        // moment the close begins.
        let pulled = photoRect.map { photo in
          PreviewViewVM.pulledRect(
            photo, inRestArea: photoArea,
            scale: PreviewViewVM.plainPullScale(translationY: translation.height),
            offset: translation)
        }
        onPullDownCommitted(pulled)
      } else {
        onDismiss()
      }
    } else {
      withAnimation(.spring(response: 0.36, dampingFraction: 0.82)) {
        plainPullTranslation = .zero
      }
    }
  }

}

// MARK: - InfoPrimeTrigger

/// `.task(id:)` key for the Info-pane priming task on `PreviewView`. SwiftUI
/// cancels + restarts a `.task(id:)` whenever this value changes, which is
/// exactly the two moments priming needs to (re-)run: the pane's open state
/// flipping, or the shown asset changing while the pane stays open.
private struct InfoPrimeTrigger: Equatable {
  let assetID: AssetRef.ID
  let isOpen: Bool
}

// `InfoPresentation` lives in PreviewView+Presentation.swift.
// (file-size budget, #3402).
