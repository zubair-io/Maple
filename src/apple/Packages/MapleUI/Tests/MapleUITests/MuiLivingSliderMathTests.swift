// MuiLivingSliderMathTests.swift — value↔percentage round-trips, readout
// formatting, keyboard step and feedback moments for `MuiLivingSlider`.

import XCTest

@testable import MapleUI
@testable import MapleUIMolecules

final class MuiLivingSliderMathTests: XCTestCase {

    // MARK: Bipolar — value → pct

    func testBipolarZeroIsCenter() {
        XCTAssertEqual(MuiLivingSliderMath.pctBipolar(value: 0, halfRange: 100), 0.5,
                       accuracy: 1e-9)
    }

    func testBipolarMaxIsOne() {
        XCTAssertEqual(MuiLivingSliderMath.pctBipolar(value: 4, halfRange: 4), 1.0,
                       accuracy: 1e-9)
    }

    func testBipolarMinIsZero() {
        XCTAssertEqual(MuiLivingSliderMath.pctBipolar(value: -4, halfRange: 4), 0.0,
                       accuracy: 1e-9)
    }

    func testBipolarPositiveQuarter() {
        let pct = MuiLivingSliderMath.pctBipolar(value: 50, halfRange: 100)
        XCTAssertEqual(pct, 0.75, accuracy: 1e-9)
    }

    func testBipolarNegativeQuarter() {
        let pct = MuiLivingSliderMath.pctBipolar(value: -50, halfRange: 100)
        XCTAssertEqual(pct, 0.25, accuracy: 1e-9)
    }

    func testBipolarClampAboveMax() {
        // Values beyond halfRange clamp to 1
        let pct = MuiLivingSliderMath.pctBipolar(value: 200, halfRange: 100)
        XCTAssertEqual(pct, 1.0, accuracy: 1e-9)
    }

    func testBipolarClampBelowMin() {
        let pct = MuiLivingSliderMath.pctBipolar(value: -200, halfRange: 100)
        XCTAssertEqual(pct, 0.0, accuracy: 1e-9)
    }

    func testBipolarZeroHalfRangeReturnsZero() {
        // Guard against divide-by-zero
        let pct = MuiLivingSliderMath.pctBipolar(value: 50, halfRange: 0)
        XCTAssertEqual(pct, 0)
    }

    // MARK: Bipolar — pct → value

    func testBipolarPctHalfIsZero() {
        XCTAssertEqual(MuiLivingSliderMath.valueBipolar(pct: 0.5, halfRange: 100), 0.0,
                       accuracy: 1e-9)
    }

    func testBipolarPctOneIsMax() {
        XCTAssertEqual(MuiLivingSliderMath.valueBipolar(pct: 1.0, halfRange: 4), 4.0,
                       accuracy: 1e-9)
    }

    func testBipolarPctZeroIsMin() {
        XCTAssertEqual(MuiLivingSliderMath.valueBipolar(pct: 0.0, halfRange: 4), -4.0,
                       accuracy: 1e-9)
    }

    // MARK: Bipolar — round-trip

    func testBipolarRoundTripExposure() {
        let halfRange: Double = 4
        for ev in stride(from: -4.0, through: 4.0, by: 0.25) {
            let pct = MuiLivingSliderMath.pctBipolar(value: ev, halfRange: halfRange)
            let back = MuiLivingSliderMath.valueBipolar(pct: pct, halfRange: halfRange)
            XCTAssertEqual(back, ev, accuracy: 1e-9,
                           "round-trip failed for EV=\(ev)")
        }
    }

    func testBipolarRoundTripPlusMinus100() {
        let halfRange: Double = 100
        for v in stride(from: -100.0, through: 100.0, by: 5.0) {
            let pct = MuiLivingSliderMath.pctBipolar(value: v, halfRange: halfRange)
            let back = MuiLivingSliderMath.valueBipolar(pct: pct, halfRange: halfRange)
            XCTAssertEqual(back, v, accuracy: 1e-9,
                           "round-trip failed for v=\(v)")
        }
    }

    // MARK: Unipolar — value → pct

    func testUnipolarZeroIsZero() {
        XCTAssertEqual(MuiLivingSliderMath.pctUnipolar(value: 0, range: 0...150), 0.0,
                       accuracy: 1e-9)
    }

    func testUnipolarMaxIsOne() {
        XCTAssertEqual(MuiLivingSliderMath.pctUnipolar(value: 150, range: 0...150), 1.0,
                       accuracy: 1e-9)
    }

    func testUnipolarMidpoint() {
        XCTAssertEqual(MuiLivingSliderMath.pctUnipolar(value: 75, range: 0...150), 0.5,
                       accuracy: 1e-9)
    }

    func testUnipolarNonZeroLowerBound() {
        // Sharpen radius: [0.5 .. 3.0], value = 1.75 → pct = (1.75 - 0.5) / 2.5 = 0.5
        XCTAssertEqual(MuiLivingSliderMath.pctUnipolar(value: 1.75, range: 0.5...3.0), 0.5,
                       accuracy: 1e-9)
    }

    func testUnipolarClampAboveMax() {
        let pct = MuiLivingSliderMath.pctUnipolar(value: 200, range: 0...100)
        XCTAssertEqual(pct, 1.0, accuracy: 1e-9)
    }

    func testUnipolarZeroRangeReturnsZero() {
        let pct = MuiLivingSliderMath.pctUnipolar(value: 50, range: 50...50)
        XCTAssertEqual(pct, 0.0)
    }

    // MARK: Unipolar — round-trip

