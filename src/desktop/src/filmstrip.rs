//! The filmstrip in the bar at the foot of the full-screen photo, as Transit 5.4 draws
//! it: dimmed frames, the current one larger, at full strength and outlined.
use std::ops::Range;

use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, ObjectFit,
    SharedString, Window,
};

use crate::{
    app::{free, Browser},
    preview_bar::Tier,
    selection::Extend,
    tiles::Tile,
};

const GAP: f32 = 4.0;
const DIMMED: f32 = 0.72;
const OUTLINE: f32 = 2.0;

/// How many frames fit `room`, one of them the wider current frame.
pub fn capacity(room: f32, tier: Tier) -> usize {
    let (frame, current) = tier.frames();
    1 + ((room - current.0) / (frame.0 + GAP)).max(0.0) as usize
}

/// The positions the strip shows: `capacity` of them around the current one, kept inside
/// the folder at both ends.
pub fn window(count: usize, current: usize, capacity: usize) -> Range<usize> {
    let length = capacity.min(count);
    let start = current
        .saturating_sub(length / 2)
        .min(count.saturating_sub(length));
    start..start + length
}

impl Browser {
    pub(crate) fn filmstrip(
        &mut self,
        tier: Tier,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let cursor = self.selection.cursor()?;
        let current = self.position_of(cursor)?;
        let fits = capacity(tier.strip_room(width), tier);
        let shown = self::window(self.shown.len(), current, fits);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(shown.clone(), shown.len().max(1), &self.shown);
            free(window, evicted);
        }
        let (frame, current_frame) = tier.frames();
        let outline = self.theme.plate_ink;
        let thumbs: Vec<AnyElement> = shown
            .map(|position| {
                let index = self.shown[position];
                let name = self.photos[index].name.clone();
                let here = position == current;
                let (wide, tall) = if here { current_frame } else { frame };
                let image = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
                    Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    _ => div().into_any_element(),
                };
                div()
                    .id(SharedString::from(format!("filmstrip:{index}")))
                    .role(Role::ListBoxOption)
                    .aria_label(name)
                    .aria_selected(here)
                    .relative()
                    .w(px(wide))
                    .h(px(tall))
                    .flex_none()
                    .overflow_hidden()
                    .bg(self.theme.photo)
                    .when(!here, |frame| frame.opacity(DIMMED))
                    .cursor_pointer()
                    .occlude()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(index, Extend::Replace, window, cx);
                    }))
                    .child(image)
                    .when(here, |frame| {
                        frame.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border(px(OUTLINE))
                                .border_color(outline),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id("filmstrip")
                .role(Role::ListBox)
                .aria_label("Photos in this folder")
                .flex_none()
                .flex()
                .items_end()
                .gap(px(GAP))
                .children(thumbs)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{capacity, window};
    use crate::preview_bar::Tier;

    #[test]
    fn the_strip_keeps_the_current_photo_in_view_and_stays_inside_the_folder() {
        assert_eq!(window(20, 2, 13), 0..13);
        assert_eq!(window(20, 10, 13), 4..17);
        assert_eq!(window(20, 19, 13), 7..20);
        assert_eq!(window(3, 1, 13), 0..3);
        assert_eq!(window(0, 0, 13), 0..0);
    }

    #[test]
    fn the_design_window_fits_eight_photos() {
        assert_eq!(capacity(Tier::Wide.strip_room(1512.0), Tier::Wide), 8);
        assert_eq!(capacity(Tier::Narrow.strip_room(200.0), Tier::Narrow), 1);
    }
}
