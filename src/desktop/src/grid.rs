//! The virtualised photo grid.
use std::{ops::Range, time::Instant};

use gpui::{
    accesskit::Role, div, img, point, prelude::*, px, uniform_list, AnyElement, ClickEvent,
    Context, ImageSource, ObjectFit, ScrollEvent, Window,
};

use crate::{
    app::{free, Browser, Mode},
    badges, culling,
    preview::PREVIEW_PANE_WIDTH,
    selection::Extend,
    theme,
    tiles::Tile,
};

pub struct Layout {
    pub columns: usize,
    pub tile: f32,
    pub gap: f32,
}

/// As many `grid_column`-wide columns as fit, each stretched to fill the row.
pub fn layout(width: f32) -> Layout {
    let column = theme::panorama("grid_column");
    let gap = theme::panorama("grid_gap");
    let columns = (((width + gap) / (column + gap)).floor() as usize).max(1);
    let tile = ((width - gap * (columns - 1) as f32) / columns as f32).floor();
    Layout { columns, tile, gap }
}

impl Browser {
    pub(crate) fn grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - PREVIEW_PANE_WIDTH;
        let Layout { columns, tile, gap } = layout(width);
        self.columns = columns;
        self.drive_bench(window, cx);
        let now = Instant::now();
        let gliding = self.glide_frame(now);
        let flinging = self.fling_frame(now);
        if self.elastic.tick(now) || gliding || flinging {
            window.request_animation_frame();
        }
        let stretch = self
            .elastic
            .displacement(f32::from(window.viewport_size().height));
        let rows = self.photos.len().div_ceil(columns);
        let count = self.photos.len();
        div()
            .id("grid-pane")
            .role(Role::ListBox)
            .aria_label(format!("{count} photos"))
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(self.theme.base)
            .on_scroll(
                cx.listener(|this, event: &ScrollEvent, window, cx| {
                    this.scrolled(event, window, cx)
                }),
            )
            .child(
                uniform_list(
                    "grid",
                    rows,
                    cx.processor(move |this, rows: Range<usize>, window, cx| {
                        this.rows(rows, columns, tile, gap, window, cx)
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full()
                .relative()
                .top(px(stretch)),
            )
    }

    /// Runs after the list has applied the event, so the offset it reads is
    /// the unclamped one: trackpad deltas go to the edge stretch, wheel
    /// notches are taken back and replayed as a glide.
    fn scrolled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let offset = handle.offset();
        let max = f32::from(handle.max_offset().y);
        let kept = if event.delta.precise() {
            self.glide.cancel();
            let moved = f32::from(event.delta.pixel_delta(window.line_height()).y);
            self.fling.touch(event.touch_phase, moved, Instant::now());
            self.elastic
                .scroll(f32::from(offset.y), max, event.touch_phase)
        } else {
            self.fling.cancel();
            let notch = f32::from(event.delta.pixel_delta(window.line_height()).y);
            let before = f32::from(offset.y) - notch;
            self.glide.wheel(before, notch, max);
            before.clamp(-max.max(0.0), 0.0)
        };
        handle.set_offset(point(offset.x, px(kept)));
        cx.notify();
    }

    /// Moves the list by this frame's share of a trackpad flick; reaching an
    /// edge hands the remaining speed to the edge bounce and ends the glide.
    fn fling_frame(&mut self, now: Instant) -> bool {
        let Some(step) = self.fling.tick(now) else {
            return false;
        };
        let handle = self.scroll.0.borrow().base_handle.clone();
        let offset = handle.offset();
        let max = f32::from(handle.max_offset().y);
        let reached = f32::from(offset.y) + step;
        let kept = self.elastic.scroll(reached, max, gpui::TouchPhase::Moved);
        if kept != reached {
            self.fling.cancel();
        }
        handle.set_offset(point(offset.x, px(kept)));
        true
    }

    fn glide_frame(&mut self, now: Instant) -> bool {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let offset = handle.offset();
        let Some(next) = self.glide.tick(f32::from(offset.y), now) else {
            return false;
        };
        handle.set_offset(point(offset.x, px(next)));
        true
    }

    fn drive_bench(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (visible, blank, failed) = (self.frame_visible, self.frame_blank, self.frame_failed);
        let empty_folder = self.folder.is_some() && self.photos.is_empty();
        let Some(probe) = self.probe.as_mut() else {
            return;
        };
        if probe.is_done() {
            return;
        }
        let distance = probe.frame(visible, blank, failed, empty_folder);
        if probe.is_done() {
            self.finish_bench(cx);
            return;
        }
        if probe.is_scrolling() {
            let handle = self.scroll.0.borrow().base_handle.clone();
            let max = f32::from(handle.max_offset().y);
            let next = (-f32::from(handle.offset().y) + distance).min(max);
            handle.set_offset(point(px(0.0), px(-next)));
            if next >= max {
                probe.reached_end();
            }
        }
        window.request_animation_frame();
    }

    fn finish_bench(&mut self, cx: &mut Context<Self>) {
        let Some(probe) = self.probe.as_ref() else {
            return;
        };
        let (produced, held) = self
            .tiles
            .as_ref()
            .map_or((0, 0), |tiles| (tiles.produced(), tiles.held_bytes()));
        let row = probe.row(self.photos.len(), produced, held);
        let written = serde_json::to_string_pretty(&row)
            .map_err(|error| error.to_string())
            .and_then(|json| std::fs::write(&probe.out, json).map_err(|error| error.to_string()));
        if let Err(error) = written {
            eprintln!(
                "maple-desktop: could not write {}: {error}",
                probe.out.display()
            );
        }
        cx.quit();
    }

    fn rows(
        &mut self,
        rows: Range<usize>,
        columns: usize,
        tile: f32,
        gap: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = self.photos.len();
        let visible = (rows.start * columns).min(count)..(rows.end * columns).min(count);
        let page = visible.len().max(columns);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(visible.clone(), page, count);
            free(window, evicted);
        }
        self.frame_visible = visible.len();
        self.frame_blank = 0;
        self.frame_failed = 0;
        let built: Vec<AnyElement> = rows
            .map(|row| {
                let cells: Vec<AnyElement> = (row * columns..((row + 1) * columns).min(count))
                    .map(|index| self.cell(index, tile, window, cx))
                    .collect();
                div()
                    .flex()
                    .gap(px(gap))
                    .pb(px(gap))
                    .children(cells)
                    .into_any_element()
            })
            .collect();
        if let Some(probe) = self.probe.as_mut() {
            probe.view_built(self.frame_started.elapsed());
        }
        built
    }

