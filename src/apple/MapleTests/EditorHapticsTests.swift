import MapleCore
@testable import MapleEditorUI
import MapleUI
import SwiftUI
import XCTest

@testable import Maple

/// The editor's tactile vocabulary (#5122): which moments are felt, how, and
/// that a gesture's own commit is not felt a second time.
final class EditorHapticsTests: XCTestCase {
  // MARK: - Sliders

  func testASliderMomentKeepsItsHaptic() {
    XCTAssertEqual(EditorHaptic(.notch), .notch)
    XCTAssertEqual(EditorHaptic(.limit), .limit)
    XCTAssertEqual(EditorHaptic(.selection), .selection)
  }

  // MARK: - History

  func testUndoAndRedoFeelTheSame() {
    XCTAssertEqual(EditorHaptic.history(.undo), .undo)
    XCTAssertEqual(EditorHaptic.history(.redo), .undo)
  }

  func testOneTapEditsConfirmWhenTheyLand() {
    for kind in [EditTransaction.Kind.auto, .paste, .preset, .reset, .variant] {
      XCTAssertEqual(EditorHaptic.history(.commit(kind)), .commit, "\(kind)")
    }
  }

  func testAGestureCommitsSilently() {
    for kind in [EditTransaction.Kind.adjustment, .crop, .mask, .repair] {
      XCTAssertNil(EditorHaptic.history(.commit(kind)), "\(kind)")
    }
    XCTAssertNil(EditorHaptic.history(nil))
  }

  // MARK: - Feedback

  /// The slider and selection weights of `s5-editor.md` § Haptics.
  func testEachMomentHasOneFeedback() {
    XCTAssertEqual(EditorHaptic.notch.feedback, .impact(weight: .light))
    XCTAssertEqual(EditorHaptic.limit.feedback, .impact(weight: .medium))
    XCTAssertEqual(EditorHaptic.selection.feedback, .selection)
    XCTAssertEqual(EditorHaptic.grab.feedback, .impact(weight: .light))
    XCTAssertEqual(EditorHaptic.undo.feedback, .impact(weight: .light))
    XCTAssertEqual(EditorHaptic.commit.feedback, .success)
  }

  func testAPulseIsNewEachTimeItIsPlayed() {
    var pulse = EditorHapticPulse()
    XCTAssertNil(pulse.haptic)
    let idle = pulse
    pulse.play(.notch)
    let first = pulse
    pulse.play(.notch)
    XCTAssertNotEqual(first, idle)
    XCTAssertNotEqual(pulse, first, "the same haptic twice must be felt twice")
    pulse.play(.selection)
    XCTAssertEqual(pulse.haptic, .selection, "the last haptic asked for is the one played")
  }
}
