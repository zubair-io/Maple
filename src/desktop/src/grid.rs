//! The virtualised photo grid.
use std::{ops::Range, time::Instant};

use gpui::{
    accesskit::Role, div, img, point, prelude::*, px, uniform_list, AnyElement, ClickEvent,
    Context, ImageSource, MouseButton, MouseDownEvent, ObjectFit, ScrollEvent, Window,
};

use crate::{
    app::{free, Browser, Mode},
    badges, culling,
    grid_groups::{strips, Placed, Strip, GUTTER, HEADER},
    icons::icon,
    selection::Extend,
    sidebar::SIDEBAR_WIDTH,
    tiles::Tile,
};

/// The narrowest a tile may be. The Transit browse design puts five square-cornered
/// tiles, 2 pt apart, across its 1512 pt window at the medium size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileSize {
    Small,
    Medium,
    Large,
}

impl TileSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn edge(self) -> u32 {
        match self {
            Self::Small => 128,
            Self::Medium => 200,
            Self::Large => 240,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    pub fn stepped(self, larger: bool) -> Self {
        match (self, larger) {
            (Self::Small, true) | (Self::Large, false) => Self::Medium,
            (_, true) => Self::Large,
            (_, false) => Self::Small,
        }
    }

    /// The size a saved edge stands for; an edge between two sizes is the nearer one.
    pub fn of(edge: Option<u32>) -> Self {
        match edge {
            Some(edge) if edge <= 150 => Self::Small,
            Some(edge) if edge >= 220 => Self::Large,
            _ => Self::Medium,
        }
    }
}
const GAP: f32 = 2.0;
const PADDING: f32 = crate::title_row::MARGIN;
const REJECTED_OPACITY: f32 = 0.32;
const CHECK: f32 = 20.0;
/// How far past the window's edges rows are built, so a fast scroll finds them drawn.
const OVERDRAW: f32 = 400.0;
pub struct Layout {
    pub columns: usize,
    pub tile: f32,
    pub gap: f32,
}

/// As many columns of at least the tile size as fit, each stretched to fill the row.
pub fn layout(width: f32, size: TileSize) -> Layout {
    let floor = size.edge() as f32;
    let columns = (((width + GAP) / (floor + GAP)).floor() as usize).max(1);
    let tile = ((width - GAP * (columns - 1) as f32) / columns as f32).floor();
    Layout {
        columns,
        tile,
        gap: GAP,
    }
}

impl Browser {
    pub(crate) fn grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let beside = if self.inspecting() {
            crate::inspect::WIDTH
        } else if self.sidebar_shown(window) {
            SIDEBAR_WIDTH
        } else {
            0.0
        };
        let gutter = self.day_gutter(window);
        self.day_gutter_shown = gutter;
        let gutter_width = if gutter { GUTTER } else { 0.0 };
        let width = f32::from(window.viewport_size().width) - beside - PADDING * 2.0 - gutter_width;
        let listing = self.grid_menu.list;
        let Layout { columns, tile, gap } = if listing {
            Layout {
                columns: 1,
                tile: 0.0,
                gap: 0.0,
            }
        } else {
            layout(width, self.tile_size)
        };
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
        let count = self.shown.len();
        let row = if listing {
            crate::list::ROW
        } else {
            tile + gap
        };
        let header = if listing { row } else { HEADER };
        let placed = strips(
            &self.grid_menu.arranging.sections,
            count,
            columns,
            row,
            header,
            gutter,
        );
        self.row_height = row;
        let pane = div()
            .id("grid-pane")
            .role(Role::ListBox)
            .aria_label(format!("{count} photos"))
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .px(px(PADDING))
            .pt(px(crate::theme::space(1)))
            .bg(self.theme.base)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                this.scrolled(event, window, cx)
            }));
        if listing {
            let strips = placed.len();
            return pane
                .flex()
                .flex_col()
                .child(self.list_header(cx))
                .child(
                    uniform_list(
                        "grid",
                        strips,
                        cx.processor(move |this, rows: Range<usize>, window, cx| {
                            this.list_rows(&placed[rows], window, cx)
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .top(px(stretch)),
                )
                .into_any_element();
        }
        let handle = self.scroll.0.borrow().base_handle.clone();
        let seen = f32::from(handle.bounds().size.height);
        let viewport = if seen > 0.0 {
            seen
        } else {
            f32::from(window.viewport_size().height)
        };
        let top = -f32::from(handle.offset().y);
        let total = placed.last().map_or(0.0, |last| last.top + last.height);
        let from = placed.partition_point(|strip| strip.top + strip.height < top - OVERDRAW);
        let to = placed.partition_point(|strip| strip.top < top + viewport + OVERDRAW);
        let built = self.rows(&placed[from..to], tile, gap, gutter_width, window, cx);
        pane.child(
            div()
                .id("grid")
                .track_scroll(&handle)
                .overflow_y_scroll()
                .size_full()
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(total))
                        .top(px(stretch))
                        .children(built),
                ),
        )
        .into_any_element()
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

    pub(crate) fn drive_bench(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn photo_clicked(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.select_mode {
            let extend = if event.modifiers().shift {
                Extend::Range
            } else {
                Extend::Toggle
            };
            let shown = self.shown.clone();
            self.selection.mark(index, extend, &shown);
            cx.notify();
            return;
        }
        if self.inspecting() && event.click_count() < 2 {
            self.inspect_click(index, event.modifiers(), window, cx);
            return;
        }
        self.choose(index, Extend::Replace, window, cx);
        self.show(Mode::Preview, cx);
    }

    fn rows(
        &mut self,
        placed: &[Placed],
        tile: f32,
        gap: f32,
        gutter: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let photos = |placed: &Placed| match &placed.strip {
            Strip::Photos(range) => Some(range.clone()),
            Strip::Header(_) => None,
        };
        let first = placed
            .iter()
            .find_map(photos)
            .map_or(0, |range| range.start);
        let last = placed
            .iter()
            .rev()
            .find_map(photos)
            .map_or(first, |range| range.end);
        let visible = first..last;
        let page = visible.len().max(self.columns);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(visible.clone(), page, &self.shown);
            free(window, evicted);
        }
        self.frame_visible = visible.len();
        self.frame_blank = 0;
        self.frame_failed = 0;
        let built: Vec<AnyElement> = placed
            .iter()
            .map(|placed| {
                let strip = div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(placed.top))
                    .h(px(placed.height));
                match &placed.strip {
                    Strip::Header(section) if gutter > 0.0 => {
                        strip.child(self.gutter_label(*section, cx))
                    }
                    Strip::Header(section) => strip.child(self.group_header(*section, cx)),
                    Strip::Photos(range) => {
                        let cells: Vec<AnyElement> = range
                            .clone()
                            .map(|position| self.cell(position, tile, window, cx))
                            .collect();
                        strip.pl(px(gutter)).flex().gap(px(gap)).children(cells)
                    }
                }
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
        position: usize,
        tile: f32,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let index = self.shown[position];
        let theme = &self.theme;
        let (empty_bg, ink_muted) = (theme.float, theme.ink_muted);
        let placeholder = || {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("photo", 16.0, ink_muted))
                .into_any_element()
        };
        let culling = self.culling.get(index).cloned().unwrap_or_default();
        let marks = badges::marks(theme, &culling);
        let rejected = culling.flag == maple_sidecar::Flag::Reject;
        let selected = self.selection.contains(index);
        let checking = self.select_mode || self.inspecting();
        let marker = theme.marker;
        let ring = (checking && selected)
            .then(|| div().absolute().inset_0().border_2().border_color(marker));
        let checkmark = (checking && (selected || self.select_mode)).then(|| {
            div()
                .absolute()
                .top(px(crate::theme::space(1)))
                .left(px(crate::theme::space(1)))
                .size(px(CHECK))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .map(|disc| {
                    if selected {
                        disc.bg(marker).child(icon("check", 14.0, gpui::white()))
                    } else {
                        disc.bg(gpui::black().opacity(0.45))
                            .border_1()
                            .border_color(gpui::white().opacity(0.9))
                    }
                })
        });
        let name = self.photos[index].name.clone();
        let spoken = culling::spoken(&name, self.culling.get(index));
        let content: AnyElement = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
            Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            Some(Tile::Failed) => {
                self.frame_failed += 1;
                placeholder()
            }
            Some(Tile::Pending) | None => {
                self.frame_blank += 1;
                placeholder()
            }
        };
        div()
            .id(index)
            .role(Role::ListBoxOption)
            .aria_label(spoken)
            .aria_selected(selected)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .size(px(tile))
            .flex_none()
            .relative()
            .overflow_hidden()
            .rounded(px(crate::theme::radius("photo")))
            .bg(empty_bg)
            .cursor_pointer()
            // A click opens the photo; in multi-select mode it checks it, and beside the
            // Inspect panel it selects it, with a double-click to open.
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.photo_clicked(index, event, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_context_menu(index, event, cx);
                }),
            )
            .on_drag(self.dragged(index), |dragged, grabbed, _, cx| {
                cx.new(|_| dragged.picked_up_at(grabbed))
            })
            .external_drag_payload({
                let browser = cx.entity().downgrade();
                move |dragged: &crate::photo_moving::DraggedPhoto, _, cx| {
                    browser.upgrade()?.read(cx).drag_payload(dragged)
                }
            })
            .child(
                div()
                    .size_full()
                    .when(rejected, |photo| photo.opacity(REJECTED_OPACITY))
                    .child(content),
            )
            .children(marks)
            .children(ring)
            .children(checkmark)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{layout, TileSize};

    #[test]
    fn the_size_keys_stop_at_the_smallest_and_largest_tiles() {
        assert_eq!(TileSize::Small.stepped(true), TileSize::Medium);
        assert_eq!(TileSize::Medium.stepped(true), TileSize::Large);
        assert_eq!(TileSize::Large.stepped(true), TileSize::Large);
        assert_eq!(TileSize::Medium.stepped(false), TileSize::Small);
        assert_eq!(TileSize::Small.stepped(false), TileSize::Small);
    }

    #[test]
    fn the_design_window_holds_five_medium_columns() {
        let design_window = layout(1512.0 - 320.0 - 64.0, TileSize::Medium);
        assert_eq!(design_window.columns, 5);
        assert!((design_window.tile - 224.0).abs() < 1.0);
        assert_eq!(layout(200.0, TileSize::Medium).columns, 1);
        assert_eq!(layout(100.0, TileSize::Medium).columns, 1);
    }

    #[test]
    fn a_smaller_tile_fits_more_columns_and_a_saved_edge_finds_its_size() {
        let columns = TileSize::ALL.map(|size| layout(1044.0, size).columns);
        assert_eq!(columns, [8, 5, 4]);
        assert_eq!(TileSize::of(None), TileSize::Medium);
        for size in TileSize::ALL {
            assert_eq!(TileSize::of(Some(size.edge())), size);
        }
    }
}