    fn cell(
        &mut self,
        index: usize,
        tile: f32,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let (photo_bg, selected_border, ink_muted) = (theme.photo, theme.marker, theme.ink_muted);
        let culling = self.culling.get(index).cloned().unwrap_or_default();
        let rejected = culling.flag == maple_sidecar::Flag::Reject;
        let badges = badges::overlay(theme, &culling);
        let selected = self.selection.contains(index);
        let name = self.photos[index].name.clone();
        let spoken = culling::spoken(&name, self.culling.get(index));
        let content: AnyElement = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
            Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some(Tile::Failed) => {
                self.frame_failed += 1;
                div()
                    .p(px(theme::space(1)))
                    .text_size(px(13.0))
                    .text_color(ink_muted)
                    .child(format!("{name}\nNo preview"))
                    .into_any_element()
            }
            Some(Tile::Pending) | None => {
                self.frame_blank += 1;
                div().into_any_element()
            }
        };
        div()
            .id(index)
            .role(Role::ListBoxOption)
            .aria_label(spoken)
            .aria_selected(selected)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.photos.len())
            .size(px(tile))
            .flex_none()
            .relative()
            .overflow_hidden()
            .bg(photo_bg)
            .when(selected, |cell| {
                cell.border_2().border_color(selected_border)
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let modifiers = event.modifiers();
                let extend = if modifiers.shift {
                    Extend::Range
                } else if modifiers.secondary(cx) {
                    Extend::Toggle
                } else {
                    Extend::Replace
                };
                this.choose(index, extend, window, cx);
                if event.click_count() == 2 && extend == Extend::Replace {
                    this.show(Mode::Preview, cx);
                }
            }))
            .child(
                div()
                    .size_full()
                    .when(rejected, |photo| photo.opacity(0.4))
                    .child(content),
            )
            .children(badges)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::layout;

    #[test]
    fn columns_fill_the_width_at_the_airport_column_size() {
        let fitted = layout(1000.0);
        assert_eq!(fitted.columns, 5);
        assert!(fitted.tile >= 166.0);
        assert_eq!(layout(100.0).columns, 1);
    }
}
