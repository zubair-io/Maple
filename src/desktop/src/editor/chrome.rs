//! The editor's right-hand controls in the Transit design: the adjustments panel and,
//! beside it, the tool rail with Light, Color, Effects, Detail, Crop and More, which lists
//! the other tools. Both start a little above the window's middle; in a narrow window the
//! rail runs along the bottom with the panel over it.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, Anchor, AnchoredPositionMode,
    AnyElement, BoxShadow, Context, Div, FontWeight, Stateful, Window,
};
use maple_sidecar::controls::Group;

use super::{group_name, header::header_bottom, Editor, GROUPS};
use crate::{
    app::{Browser, Mode},
    icons::icon,
    theme::{editor, space, Theme},
    title_menu::TitleMenu,
};

pub(super) const PANEL_WIDTH: f32 = 298.0;
const PANEL_MAX_HEIGHT: f32 = 560.0;
const PLATE_RADIUS: f32 = 5.0;
const RAIL_WIDTH: f32 = 72.0;
const RAIL_PADDING: f32 = 4.0;
const RAIL_INSET: f32 = 14.0;
const RAIL_ITEM: f32 = 58.0;
const RAIL_GLYPH: f32 = 18.0;
const RAIL_LABEL: f32 = 12.0;
/// Over a rail along the foot the panel scrolls, so the photo stays in view above it.
const ROW_PANEL_MAX_HEIGHT: f32 = 240.0;
const ROW_MAX_WIDTH: f32 = 440.0;
/// How far above the middle of the window the panel and the rail start.
const RISE: f32 = 149.0;
/// Narrower than this, the rail is a row along the window's foot.
const ROW_BELOW: f32 = 760.0;

/// How far the controls reach in from the window's right edge.
pub(super) fn controls_width() -> f32 {
    RAIL_INSET + RAIL_WIDTH + editor("chrome_gap") + PANEL_WIDTH
}

/// Whether the rail lies along the foot of an editor `width` points wide.
pub(super) fn rail_is_row(width: f32) -> bool {
    width < ROW_BELOW
}

/// Where the rail starts as a row, above the path line at the window's foot.
const ROW_BOTTOM: f32 = crate::breadcrumb::HEIGHT + 8.0;

/// How far up from the window's foot the rail reaches as a row, with the gap over it.
pub(super) fn row_height() -> f32 {
    ROW_BOTTOM + RAIL_ITEM + 2.0 * RAIL_PADDING + editor("chrome_gap")
}

/// The top and the most height of something `wanted` points tall in the side column.
fn side_column(height: f32, wanted: f32) -> (f32, f32) {
    let clear = header_bottom() + space(1);
    let foot = height - crate::breadcrumb::HEIGHT - space(1);
    let top = (height / 2.0 - RISE).min(foot - wanted).max(clear);
    (top, (foot - top).max(0.0))
}

/// The dark plate the editor's controls sit on.
pub(super) fn floating_plate(element: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    element
        .occlude()
        .bg(theme.side.opacity(0.92))
        .rounded(px(PLATE_RADIUS))
        .shadow(vec![BoxShadow {
            color: gpui::black().opacity(0.2),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(10.0),
            spread_radius: px(0.0),
            inset: false,
        }])
}

/// What More lists: the tools the rail has no room for.
#[derive(Clone, Copy, PartialEq)]
enum Extra {
    Group(Group),
    Mask,
    Heal,
}

impl Extra {
    fn label(self) -> &'static str {
        match self {
            Self::Group(group) => group_name(group),
            Self::Mask => "Mask",
            Self::Heal => "Heal",
        }
    }
}

fn rail_glyph(group: Group) -> &'static str {
    match group {
        Group::Color => "droplet",
        Group::Effects => "spark",
        Group::Detail => "crosshair",
        _ => "light_mode",
    }
}

