//! What a grid tile shows besides the pixels, as the Transit browse design draws it: at
//! the bottom left a flag for a pick, a star with the rating beside it, or the reject
//! glyph; at the bottom right an amber dot once the photo has edits.
use gpui::{div, prelude::*, px, AnyElement, FontWeight};
use maple_sidecar::Flag;

use crate::{
    culling::Culling,
    icons::icon,
    theme::{self, Theme},
};

const GLYPH: f32 = 14.0;
const DOT: f32 = 6.0;

#[derive(Debug, PartialEq, Eq)]
pub struct Marks {
    pub flag: Option<&'static str>,
    pub rating: Option<u8>,
    pub edited: bool,
}

/// A rejected photo shows the reject glyph alone, as the design's dimmed tiles do.
pub fn marks_of(culling: &Culling) -> Marks {
    let rejected = culling.flag == Flag::Reject;
    Marks {
        flag: match culling.flag {
            Flag::Pick => Some("flag"),
            Flag::Reject => Some("block"),
            Flag::Unflagged => None,
        },
        rating: (culling.rating > 0 && !rejected).then_some(culling.rating),
        edited: culling.edited,
    }
}

pub fn marks(theme: &Theme, culling: &Culling) -> Vec<AnyElement> {
    let shown = marks_of(culling);
    let label = theme::type_role("label");
    let inset = theme::space(1);
    let culled = (shown.flag.is_some() || shown.rating.is_some()).then(|| {
        div()
            .absolute()
            .left(px(inset))
            .bottom(px(inset))
            .flex()
            .items_center()
            .gap(px(theme::space(0)))
            .children(shown.flag.map(|glyph| icon(glyph, GLYPH, theme.ink)))
            .children(shown.rating.map(|rating| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .text_size(px(f32::from(label.size)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.ink)
                    .child(icon("star", GLYPH, theme.ink))
                    .child(rating.to_string())
            }))
            .into_any_element()
    });
    let edited = shown.edited.then(|| {
        div()
            .absolute()
            .right(px(inset))
            .bottom(px(inset + (GLYPH - DOT) / 2.0))
            .size(px(DOT))
            .rounded_full()
            .bg(theme.changed)
            .into_any_element()
    });
    culled.into_iter().chain(edited).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_marks_picks_ratings_rejects_and_edits() {
        assert_eq!(
            marks_of(&Culling::default()),
            Marks {
                flag: None,
                rating: None,
                edited: false
            }
        );
        let pick = marks_of(&Culling {
            flag: Flag::Pick,
            rating: 3,
            edited: true,
            ..Culling::default()
        });
        assert_eq!(
            pick,
            Marks {
                flag: Some("flag"),
                rating: Some(3),
                edited: true
            }
        );
        let reject = marks_of(&Culling {
            flag: Flag::Reject,
            rating: 2,
            ..Culling::default()
        });
        assert_eq!((reject.flag, reject.rating), (Some("block"), None));
    }
}
