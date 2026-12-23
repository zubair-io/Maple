//! The grid's groups: where each group's header and lines of photos sit, and the header
//! itself (a folding bar, or for days the Transit 5.4 gutter beside the photos).
use std::ops::Range;

use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight};

use crate::{app::Browser, arranging::Section, icons::icon, theme};

pub(crate) const HEADER: f32 = 44.0;
/// The column left of a day's photos that names the day.
pub(crate) const GUTTER: f32 = 192.0;
/// The space above each day in the gutter layout, where the header bar would be.
const DAY_GAP: f32 = 24.0;
/// A folded day keeps room for its whole gutter label, so the last one scrolls into view.
fn folded_day() -> f32 {
    let line = |role: &str| f32::from(theme::type_role(role).line_height);
    DAY_GAP + line("display_s") + theme::space(0) + line("caption") + theme::space(2)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Strip {
    Header(usize),
    Photos(Range<usize>),
    /// Space under a day whose lines are shorter than its gutter label.
    Room,
}

/// One header or one row of photos, and where it sits down the grid.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placed {
    pub(crate) top: f32,
    pub(crate) height: f32,
    pub(crate) strip: Strip,
}

/// The runs of shown photos that share rows: one a group, or all of them ungrouped.
fn runs(sections: &[Section], count: usize) -> Vec<Range<usize>> {
    let grouped = sections
        .iter()
        .map(|section| section.start..section.start + section.shown);
    let ungrouped = sections.is_empty().then_some(0..count);
    grouped.chain(ungrouped).collect()
}

/// Every header and line from the top down. A folded group keeps its header alone;
/// `lines_of` splits a group's photos into lines, each with its height.
pub(crate) fn strips(
    sections: &[Section],
    count: usize,
    lines_of: impl Fn(Range<usize>) -> Vec<(Range<usize>, f32)>,
    header: f32,
    gutter: bool,
) -> Vec<Placed> {
    let header_of = |section: usize| match sections.get(section) {
        Some(day) if gutter && day.shown == 0 => folded_day(),
        Some(_) if gutter => DAY_GAP,
        _ => header,
    };
    let headed = !sections.is_empty();
    runs(sections, count)
        .into_iter()
        .enumerate()
        .flat_map(|(section, run)| {
            let lines = lines_of(run);
            let day = header_of(section) + lines.iter().map(|(_, height)| height).sum::<f32>();
            let short = (gutter && !lines.is_empty() && day < folded_day())
                .then(|| (Strip::Room, folded_day() - day));
            headed
                .then(|| (Strip::Header(section), header_of(section)))
                .into_iter()
                .chain(
                    lines
                        .into_iter()
                        .map(|(range, height)| (Strip::Photos(range), height)),
                )
                .chain(short)
        })
        .scan(0.0, |top, (strip, height)| {
            let placed = Placed {
                top: *top,
                height,
                strip,
            };
            *top += height;
            Some(placed)
        })
        .collect()
}

impl Browser {
    /// Days sit beside a gutter that names them, in the grid but not the list, and not in
    /// a narrow window, where the gutter would leave too little room for the photos.
    pub(crate) fn day_gutter(&self, window: &gpui::Window) -> bool {
        let arranging = &self.grid_menu.arranging;
        !self.grid_menu.list
            && !crate::sidebar::narrow(window)
            && arranging.view.group == maple_browse::arrange::GroupBy::Day
            && !arranging.sections.is_empty()
    }

