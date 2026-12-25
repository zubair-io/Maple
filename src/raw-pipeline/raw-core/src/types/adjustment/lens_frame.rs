//! Which framing a lens-corrected picture has (#6836).

use super::AdjustmentModel;

/// Crops, masks and repair spots are placed on the corrected picture, so a
/// list drawn before the picture was zoomed to its recorded edges keeps the
/// framing it was drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LensFrame {
    /// The correction never zooms; past the recorded edge its last pixels repeat.
    Recorded,
    /// Zoomed in just enough that the whole picture comes from recorded pixels.
    #[default]
    Filled,
}

impl LensFrame {
    /// The `papp:LensFrameVersion` to write. The current framing only needs
    /// saying when something in the sidecar is placed on the picture.
    pub fn stamp(self, model: &AdjustmentModel) -> Option<&'static str> {
        match self {
            LensFrame::Recorded => Some("1"),
            LensFrame::Filled => Self::places_edits(model).then_some("2"),
        }
    }

    pub fn from_stamp(stamp: &str) -> Option<Self> {
        match stamp {
            "1" => Some(LensFrame::Recorded),
            "2" => Some(LensFrame::Filled),
            _ => None,
        }
    }

    /// The framing of a sidecar without a stamp. Maple always stamps placed
    /// edits now, so an unstamped Maple sidecar that has some is an older one.
    pub fn unstamped(model: &AdjustmentModel, maple_authored: bool) -> Self {
        if maple_authored && Self::places_edits(model) {
            LensFrame::Recorded
        } else {
            LensFrame::Filled
        }
    }

    /// Whether `model` has edits placed at a position on the picture.
    pub fn places_edits(model: &AdjustmentModel) -> bool {
        !model.crop.is_identity()
            || !model.local_adjustments.is_empty()
            || !model.retouch_spots.is_empty()
            || !model.inpaint_removals.is_empty()
    }
}
