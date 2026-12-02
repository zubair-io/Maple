import XCTest

@testable import MapleCore
@testable import MapleLibrary
@testable import MapleSourceImmich

/// The saved form of a selection across builds: what earlier builds wrote
/// must still read, and what this build writes must read on an earlier one.
final class SourceSelectionSavedFormTests: XCTestCase {
  /// `SourceSelection` as it was declared before host selections, encoded the
  /// way those builds encoded it.
  private enum EarlierSelection: Codable, Equatable {
    case filesystem(bookmark: Data)
    case photoKit
    case photoKitFilter(PhotoKitFilter)
    case smb(SMBCredentialStore.SavedShare)
    case immich(server: URL, scope: ImmichSource.Scope)
  }

  private let server = URL(string: "https://photos.example.test:2283")!
  private let share = SMBCredentialStore.SavedShare(host: "nas", share: "photos", username: "me")

  private func earlierBytes(_ selection: EarlierSelection) throws -> Data {
    try JSONEncoder().encode(selection)
  }

  func testEverySelectionAnEarlierBuildSavedStillReads() throws {
    let pairs: [(EarlierSelection, SourceSelection)] = [
      (.filesystem(bookmark: Data([1, 2, 3])), .filesystem(bookmark: Data([1, 2, 3]))),
      (.photoKit, .photoKit),
      (.photoKitFilter(.favorites), .photoKitFilter(.favorites)),
      (.photoKitFilter(.album(id: "a", title: "Trip")), .photoKitFilter(.album(id: "a", title: "Trip"))),
      (.smb(share), .smb(share)),
    ]
    for (earlier, expected) in pairs {
      XCTAssertEqual(SourceSelection(savedData: try earlierBytes(earlier)), expected)
    }
  }

  func testEverySelectionThisBuildSavesReadsOnAnEarlierBuild() throws {
    let pairs: [(SourceSelection, EarlierSelection)] = [
      (.filesystem(bookmark: Data([1, 2, 3])), .filesystem(bookmark: Data([1, 2, 3]))),
      (.photoKit, .photoKit),
      (.photoKitFilter(.picks), .photoKitFilter(.picks)),
      (.smb(share), .smb(share)),
    ]
    for (current, expected) in pairs {
      let saved = try XCTUnwrap(current.savedData)
      XCTAssertEqual(try JSONDecoder().decode(EarlierSelection.self, from: saved), expected)
    }
  }

  func testAnImmichSelectionAnEarlierBuildSavedBecomesAHostSelectionWithTheSameBytes() throws {
    for scope in [ImmichSource.Scope.timeline, .album(id: "album-1")] {
      let earlier = try earlierBytes(.immich(server: server, scope: scope))
      let selection = try XCTUnwrap(SourceSelection(savedData: earlier))
      guard case .host(let kind, let payload) = selection else {
        return XCTFail("an Immich selection is the host's")
      }
      XCTAssertEqual(kind, ImmichSavedSelection.kind)
      XCTAssertEqual(
        ImmichSavedSelection(payload: payload), ImmichSavedSelection(server: server, scope: scope))
      XCTAssertEqual(selection.savedData, earlier, "saving it again changes nothing on disk")
    }
  }

  func testAnImmichSelectionThisBuildSavesReadsOnAnEarlierBuild() throws {
    for scope in [ImmichSource.Scope.timeline, .album(id: "album-1")] {
      let payload = try XCTUnwrap(ImmichSavedSelection(server: server, scope: scope).payload)
      let saved = try XCTUnwrap(
        SourceSelection.host(kind: ImmichSavedSelection.kind, payload: payload).savedData)
      XCTAssertEqual(
        try JSONDecoder().decode(EarlierSelection.self, from: saved),
        .immich(server: server, scope: scope))
    }
  }

  func testASavedCaseMapleDoesNotOwnIsHandedToTheHostUnderItsOwnName() {
    let saved = Data(#"{"cloudLibrary":{"serverID":"s","folderID":"f"}}"#.utf8)
    XCTAssertEqual(
      SourceSelection(savedData: saved),
      .host(kind: "cloudLibrary", payload: Data(#"{"serverID":"s","folderID":"f"}"#.utf8)))
  }

  func testThePayloadIsTheValuesOwnBytesWhateverTheSpacingOrContent() {
    let saved = Data(
      #"""
       { "second\"app" : {"note":"a } and a \" inside", "n": [1, 2]}  }
      """#.utf8)
    let selection = SourceSelection(savedData: saved)
    XCTAssertEqual(
      selection,
      .host(
        kind: #"second"app"#,
        payload: Data(#"{"note":"a } and a \" inside", "n": [1, 2]}"#.utf8)))
    XCTAssertEqual(selection.flatMap(\.savedData).flatMap(SourceSelection.init(savedData:)), selection)
  }

  func testWhatIsNotOneSavedSelectionReadsAsNothing() {
    for text in ["", "not json", "[]", "{}", #"{"a":1,"b":2}"#, #"{"filesystem":{"wrong":1}}"#] {
      XCTAssertNil(SourceSelection(savedData: Data(text.utf8)), text)
    }
  }

  func testAHostSelectionThatCouldNotBeReadBackIsNotSaved() {
    XCTAssertNil(SourceSelection.host(kind: "smb", payload: Data("{}".utf8)).savedData)
    XCTAssertNil(SourceSelection.host(kind: "mine", payload: Data("not json".utf8)).savedData)
    XCTAssertNotNil(SourceSelection.host(kind: "mine", payload: Data(#""just a string""#.utf8)).savedData)
  }
}
