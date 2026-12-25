//! Keyboard control of the Mask and Heal tools' sliders, as `slider_keys` gives the
//! develop sliders: Tab walks them, the arrows, Home and End move the one that is keyed.
use super::Slide;
use crate::editor::{slider_keys::neighbour, Editor};

fn nudged(slide: Slide, value: f32, key: &str) -> Option<f32> {
    let spec = slide.spec();
    match key {
        "left" | "down" => Some((value - spec.step).max(spec.min)),
        "right" | "up" => Some((value + spec.step).min(spec.max)),
        "home" => Some(spec.min),
        "end" => Some(spec.max),
        _ => None,
    }
}

impl Editor {
    fn slide_value(&self, slide: Slide) -> Option<f32> {
        match slide {
            Slide::Spot(field) => self.spot_value(field),
            _ => self.mask_value(slide),
        }
    }

    /// The tool's sliders as its panel drew them, top to bottom.
    fn shown_slides(&self) -> Vec<Slide> {
        let mut drawn: Vec<(Slide, f32)> = self
            .masks
            .tracks
            .borrow()
            .iter()
            .map(|(slide, track)| (*slide, f32::from(track.origin.y)))
            .collect();
        drawn.sort_by(|left, right| left.1.total_cmp(&right.1));
        drawn.into_iter().map(|(slide, _)| slide).collect()
    }

    /// True when the key was a slider's.
    pub(in crate::editor) fn key_tool_slider(&mut self, key: &str, back: bool) -> bool {
        let shown = self.shown_slides();
        if key == "tab" {
            self.masks.keyed = neighbour(&shown, self.masks.keyed, back);
            return self.masks.keyed.is_some();
        }
        let Some(slide) = self.masks.keyed.filter(|slide| shown.contains(slide)) else {
            self.masks.keyed = None;
            return false;
        };
        let moved = self
            .slide_value(slide)
            .and_then(|value| nudged(slide, value, key));
        if let Some(value) = moved {
            self.set_mask(slide, value);
        }
        moved.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::heal::SpotField;

    #[test]
    fn arrows_move_a_tool_slider_one_step_and_stop_at_its_ends() {
        assert_eq!(nudged(Slide::Feather, 50.0, "right"), Some(51.0));
        assert_eq!(nudged(Slide::Feather, 0.0, "left"), Some(0.0));
        let exposure = Slide::Local(0).spec();
        assert_eq!(nudged(Slide::Local(0), 0.0, "home"), Some(exposure.min));
        let size = Slide::Spot(SpotField::Size);
        assert_eq!(nudged(size, 2.0, "end"), Some(20.0));
        assert_eq!(nudged(size, 2.0, "a"), None);
    }

    #[test]
    fn a_keyed_slider_of_the_selected_mask_moves_and_one_that_is_hidden_does_not() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_mask(crate::editor::masks::Shape::Linear);
        editor.masks.keyed = Some(Slide::Feather);
        assert!(!editor.key_tool_slider("right", false));
        assert_eq!(editor.masks.keyed, None);

        let track = gpui::Bounds::default();
        editor
            .masks
            .tracks
            .borrow_mut()
            .insert(Slide::Feather, track);
        assert!(editor.key_tool_slider("tab", false));
        assert!(editor.key_tool_slider("right", false));
        assert_eq!(editor.mask_value(Slide::Feather), Some(51.0));

        editor.fold();
        assert!(!editor.key_tool_slider("right", false));
        assert!(!editor.key_tool_slider("tab", false));
        assert_eq!(editor.mask_value(Slide::Feather), Some(51.0));
    }
}
