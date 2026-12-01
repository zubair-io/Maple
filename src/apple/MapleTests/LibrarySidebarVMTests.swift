// LibrarySidebarVMTests.swift — unit tests for the pure helpers in
// `MapleLibraryUI/LibrarySidebar+VM.swift`.
//
// Lives in the MapleTests Xcode target because
// `LibrarySidebarVM` is declared beside the sidebar in MapleLibraryUI, per the `+VM.swift`
// co-location pattern.
//
// Focus: the #2925 hiding rule. Hiding a section is cheap to get right and
// expensive to get wrong — every wrong hide is a source the user can no
// longer reach from the sidebar.

import Foundation
import XCTest

@testable import Maple
@testable import MapleLibraryUI

final class LibrarySidebarVMTests: XCTestCase {

  // MARK: - Folders

  func testFoldersSectionHidesOnlyWhenNothingIsSaved() {
    XCTAssertFalse(LibrarySidebarVM.showsFoldersSection(savedFolderCount: 0))
    XCTAssertTrue(LibrarySidebarVM.showsFoldersSection(savedFolderCount: 1))
    XCTAssertTrue(LibrarySidebarVM.showsFoldersSection(savedFolderCount: 12))
  }

  // MARK: - Connections (SMB)

  func testConnectionsSectionHidesOnlyWhenNoShareIsSaved() {
    XCTAssertFalse(LibrarySidebarVM.showsConnectionsSection(savedShareCount: 0))
    XCTAssertTrue(LibrarySidebarVM.showsConnectionsSection(savedShareCount: 1))
  }

  func testConnectionsShowsForAnImmichServerAlone() {
    XCTAssertTrue(
      LibrarySidebarVM.showsConnectionsSection(savedShareCount: 0, immichServerCount: 1))
    XCTAssertFalse(
      LibrarySidebarVM.showsConnectionsSection(savedShareCount: 0, immichServerCount: 0))
  }

  // MARK: - Photos

  /// Not a tautology worth deleting: an unauthorized library reports zero
  /// photos, so anyone extending the count-based rule above to Photos
  /// would hide the section exactly when the user needs it — the panel
  /// behind it is the only route to granting access (#2454, #2924).
  func testPhotosSectionIsNeverHidden() {
    XCTAssertTrue(LibrarySidebarVM.showsPhotosSection)
  }

}
