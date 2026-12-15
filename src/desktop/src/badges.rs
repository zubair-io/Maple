//! What a grid tile shows besides the pixels, as the Apple app's Mac grid draws it
//! (PhotoThumbnailCell's desktop badges, MuiRatingFlags read-only): at the bottom-left,
//! PICK or REJECT, then five stars once the photo is rated.
use gpui::{div, prelude::*, px, AnyElement, FontWeight};
use maple_sidecar::Flag;

use crate::{culling::Culling, icons::icon, theme::Theme};

const STARS: u8 = 5;

/// The flag's word, or `None` when unflagged.
pub fn flag_word(flag: Flag) -> Option<&'static str> {
    match flag {
        Flag::Pick => Some("PICK"),
        Flag::Reject => Some("REJECT"),
        Flag::Unflagged => None,
    }
}

pub fn shows_rating_flags(culling: &Culling) -> bool {
    culling.rating > 0 || culling.flag != Flag::Unflagged
}

pub fn rating_flags(theme: &Theme, culling: &Culling) -> Option<AnyElement> {
    if !shows_rating_flags(culling) {
        return None;
    }
    let flag_colour = if culling.flag == Flag::Pick {
        theme.done
    } else {
        theme.error_text
    };
    let flag = flag_word(culling.flag).map(|word| {
        div()
            .text_size(px(11.0))
            .font_weight(FontWeight::BOLD)
            .text_color(flag_colour)
            .child(word)
    });
    let stars = (culling.rating > 0).then(|| {
        div().flex().gap(px(1.0)).children((1..=STARS).map(|star| {
            if star <= culling.rating {
                icon("star_filled", 14.0, theme.star)
            } else {
                icon("star", 14.0, theme.ink_muted)
            }
        }))
    });
    Some(
        div()
            .absolute()
            .left(px(4.0))
            .bottom(px(4.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .children(flag)
            .children(stars)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_show_only_for_rated_or_flagged_photos() {
        assert!(!shows_rating_flags(&Culling::default()));
        assert!(shows_rating_flags(&Culling {
            rating: 1,
            ..Culling::default()
        }));
        assert!(shows_rating_flags(&Culling {
            flag: Flag::Reject,
            ..Culling::default()
        }));
        assert_eq!(flag_word(Flag::Pick), Some("PICK"));
        assert_eq!(flag_word(Flag::Unflagged), None);
    }
}