impl Editor {
    fn extras(&self) -> Vec<Extra> {
        [
            Some(Extra::Group(Group::Curve)),
            Some(Extra::Group(Group::Film)),
            self.lens_corrections().then_some(Extra::Group(Group::Lens)),
            Some(Extra::Group(Group::Geometry)),
            Some(Extra::Mask),
            self.can_heal().then_some(Extra::Heal),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn shows_group(&self, group: Group) -> bool {
        !self.cropping() && !self.masking() && !self.healing() && self.group == group
    }

    fn shows_extra(&self, extra: Extra) -> bool {
        match extra {
            Extra::Group(group) => self.shows_group(group),
            Extra::Mask => self.masking(),
            Extra::Heal => self.healing(),
        }
    }

    fn extra_edited(&self, extra: Extra) -> bool {
        match extra {
            Extra::Group(group) => self.edited_in(group) > 0,
            Extra::Mask => !self.mask_layers().is_empty(),
            Extra::Heal => !self.spots().is_empty(),
        }
    }
}

impl Browser {
    /// The panel and the rail over an editor of that size, in points. A slider being
    /// dragged leaves only itself.
    pub(super) fn editor_controls(
        &self,
        (width, height): (f32, f32),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = self.editor.as_ref();
        let dragging = state.is_some_and(|editor| editor.dragged_row().is_some());
        let row = rail_is_row(width);
        let panel = state.filter(|editor| !editor.folded).map(|_| {
            let panel = self.editor_panel(cx).absolute();
            if row {
                let clear = header_bottom() + space(1);
                panel
                    .bottom(px(row_height()))
                    .left(px(((width - ROW_MAX_WIDTH) / 2.0).max(RAIL_INSET)))
                    .w(px(ROW_MAX_WIDTH.min(width - 2.0 * RAIL_INSET)))
                    .max_h(px(ROW_PANEL_MAX_HEIGHT.min(height - row_height() - clear)))
            } else {
                let (top, room) = side_column(height, 0.0);
                panel
                    .top(px(top))
                    .right(px(RAIL_INSET + RAIL_WIDTH + editor("chrome_gap")))
                    .w(px(PANEL_WIDTH))
                    .max_h(px(PANEL_MAX_HEIGHT.min(room)))
            }
        });
        let rail = self.tool_rail(row, cx).absolute();
        let rail = if row {
            rail.bottom(px(ROW_BOTTOM))
                .left(px(((width - ROW_MAX_WIDTH) / 2.0).max(RAIL_INSET)))
                .w(px(ROW_MAX_WIDTH.min(width - 2.0 * RAIL_INSET)))
        } else {
            let items = (GROUPS.len() + 2) as f32;
            let (top, room) = side_column(height, items * RAIL_ITEM + 2.0 * RAIL_PADDING);
            rail.top(px(top))
                .right(px(RAIL_INSET))
                .w(px(RAIL_WIDTH))
                .max_h(px(room))
        };
        div()
            .absolute()
            .inset_0()
            .children(panel)
            .when(!dragging, |controls| controls.child(rail))
    }

    /// Whether the editor is open and narrow enough for the rail to lie along its foot.
    pub(crate) fn editor_rail_at_foot(&self, window: &Window) -> bool {
        self.mode == Mode::Edit && rail_is_row(self.editor_width(window))
    }

    fn rail_item(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &'static str,
        glyph: &'static str,
        selected: bool,
        edited: bool,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(selected)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h(px(RAIL_ITEM))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(5.0))
            .cursor_pointer()
            .text_size(px(RAIL_LABEL))
            .text_color(theme.ink)
            .when(selected, |item| item.font_weight(FontWeight::BOLD))
            .child(icon(
                glyph,
                RAIL_GLYPH,
                if selected { theme.active } else { theme.ink },
            ))
            .child(label)
            .when(edited, |item| {
                item.child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(6.0))
                        .size(px(editor("modified_dot")))
                        .rounded_full()
                        .bg(theme.changed),
                )
            })
            .when(selected, |item| {
                item.child(
                    div()
                        .absolute()
                        .bottom(px(2.0))
                        .left(px(14.0))
                        .right(px(14.0))
                        .h(px(2.0))
                        .bg(theme.active),
                )
            })
    }

    /// Opens a group's panel; pressing the open one again folds it away.
    fn open_group(&mut self, group: Group, cx: &mut Context<Self>) {
        let showing = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.shows_group(group) && !editor.folded);
        if showing {
            self.fold_panel(cx);
        } else if let Some(editor) = self.editor.as_mut() {
            editor.close_crop();
            editor.close_masks();
            editor.close_heal();
            editor.group = group;
            editor.keyed = None;
            editor.folded = false;
            cx.notify();
        }
    }

    fn open_extra(&mut self, extra: Extra, cx: &mut Context<Self>) {
        match extra {
            Extra::Group(group) => self.open_group(group, cx),
            Extra::Mask => self.open_mask_tool(cx),
            Extra::Heal => self.open_heal_tool(cx),
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.folded = false;
        }
    }

    pub(crate) fn editor_tool_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        state
            .extras()
            .into_iter()
            .map(|extra| {
                let edited = if state.extra_edited(extra) {
                    "Edited"
                } else {
                    ""
                };
                let open = Some(state.shows_extra(extra));
                self.menu_row(extra.label(), edited, open, cx, move |this, _, cx| {
                    this.open_extra(extra, cx)
                })
            })
            .collect()
    }

    fn tool_rail(&self, row: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let rail = floating_plate(div().id("editor-tools"), &self.theme)
            .role(Role::TabList)
            .aria_label("Tools")
            .p(px(RAIL_PADDING))
            .flex();
        let Some(state) = self.editor.as_ref() else {
            return rail;
        };
        let groups = GROUPS.map(|group| {
            self.rail_item(
                group_name(group),
                group_name(group),
                rail_glyph(group),
                state.shows_group(group),
                state.edited_in(group) > 0,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_group(group, cx)))
        });
        let crop = self
            .rail_item(
                "editor-tool-crop",
                "Crop",
                "crop",
                state.cropping(),
                state.can_reset_crop(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_crop_tool(cx);
                if let Some(editor) = this.editor.as_mut() {
                    editor.folded = false;
                }
            }));
        let extras = state.extras();
        let open = self.title_menu == Some(TitleMenu::Tools);
        let more = self
            .rail_item(
                "editor-tool-more",
                "More",
                "more_horiz",
                extras.iter().any(|&extra| state.shows_extra(extra)),
                extras.iter().any(|&extra| state.extra_edited(extra)),
            )
            .role(Role::Button)
            .aria_label("More tools")
            .aria_expanded(open)
            .on_click(cx.listener(|this, _, _, cx| {
                this.title_menu =
                    (this.title_menu != Some(TitleMenu::Tools)).then_some(TitleMenu::Tools);
                cx.notify();
            }))
            .when(open, |item| {
                item.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .anchor(Anchor::BottomRight)
                        .position(point(px(RAIL_WIDTH - 2.0 * RAIL_PADDING), px(-space(1))))
                        .snap_to_window()
                        .child(self.title_menu_list(TitleMenu::Tools, cx)),
                ))
            });
        rail.when(!row, |rail| rail.flex_col().overflow_y_scroll())
            .children(groups)
            .child(crop)
            .child(more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_leave_the_canvas_what_the_design_does() {
        assert_eq!(controls_width(), 14.0 + 72.0 + 12.0 + 298.0);
    }

    #[test]
    fn the_side_column_starts_above_the_middle_and_stays_in_the_window() {
        assert_eq!(side_column(982.0, 356.0).0, 342.0);
        let (top, room) = side_column(480.0, 356.0);
        assert!(top >= header_bottom() && top + room <= 480.0 - crate::breadcrumb::HEIGHT);
    }
}