    /// "sat 7" in Light over "March · 2 · 1 pick"; a click folds the day.
    pub(crate) fn gutter_label(&self, section: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let Some(group) = self.grid_menu.arranging.sections.get(section) else {
            return div().into_any_element();
        };
        let key = group.key.clone();
        let (day, month) = crate::maple_trash::Day::parse(&group.key)
            .map_or(("No date".to_owned(), ""), crate::maple_trash::Day::gutter);
        let counted = std::iter::once(month.to_owned())
            .chain(std::iter::once(group.count.to_string()))
            .chain((group.picks > 0).then(|| {
                let plural = if group.picks == 1 { "" } else { "s" };
                format!("{} pick{plural}", group.picks)
            }))
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        let big = theme::type_role("display_s");
        div()
            .id(("group", section))
            .role(Role::Button)
            .aria_label(format!("{}, {}", group.title, group.holding()))
            .aria_expanded(!group.folded)
            .absolute()
            .left_0()
            .top(px(DAY_GAP))
            .w(px(GUTTER - theme::space(3)))
            .flex()
            .flex_col()
            .gap(px(theme::space(0)))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(&key, cx)))
            .child(
                div()
                    .font_family(theme::LIGHT_FAMILY)
                    .font_weight(FontWeight::LIGHT)
                    .text_size(px(f32::from(big.size)))
                    .line_height(px(f32::from(big.line_height)))
                    .child(day),
            )
            .child(
                div()
                    .text_size(px(f32::from(theme::type_role("caption").size)))
                    .text_color(theme.ink_muted)
                    .child(counted),
            )
            .into_any_element()
    }

    pub(crate) fn group_header(&self, section: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let Some(group) = self.grid_menu.arranging.sections.get(section) else {
            return div().into_any_element();
        };
        let key = group.key.clone();
        let glyph = if group.folded {
            "chevron_right"
        } else {
            "expand_more"
        };
        div()
            .id(("group", section))
            .role(Role::Button)
            .aria_label(format!("{}, {}", group.title, group.holding()))
            .aria_expanded(!group.folded)
            .size_full()
            .flex()
            .items_end()
            .pb(px(theme::space(1)))
            .gap(px(theme::space(1)))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(&key, cx)))
            .child(icon(glyph, 18.0, theme.ink_muted))
            .child(
                div()
                    .text_size(px(f32::from(theme::type_role("callout").size)))
                    .font_weight(FontWeight::BOLD)
                    .child(group.title.clone()),
            )
            .child(
                div()
                    .text_size(px(f32::from(theme::type_role("caption").size)))
                    .text_color(theme.ink_muted)
                    .child(group.holding()),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(start: usize, shown: usize) -> Section {
        Section {
            key: start.to_string(),
            title: String::new(),
            count: shown.max(1),
            picks: 0,
            folded: shown == 0,
            start,
            shown,
        }
    }

    fn columns(run: Range<usize>) -> Vec<(Range<usize>, f32)> {
        run.clone()
            .step_by(2)
            .map(|start| (start..(start + 2).min(run.end), 100.0))
            .collect()
    }

    #[test]
    fn an_ungrouped_grid_is_rows_alone() {
        let placed = strips(&[], 5, columns, 40.0, false);
        let rows: Vec<_> = placed.iter().map(|placed| placed.strip.clone()).collect();
        assert_eq!(
            rows,
            [
                Strip::Photos(0..2),
                Strip::Photos(2..4),
                Strip::Photos(4..5)
            ]
        );
        assert_eq!(placed[2].top, 200.0);
    }

    #[test]
    fn each_group_starts_its_own_row_under_its_header() {
        let sections = [section(0, 3), section(3, 0), section(3, 1)];
        let placed = strips(&sections, 4, columns, 40.0, false);
        let laid: Vec<_> = placed
            .iter()
            .map(|placed| (placed.top, placed.strip.clone()))
            .collect();
        assert_eq!(
            laid,
            [
                (0.0, Strip::Header(0)),
                (40.0, Strip::Photos(0..2)),
                (140.0, Strip::Photos(2..3)),
                (240.0, Strip::Header(1)),
                (280.0, Strip::Header(2)),
                (320.0, Strip::Photos(3..4)),
            ]
        );
    }

    #[test]
    fn beside_the_gutter_a_day_leaves_a_gap_and_a_folded_day_room_for_its_label() {
        let sections = [section(0, 2), section(2, 0)];
        let placed = strips(&sections, 2, columns, 40.0, true);
        let heights: Vec<_> = placed.iter().map(|placed| placed.height).collect();
        assert_eq!(heights, [DAY_GAP, 100.0, folded_day()]);
        let label = DAY_GAP
            + f32::from(theme::type_role("display_s").line_height)
            + f32::from(theme::type_role("caption").line_height);
        assert!(folded_day() > label);
        let panorama = |run: Range<usize>| vec![(run, 30.0)];
        let placed = strips(&[section(0, 1)], 1, panorama, 40.0, true);
        let total: f32 = placed.iter().map(|placed| placed.height).sum();
        assert_eq!(
            placed.last().map(|placed| placed.strip.clone()),
            Some(Strip::Room)
        );
        assert_eq!(total, folded_day());
    }
}