    func testUnipolarRoundTripSharpenRange() {
        let range: ClosedRange<Double> = 0...150
        for v in stride(from: 0.0, through: 150.0, by: 10.0) {
            let pct = MuiLivingSliderMath.pctUnipolar(value: v, range: range)
            let back = MuiLivingSliderMath.valueUnipolar(pct: pct, range: range)
            XCTAssertEqual(back, v, accuracy: 1e-9,
                           "round-trip failed for v=\(v)")
        }
    }

    // MARK: zeroPct helpers

    func testZeroPctBipolarIsCenter() {
        // By definition: bipolar zero always lands at 0.5
        XCTAssertEqual(MuiLivingSliderMath.zeroPct(halfRange: 100), 0.5, accuracy: 1e-9)
        XCTAssertEqual(MuiLivingSliderMath.zeroPct(halfRange: 4), 0.5, accuracy: 1e-9)
    }

    func testZeroPctUnipolarIsLeftEdge() {
        // A range starting at zero: zero-pct = 0
        XCTAssertEqual(MuiLivingSliderMath.zeroPctUnipolar(range: 0...100), 0.0, accuracy: 1e-9)
    }

    // MARK: format(value:range:)

    func testFormatExactZeroIntegerRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 0.0, range: -100...100), "0")
    }

    func testFormatExactZeroDecimalRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 0.0, range: -4...4), "0")
    }

    /// 0.4 on an integer-range slider is within the 0.5 threshold → "0".
    func testFormatNearZeroIntegerRangeRoundsToZero() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 0.4,  range: -100...100), "0")
        XCTAssertEqual(MuiLivingSliderMath.format(value: -0.4, range: -100...100), "0")
    }

    /// 0.4 on a decimal range is outside the 0.005 threshold → "+0.40".
    func testFormatSmallDecimalRangeNotRoundedToZero() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 0.4, range: -4...4), "+0.40")
    }

    func testFormatPositiveValueIntegerRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 35.0, range: -100...100), "+35")
    }

    func testFormatNegativeValueIntegerRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: -35.0, range: -100...100), "-35")
    }

    func testFormatPositiveValueDecimalRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 1.5, range: -4...4), "+1.50")
    }

    func testFormatNegativeValueDecimalRange() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: -2.25, range: -4...4), "-2.25")
    }

    /// Exactly ±0.5 on integer range is at the inclusive threshold (0.5 ≤ 0.5)
    /// so it formats as "0" (unsigned) rather than "+0" (which %.0f + sign
    /// would otherwise produce via IEEE-754 round-half-to-even).
    func testFormatHalfStepIntegerRangeIsZero() {
        XCTAssertEqual(MuiLivingSliderMath.format(value:  0.5, range: -100...100), "0")
        XCTAssertEqual(MuiLivingSliderMath.format(value: -0.5, range: -100...100), "0")
    }

    /// 0.6 on integer range is above the 0.5 threshold and %.0f rounds to 1.
    func testFormatAboveHalfStepIntegerRangeFormatsNonZero() {
        XCTAssertEqual(MuiLivingSliderMath.format(value: 0.6, range: -100...100), "+1")
        XCTAssertEqual(MuiLivingSliderMath.format(value: -0.6, range: -100...100), "-1")
    }

    // MARK: Modified state and keyboard step

    func testModifiedIgnoresOnlyFloatingPointResidue() {
        let range = -5.0...5.0
        XCTAssertFalse(
            MuiLivingSliderMath.isModified(value: 0.1 + 0.2 - 0.3, defaultValue: 0, range: range))
        XCTAssertTrue(MuiLivingSliderMath.isModified(value: 0.001, defaultValue: 0, range: range))
        XCTAssertFalse(
            MuiLivingSliderMath.isModified(
                value: 6500 + 1e-10, defaultValue: 6500, range: 2000...12000))
    }

    func testKeyboardStepFollowsTheRangeWidth() {
        XCTAssertEqual(MuiLivingSliderMath.keyboardStep(range: -5...5), 0.01)
        XCTAssertEqual(MuiLivingSliderMath.keyboardStep(range: 2000...12000), 50)
        XCTAssertEqual(MuiLivingSliderMath.keyboardStep(range: -100...100), 1)
    }

    // MARK: Feedback

    func testCrossingTheDefaultIsANotch() {
        let range = -100.0...100.0
        XCTAssertEqual(feedback(from: -3, to: 2, range: range), .notch)
        XCTAssertEqual(feedback(from: 4, to: 0, range: range), .notch)
        XCTAssertEqual(
            MuiLivingSliderMath.feedback(
                from: 6400, to: 6550, range: 2000...12000, defaultValue: 6500), .notch)
    }

    func testReachingAnEndIsALimit() {
        let range = -100.0...100.0
        XCTAssertEqual(feedback(from: 95, to: 100, range: range), .limit)
        XCTAssertEqual(feedback(from: -50, to: -100, range: range), .limit)
        XCTAssertEqual(feedback(from: 12, to: 0, range: 0...100), .limit)
    }

    func testMovingOnOneSideIsSilent() {
        let range = -100.0...100.0
        XCTAssertNil(feedback(from: 5, to: 60, range: range))
        XCTAssertNil(feedback(from: -60, to: -5, range: range))
        XCTAssertNil(feedback(from: 100, to: 100, range: range))
        XCTAssertNil(feedback(from: 0, to: 0, range: range))
    }

    private func feedback(from old: Double, to new: Double, range: ClosedRange<Double>)
        -> MuiSliderFeedback?
    {
        MuiLivingSliderMath.feedback(from: old, to: new, range: range, defaultValue: 0)
    }
}
