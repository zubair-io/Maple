//! The Transit 5.4 justified grid: each line of photos keeps every photo's own shape and
//! fills the width, at a height near the tile size; a group's last line keeps that height.
use std::ops::Range;

use crate::{
    app::Browser,
    grid_groups::{strips, Placed, Strip, HEADER},
};

/// The space between photos, across and down.
pub(crate) const GAP: f32 = 2.0;
/// A photo whose shape is not read yet, or makes no sense, is laid out square.
const SQUARE: f32 = 1.0;

/// A photo's width over its height, from its oriented pixel size.
pub(crate) fn aspect(dimensions: Option<(u32, u32)>) -> f32 {
    match dimensions {
        Some((width, height)) if width > 0 && height > 0 => width as f32 / height as f32,
        _ => SQUARE,
    }
}

/// Splits `run` into lines that fill `width`. A line ends where its height comes nearest
/// to `target`; the leftover photos at the end keep `target` rather than stretch.
pub(crate) fn lines(
    aspects: &[f32],
    run: Range<usize>,
    width: f32,
    target: f32,
    gap: f32,
) -> Vec<(Range<usize>, f32)> {
    let height_of = |sum: f32, count: usize| (width - gap * (count - 1) as f32) / sum;
    let mut found = Vec::new();
    let mut start = run.start;
    while start < run.end {
        let (mut end, mut sum) = (start + 1, aspects[start]);
        while end < run.end && height_of(sum, end - start) > target {
            sum += aspects[end];
            end += 1;
        }
        let height = height_of(sum, end - start);
        if height > target {
            found.push((start..end, target));
            break;
        }
        let shorter = sum - aspects[end - 1];
        let ends_before =
            end - start > 1 && height_of(shorter, end - 1 - start) - target < target - height;
        let line = if ends_before {
            (start..end - 1, height_of(shorter, end - 1 - start))
        } else {
            (start..end, height)
        };
        start = line.0.end;
        found.push(line);
    }
    found
}

/// Where along its line each photo of a line starts and ends.
fn spans(aspects: &[f32], range: Range<usize>, height: f32, gap: f32) -> Vec<(f32, f32)> {
    range
        .scan(0.0, |left, position| {
            let right = *left + aspects[position] * height;
            let span = (*left, right);
            *left = right + gap;
            Some(span)
        })
        .collect()
}

/// The photo a line up or down from `position` that sits most nearly under or over it;
/// folded groups have no lines and are passed over.
pub(crate) fn line_neighbour(
    placed: &[Placed],
    aspects: &[f32],
    position: usize,
    forward: bool,
) -> Option<usize> {
    let photo_lines: Vec<(Range<usize>, f32)> = placed
        .iter()
        .filter_map(|placed| match &placed.strip {
            Strip::Photos(range) => Some((range.clone(), placed.height - GAP)),
            Strip::Header(_) | Strip::Room => None,
        })
        .collect();
    let at = photo_lines
        .iter()
        .position(|(range, _)| range.contains(&position))?;
    let (range, height) = photo_lines[at].clone();
    let (left, right) = spans(aspects, range.clone(), height, GAP)[position - range.start];
    let middle = (left + right) / 2.0;
    let next = if forward {
        photo_lines.get(at + 1)
    } else {
        photo_lines.get(at.checked_sub(1)?)
    }?;
    let (range, height) = next.clone();
    let distance = |(left, right): (f32, f32)| (middle - (left + right) / 2.0).abs();
    spans(aspects, range.clone(), height, GAP)
        .into_iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)))
        .map(|(offset, _)| range.start + offset)
}

