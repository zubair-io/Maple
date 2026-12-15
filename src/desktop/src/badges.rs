//! What a grid tile shows about its photo besides the pixels: stars, the flag and the
//! colour label on an over-photo plate, and Airport's amber dot when it has edits.
use gpui::{div, prelude::*, px, AnyElement};
use maple_sidecar::Flag;

use crate::{culling::Culling, theme::Theme};

const DOT: f32 = 8.0;

/// The plate's text, or `None` when there is nothing to say.
pub fn plate_text(culling: &Culling) -> Option<String> {
    let stars = (culling.rating > 0).then(|| "★".repeat(usize::from(culling.rating)));
    let flag = match culling.flag {
        Flag::Pick => Some("Pick".to_owned()),
        Flag::Reject => Some("Rejected".to_owned()),
        Flag::Unflagged => None,
    };
    let label = culling.label.map(|label| label.adobe_word().to_owned());
    let parts: Vec<String> = [stars, flag, label].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub fn overlay(theme: &Theme, culling: &Culling) -> Vec<AnyElement> {
    let plate = plate_text(culling).map(|text| {
        div()
            .absolute()
            .left(px(6.0))
            .bottom(px(6.0))
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(theme.plate)
            .border_1()
            .border_color(theme.plate_edge)
            .text_color(theme.plate_ink)
            .text_size(px(12.0))
            .child(text)
            .into_any_element()
    });
    let edited = culling.edited.then(|| {
        div()
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .size(px(DOT))
            .rounded_full()
            .bg(theme.changed)
            .into_any_element()
    });
    plate.into_iter().chain(edited).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use maple_sidecar::ColorLabel;

    #[test]
    fn the_plate_lists_stars_flag_and_label_and_is_absent_when_unset() {
        assert_eq!(plate_text(&Culling::default()), None);
        let culling = Culling {
            rating: 3,
            flag: Flag::Pick,
            label: Some(ColorLabel::Green),
            edited: false,
        };
        assert_eq!(plate_text(&culling).as_deref(), Some("★★★ · Pick · Green"));
    }
}
