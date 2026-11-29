// EditSession+ScopeTick.swift — the GPU live scope's one-tick-late readback
// rule and its bookkeeping (#3344, #3387).

import Foundation

extension EditSession {
  /// What to do with the driver's scope sample after a present (#3387).
  ///
  /// `publish` — the driver holds a sample whose `frame` differs from the
  /// last one published, i.e. this present actually delivered new stats.
  /// `prime` — the scope is on and the sample the HUD will show after this
  /// present (the delivered one if fresh, else the one already shown)
  /// describes an OLDER model than the one just presented — the readback
  /// is one tick late, so a present's sample belongs to the present before
  /// it — and the per-model budget allows one more tick. Pure so the rule
  /// is unit-tested without a GPU.
  nonisolated static func scopeTickDecision(
    enabled: Bool,
    sample: ScopeSample?,
    publishedFrame: UInt64?,
    deliveredSampleIsCurrent: Bool,
    heldSampleIsCurrent: Bool,
    ticks: Int,
    maxTicks: Int
  ) -> (publish: Bool, prime: Bool) {
    guard enabled, let sample else { return (false, false) }
    let fresh = sample.frame != publishedFrame
    // After this present the HUD shows either the delivered sample (if
    // fresh) or whatever it already showed. Prime whenever THAT still
    // describes an older model than the one just presented.
    let shownIsCurrent = fresh ? deliveredSampleIsCurrent : heldSampleIsCurrent
    return (fresh, !shownIsCurrent && ticks < maxTicks)
  }
}

/// GPU scope readback bookkeeping on `EditSession` (#3344, #3387).
struct ScopeTickState {
  /// How many extra render ticks the GPU path may schedule to coax a
  /// sample out of its one-tick-late readback. Small on purpose: two
  /// ticks is all a healthy readback needs, the third is slack for a
  /// present cancelled by a real edit.
  static let maxPrimingTicks = 3
  /// Extra ticks spent so far for the current budget.
  var primingTicks = 0
  /// Frame number of the last sample actually published to the HUD, so a
  /// present that hands back the same frame is recognised as a one-tick-
  /// late miss rather than re-published as if fresh.
  var publishedFrame: UInt64?
  /// The model handed to the previous present — what the sample the NEXT
  /// present delivers actually describes (one-tick-late readback).
  var lastPresentedModel: AdjustmentModel?
  /// The model the sample currently on the HUD was taken at. Stays put
  /// when a present delivers nothing new, which is exactly the case that
  /// must keep priming.
  var shownSampleModel: AdjustmentModel?
  /// The model the current priming budget belongs to — each distinct
  /// model gets its own, so a stalled readback cannot leave every later
  /// edit one behind for the rest of the session.
  var primedForModel: AdjustmentModel?
}
