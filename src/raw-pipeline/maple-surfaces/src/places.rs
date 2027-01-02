//! Photos where a host put them: in their own shapes on lines, with room
//! between the lines for the host's headings.

use crate::zoom::Rect;

/// Photos on one line share their top; a line is drawn and loaded as a row.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    first: u32,
    top: f32,
    height: f32,
}

/// Every photo's rect, in points below the grid's head.
#[derive(Debug, Clone, PartialEq)]
pub struct Places {
    rects: Vec<Rect>,
    lines: Vec<Line>,
    height: f32,
    typical: f32,
}

impl Places {
    /// `rects` are in the photos' order, line after line from the top, and
    /// `height` is that of everything the host placed. `None` when a rect is
    /// empty or not a number, or a line is above the one before it.
    #[must_use]
    pub fn new(rects: Vec<Rect>, height: f32) -> Option<Self> {
        let is_sound = |rect: &Rect| {
            [rect.x, rect.y, rect.width, rect.height]
                .iter()
                .all(|value| value.is_finite())
                && rect.width > 0.0
                && rect.height > 0.0
        };
        let is_in_order = rects.windows(2).all(|pair| pair[0].y <= pair[1].y);
        if !height.is_finite() || !is_in_order || !rects.iter().all(is_sound) {
            return None;
        }
        let starts = (0..rects.len()).filter(|&at| at == 0 || rects[at - 1].y < rects[at].y);
        let lines: Vec<Line> = starts
            .map(|at| Line {
                first: at as u32,
                top: rects[at].y,
                height: rects[at].height,
            })
            .collect();
        let end = lines.last().map_or(0.0, |line| line.top + line.height);
        let mut heights: Vec<f32> = lines.iter().map(|line| line.height).collect();
        heights.sort_by(f32::total_cmp);
        Some(Self {
            typical: heights.get(heights.len() / 2).copied().unwrap_or(1.0),
            height: height.max(end),
            rects,
            lines,
        })
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        self.rects.len() as u32
    }

    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    /// The height of the line in the middle when they are sorted by height.
    #[must_use]
    pub fn typical(&self) -> f32 {
        self.typical
    }

    #[must_use]
    pub fn rect(&self, photo: u32) -> Option<Rect> {
        self.rects.get(photo as usize).copied()
    }

    pub(crate) fn line_count(&self) -> u32 {
        self.lines.len() as u32
    }

    pub(crate) fn line_top(&self, line: u32) -> f32 {
        self.lines
            .get(line as usize)
            .map_or(self.height, |line| line.top)
    }

    /// The first line that is not above `y`.
    pub(crate) fn line_from(&self, y: f32) -> u32 {
        self.lines.partition_point(|line| line.top < y) as u32
    }

    pub(crate) fn line_height(&self, line: u32) -> f32 {
        self.lines
            .get(line as usize)
            .map_or(0.0, |line| line.height)
    }

    /// The first photo of a line, or the photo count past the last line.
    pub(crate) fn line_start(&self, line: u32) -> u32 {
        self.lines
            .get(line as usize)
            .map_or(self.count(), |line| line.first)
    }

    /// The last line that starts at or above `y`.
    pub(crate) fn line_at(&self, y: f32) -> u32 {
        let started = self.lines.partition_point(|line| line.top <= y);
        started.saturating_sub(1) as u32
    }

    pub(crate) fn line_of(&self, photo: u32) -> u32 {
        let started = self.lines.partition_point(|line| line.first <= photo);
        started.saturating_sub(1) as u32
    }

    /// The photo of a line whose middle is nearest to `x`.
    pub(crate) fn nearest_on_line(&self, line: u32, x: f32) -> Option<u32> {
        let away = |photo: &u32| {
            let rect = self.rects[*photo as usize];
            (rect.x + rect.width / 2.0 - x).abs()
        };
        (self.line_start(line)..self.line_start(line + 1))
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }
}