impl Browser {
    /// Every header and line of the grid or list as it is drawn now.
    pub(crate) fn placed(&self) -> Vec<Placed> {
        let sections = &self.grid_menu.arranging.sections;
        let count = self.shown.len();
        if self.grid_menu.list {
            let row = crate::list::ROW;
            return strips(
                sections,
                count,
                |run| run.map(|at| (at..at + 1, row)).collect(),
                row,
                self.day_gutter_shown,
            );
        }
        let (aspects, width, target) =
            (&self.aspects, self.grid_width, self.tile_size.edge() as f32);
        strips(
            sections,
            count,
            |run| {
                lines(aspects, run, width, target, GAP)
                    .into_iter()
                    .map(|(range, height)| (range, height + GAP))
                    .collect()
            },
            HEADER,
            self.day_gutter_shown,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(aspects: &[f32], line: &(Range<usize>, f32)) -> f32 {
        let (range, height) = line;
        aspects[range.clone()]
            .iter()
            .map(|aspect| aspect * height)
            .sum::<f32>()
            + GAP * (range.len() - 1) as f32
    }

    #[test]
    fn full_lines_fill_the_width_and_the_last_keeps_the_tile_height() {
        let aspects = [1.5, 0.67, 1.5, 1.5, 1.0, 0.67, 1.5];
        let found = lines(&aspects, 0..7, 1000.0, 200.0, GAP);
        let (last, full) = found.split_last().unwrap();
        for line in full {
            assert!((widths(&aspects, line) - 1000.0).abs() < 0.01);
            assert!(line.1 > 150.0 && line.1 < 270.0, "{line:?}");
        }
        assert_eq!(last.1, 200.0);
        assert!(widths(&aspects, last) < 1000.0);
        assert_eq!(found.first().unwrap().0.start, 0);
        assert!(found
            .windows(2)
            .all(|pair| pair[0].0.end == pair[1].0.start));
        assert_eq!(last.0.end, 7);
    }

    #[test]
    fn a_line_ends_where_its_height_is_nearest_the_tile() {
        let squares = [1.0; 10];
        let found = lines(&squares, 0..10, 1000.0, 200.0, 0.0);
        assert_eq!(found[0], (0..5, 200.0));
        assert_eq!(found[1], (5..10, 200.0));
        let found = lines(&squares, 0..10, 1090.0, 200.0, 0.0);
        assert_eq!(found[0].0, 0..5);
        let found = lines(&squares, 0..10, 1150.0, 200.0, 0.0);
        assert_eq!(found[0].0, 0..6);
    }

    #[test]
    fn a_panorama_wider_than_the_window_takes_a_line_of_its_own() {
        let found = lines(&[8.0, 1.0], 0..2, 1000.0, 200.0, GAP);
        assert_eq!(found[0], (0..1, 125.0));
        assert_eq!(found[1], (1..2, 200.0));
    }

    #[test]
    fn an_unread_or_empty_size_is_square() {
        assert_eq!(aspect(None), 1.0);
        assert_eq!(aspect(Some((0, 10))), 1.0);
        assert_eq!(aspect(Some((3000, 2000))), 1.5);
    }

    #[test]
    fn up_and_down_land_on_the_photo_most_nearly_above_or_below() {
        let aspects = [1.0, 1.0, 1.0, 3.0, 1.0, 1.0, 1.0, 1.0];
        let line = |top: f32, range: Range<usize>| Placed {
            top,
            height: 100.0 + GAP,
            strip: Strip::Photos(range),
        };
        let header = |top: f32| Placed {
            top,
            height: 40.0,
            strip: Strip::Header(1),
        };
        let placed = [
            line(0.0, 0..3),
            line(102.0, 3..5),
            header(204.0),
            line(244.0, 5..8),
        ];
        assert_eq!(line_neighbour(&placed, &aspects, 0, true), Some(3));
        assert_eq!(line_neighbour(&placed, &aspects, 2, true), Some(4));
        assert_eq!(line_neighbour(&placed, &aspects, 4, false), Some(2));
        assert_eq!(line_neighbour(&placed, &aspects, 4, true), Some(7));
        assert_eq!(line_neighbour(&placed, &aspects, 3, true), Some(6));
        assert_eq!(line_neighbour(&placed, &aspects, 6, true), None);
        assert_eq!(line_neighbour(&placed, &aspects, 1, false), None);
    }
}
