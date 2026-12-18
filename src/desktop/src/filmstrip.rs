//! The filmstrip along the foot of the full-screen photo, as the Airport design draws
//! it: centred, the current photo half as wide again and underlined in maple.
use std::ops::Range;

use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, ImageSource, ObjectFit,
    SharedString, Window,
};

use crate::{
    app::{free, Browser},
    preview::floating,
    selection::Extend,
    theme,
    tiles::Tile,
};

const THUMB: (f32, f32) = (68.0, 60.0);
const CURRENT_WIDTH: f32 = THUMB.0 * 1.5;
const GAP: f32 = 2.0;
const PADDING: f32 = 6.0;
const UNDERLINE: f32 = 2.0;
const INSET: f32 = 16.0;
/// How much of the window's width the strip may take.
const REACH: f32 = 0.6;

/// How many thumbnails fit a strip in a window `width` wide.
pub fn capacity(width: f32) -> usize {
    let room = width * REACH - PADDING * 2.0 - CURRENT_WIDTH;
    1 + (room / (THUMB.0 + GAP)).max(0.0) as usize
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let cursor = self.selection.cursor()?;
        let current = self.position_of(cursor)?;
        let fits = capacity(f32::from(window.viewport_size().width));
        let shown = self::window(self.shown.len(), current, fits);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(shown.clone(), shown.len().max(1), &self.shown);
            free(window, evicted);
        }
        let marker = self.theme.marker;
        let thumbs: Vec<AnyElement> = shown
            .map(|position| {
                let index = self.shown[position];
                let name = self.photos[index].name.clone();
                let here = position == current;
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
                    .w(px(if here { CURRENT_WIDTH } else { THUMB.0 }))
                    .h(px(THUMB.1))
                    .flex_none()
                    .overflow_hidden()
                    .bg(self.theme.base)
                    .border_b(px(UNDERLINE))
                    .border_color(if here {
                        marker
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(index, Extend::Replace, window, cx);
                    }))
                    .child(image)
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(INSET))
                .flex()
                .justify_center()
                .child(
                    floating(div().id("filmstrip"), &self.theme)
                        .role(Role::ListBox)
                        .aria_label("Photos in this folder")
                        .p(px(PADDING))
                        .flex()
                        .gap(px(GAP))
                        .rounded(px(theme::radius("panel")))
                        .children(thumbs),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{capacity, window};

    #[test]
    fn the_strip_keeps_the_current_photo_in_view_and_stays_inside_the_folder() {
        assert_eq!(window(20, 2, 13), 0..13);
        assert_eq!(window(20, 10, 13), 4..17);
        assert_eq!(window(20, 19, 13), 7..20);
        assert_eq!(window(3, 1, 13), 0..3);
        assert_eq!(window(0, 0, 13), 0..0);
    }

    #[test]
    fn the_design_window_fits_a_dozen_photos() {
        assert_eq!(capacity(1512.0), 12);
        assert_eq!(capacity(200.0), 1);
    }
}
