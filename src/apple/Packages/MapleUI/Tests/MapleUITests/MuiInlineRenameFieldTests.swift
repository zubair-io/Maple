import XCTest
@testable import MapleUI

final class MuiInlineRenameFieldTests: XCTestCase {
    private func submit(_ draft: String, original: String = "IMG_1.dng") -> MuiInlineRenameField.Submission {
        MuiInlineRenameField.submission(original: original, draft: draft) { original, proposed in
            (original as NSString).pathExtension != (proposed as NSString).pathExtension
        }
    }

    func testABlankDraftIsIgnored() {
        XCTAssertEqual(submit("   "), .ignore)
    }

    func testAnUnchangedDraftCancels() {
        XCTAssertEqual(submit("  IMG_1.dng "), .cancel)
    }

    func testAGenuineChangeCommitsTheTrimmedName() {
        XCTAssertEqual(submit("  IMG_2.dng  "), .commit("IMG_2.dng"))
    }

    func testAChangedExtensionAsksFirst() {
        XCTAssertEqual(submit("IMG_1.jpg"), .confirmExtensionChange("IMG_1.jpg"))
    }
}
