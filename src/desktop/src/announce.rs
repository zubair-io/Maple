//! What a screen reader is told when work finishes with nothing on screen to read it
//! from, as the WinUI app's polite live regions did: one status line whose name changes.
use gpui::{accesskit, div, prelude::*, px, AnyElement, SharedString};
use maple_sidecar::Flag;

use crate::{app::Browser, culling::Change};

pub(crate) fn photos(count: usize) -> String {
    match count {
        1 => "1 photo".to_owned(),
        many => format!("{many} photos"),
    }
}

pub(crate) fn culled(change: Change, count: usize) -> String {
    let what = match change {
        Change::Rating(0) => "Rating cleared".to_owned(),
        Change::Rating(1) => "Rated 1 star".to_owned(),
        Change::Rating(stars) => format!("Rated {stars} stars"),
        Change::Flag(Flag::Pick) => "Flagged as pick".to_owned(),
        Change::Flag(Flag::Reject) => "Flagged as reject".to_owned(),
        Change::Flag(Flag::Unflagged) => "Flag cleared".to_owned(),
        Change::Label(Some(label)) => format!("Labelled {}", label.word()),
        Change::Label(None) => "Label cleared".to_owned(),
    };
    match count {
        1 => what,
        many => format!("{what}, {}", photos(many)),
    }
}

/// `done` of the photos went through and `failed` did not.
pub(crate) fn finished(verb: &str, done: usize, failed: usize) -> String {
    match failed {
        0 => format!("{verb} {}", photos(done)),
        _ => format!("{verb} {}, {failed} failed", photos(done)),
    }
}

impl Browser {
    pub(crate) fn announce(&mut self, said: impl Into<SharedString>) {
        self.grid_menu.said = said.into();
    }

    pub(crate) fn announcements(&self) -> AnyElement {
        div()
            .id("announcements")
            .role(accesskit::Role::Status)
            .aria_live(accesskit::Live::Polite)
            .aria_label(self.grid_menu.said.clone())
            .absolute()
            .size(px(1.0))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use maple_sidecar::ColorLabel;

    #[test]
    fn a_culling_change_is_said_with_how_many_photos_took_it() {
        assert_eq!(culled(Change::Rating(3), 1), "Rated 3 stars");
        assert_eq!(culled(Change::Rating(1), 2), "Rated 1 star, 2 photos");
        assert_eq!(culled(Change::Rating(0), 1), "Rating cleared");
        assert_eq!(culled(Change::Flag(Flag::Reject), 1), "Flagged as reject");
        assert_eq!(
            culled(Change::Label(Some(ColorLabel::Red)), 4),
            format!("Labelled {}, 4 photos", ColorLabel::Red.word())
        );
    }

    #[test]
    fn a_finished_batch_says_what_failed() {
        assert_eq!(finished("Exported", 1, 0), "Exported 1 photo");
        assert_eq!(
            finished("Pasted settings to", 3, 2),
            "Pasted settings to 3 photos, 2 failed"
        );
    }
}
