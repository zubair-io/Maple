#if os(iOS)
  import MapleCore
  import MapleRender
  import SwiftUI
  import XCTest

  @testable import Maple

  /// The iPhone's editor closes after a moment (#6872). The path can change under it meanwhile.
  @MainActor
  final class EditorDestinationCloseTests: XCTestCase {
    private let first = AssetRef(url: URL(fileURLWithPath: "/nonexistent/a.jpg"))
    private let second = AssetRef(url: URL(fileURLWithPath: "/nonexistent/b.jpg"))

    func testClosesToPreview() async throws {
      let phone = try show(first)
      phone.close()
      await settle()
      XCTAssertEqual(phone.path, [.preview(first)])
    }

    func testALateCloseLeavesTheSamePhotoOpenedAgain() async throws {
      try await reopen(first)
    }

    func testALateCloseLeavesAnotherPhotosEditorOpen() async throws {
      try await reopen(second)
    }

    /// A rename makes a new screen for the photo's new name. It stays, and still closes.
    func testARenameWhileClosingLeavesAnEditorThatCloses() async throws {
      let phone = try show(first)
      phone.close()
      phone.path = LibraryDestination.replacingAsset(in: phone.path, with: second)
      phone.closing = EditorClose()
      await settle()
      XCTAssertEqual(phone.path, [.preview(second), .edit(second)])
      XCTAssertFalse(phone.closing.isUnderWay, "the editor's tools stay hidden")
      phone.close()
      await settle()
      XCTAssertEqual(phone.path, [.preview(second)])
    }

    private func reopen(_ asset: AssetRef) async throws {
      let phone = try show(first)
      phone.close()
      phone.path = []
      try await Task.sleep(for: .milliseconds(200))
      phone.open(asset)
      await settle()
      XCTAssertEqual(phone.path, [.preview(asset), .edit(asset)], "a late close ended this editor")
      phone.close()
      await settle()
      XCTAssertEqual(phone.path, [.preview(asset)])
    }

    @Observable @MainActor
    final class Phone {
      var path: [LibraryDestination] = []
      @ObservationIgnored var closing = EditorClose()

      func open(_ asset: AssetRef) {
        closing = EditorClose()
        path = [.preview(asset), .edit(asset)]
      }

      /// As the editor's Back, with a picture that takes a second.
      func close() {
        closing.start(
          after: { try? await Task.sleep(for: .seconds(1)) },
          then: { self.path = LibraryDestination.closingEditor(in: self.path) })
      }
    }

    /// The editor's place in `PhoneLibraryView`.
    private struct Screen: View {
      let phone: Phone
      @State private var sessions: [AssetRef.ID: EditSession] = [:]
      private let buffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()

      var body: some View {
        if case .edit(let ref)? = phone.path.last {
          EditorDestination(
            asset: ref, filmstripAssets: [ref], filmstripSource: nil, onSelectAsset: { _ in },
            makeEditSession: { EditSession(asset: $0) }, onClose: {},
            folders: [], folderTitle: "Photos", onLeave: { _ in },
            sessions: $sessions, sessionBuffer: buffer, closing: phone.closing
          )
          .id(ref.id)
        }
      }
    }

    private var window: UIWindow?

    private func show(_ asset: AssetRef) throws -> Phone {
      let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
      let phone = Phone()
      phone.open(asset)
      let window = UIWindow(windowScene: scene)
      window.rootViewController = UIHostingController(rootView: Screen(phone: phone))
      window.isHidden = false
      window.layoutIfNeeded()
      self.window = window
      addTeardownBlock { @MainActor in self.window = nil }
      return phone
    }

    private func settle() async { try? await Task.sleep(for: .seconds(2)) }
  }
#endif
