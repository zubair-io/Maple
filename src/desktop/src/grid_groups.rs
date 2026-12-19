//! The grid's folding groups: where each group's header and rows of photos sit, the
//! header itself, and how the arrow keys cross from one group to the next.
use std::ops::Range;

use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight};

use crate::{app::Browser, arranging::Section, icons::icon, theme};

pub(crate) const HEADER: f32 = 44.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Strip {
    Header(usize),
    Photos(Range<usize>),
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

/// Every header and row from the top down. A folded group keeps its header alone.
pub(crate) fn strips(
    sections: &[Section],
    count: usize,
    columns: usize,
    row: f32,
    header: f32,
) -> Vec<Placed> {
    let columns = columns.max(1);
    let headed = !sections.is_empty();
    runs(sections, count)
        .into_iter()
        .enumerate()
        .flat_map(|(section, run)| {
            let rows = run
                .clone()
                .step_by(columns)
                .map(move |start| Strip::Photos(start..(start + columns).min(run.end)));
            headed
                .then_some(Strip::Header(section))
                .into_iter()
                .chain(rows)
        })
        .scan(0.0, |top, strip| {
            let height = match strip {
                Strip::Header(_) => header,
                Strip::Photos(_) => row,
            };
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

/// The photo a row up or down from `position`, in the same column where the row has one;
/// the last row of a group leads to the first of the next.
pub(crate) fn row_neighbour(
    sections: &[Section],
    count: usize,
    columns: usize,
    position: usize,
    forward: bool,
) -> Option<usize> {
    let columns = columns.max(1);
    let runs: Vec<Range<usize>> = runs(sections, count)
        .into_iter()
        .filter(|run| !run.is_empty())
        .collect();
    let at = runs.iter().position(|run| run.contains(&position))?;
    let run = &runs[at];
    let column = (position - run.start) % columns;
    let row_start = position - column;
    if forward {
        let below = row_start + columns;
        if below < run.end {
            return Some((below + column).min(run.end - 1));
        }
        let next = runs.get(at + 1)?;
        Some((next.start + column).min(next.end - 1))
    } else {
        if row_start > run.start {
            return Some(position - columns);
        }
        let previous = runs.get(at.checked_sub(1)?)?;
        let last_row = previous.start + (previous.len() - 1) / columns * columns;
        Some((last_row + column).min(previous.end - 1))
    }
}

impl Browser {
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

    #[test]
    fn an_ungrouped_grid_is_rows_alone() {
        let placed = strips(&[], 5, 2, 100.0, 40.0);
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
        let placed = strips(&sections, 4, 2, 100.0, 40.0);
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
    fn up_and_down_keep_the_column_across_groups() {
        let sections = [section(0, 5), section(5, 0), section(5, 2)];
        let step = |position, forward| row_neighbour(&sections, 7, 3, position, forward);
        assert_eq!(step(1, true), Some(4));
        assert_eq!(step(2, true), Some(4));
        assert_eq!(step(4, true), Some(6));
        assert_eq!(step(3, true), Some(5));
        assert_eq!(step(6, true), None);
        assert_eq!(step(6, false), Some(4));
        assert_eq!(step(5, false), Some(3));
        assert_eq!(step(4, false), Some(1));
        assert_eq!(step(0, false), None);
        assert_eq!(row_neighbour(&[], 7, 3, 5, true), Some(6));
        assert_eq!(row_neighbour(&[], 7, 3, 6, false), Some(3));
    }
}
