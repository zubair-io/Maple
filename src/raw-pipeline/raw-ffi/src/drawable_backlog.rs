use std::time::Duration;

/// Longest wait for a drawable that still counts as one being free: a quarter
/// of a 120 Hz refresh.
const FREE_DRAWABLE_WAIT: Duration = Duration::from_millis(2);

/// Waits this few draws apart mean the display takes fewer frames than there
/// are refreshes, not that one frame was late.
const SAME_SLOWDOWN: u32 = 8;

/// Breaks taken at a learned pace before every refresh is tried again; twice
/// as many after each try that waited, up to the longest.
const FIRST_TRY_AFTER: u32 = 8;
const LONGEST_TRY_AFTER: u32 = 32;

/// Lets the display catch up when every drawable is taken. Asking for one
/// then would hold the main thread until the display lets one go.
///
/// One late frame fills the queue, and leaving one refresh out empties it
/// again. A display that takes fewer frames, as an iPhone's does in the first
/// second of a scroll, fills it again at once. The grid then draws at the
/// display's pace, leaving a refresh out before the queue is full.
#[derive(Default)]
pub(crate) struct DrawableBacklog {
    /// Refreshes to leave out now.
    breaks_due: u32,
    /// Draws since a refresh was last left out.
    draws: u32,
    /// Draws that found a drawable since one last had to wait; `None` until
    /// one has.
    free_since_wait: Option<u32>,
    pace: Option<Pace>,
    /// The pace before every refresh was tried again.
    last_pace: u32,
    /// Breaks before the next try at every refresh.
    try_after: u32,
}

struct Pace {
    /// Draws the display takes before a refresh is left out.
    draws: u32,
    breaks_left: u32,
}

impl DrawableBacklog {
    pub(crate) fn waited(&mut self, wait: Duration) {
        self.draws += 1;
        if wait <= FREE_DRAWABLE_WAIT {
            if let Some(free) = &mut self.free_since_wait {
                *free = free.saturating_add(1);
            }
            return;
        }
        let is_slow = self
            .free_since_wait
            .replace(0)
            .is_some_and(|free| free < SAME_SLOWDOWN);
        if !is_slow {
            self.try_after = FIRST_TRY_AFTER;
            self.last_pace = 0;
            self.breaks_due = 1;
            return;
        }
        let draws = match (&self.pace, self.last_pace) {
            // Too fast still.
            (Some(pace), _) => pace.draws.saturating_sub(1).max(1),
            (None, 0) => self.draws,
            // The try filled the queue's spare place first, so its draws say
            // nothing about the pace.
            (None, last) => last,
        };
        self.last_pace = draws;
        self.pace = Some(Pace {
            draws,
            breaks_left: self.try_after,
        });
        self.try_after = (self.try_after * 2).min(LONGEST_TRY_AFTER);
        // One more than the pace needs, so the queue is no longer full.
        self.breaks_due = 2;
    }

    /// Whether to leave this refresh out.
    pub(crate) fn takes_a_break(&mut self) -> bool {
        if self.breaks_due == 0 {
            let Some(pace) = &mut self.pace else {
                return false;
            };
            if self.draws < pace.draws {
                return false;
            }
            pace.breaks_left -= 1;
            if pace.breaks_left == 0 {
                self.pace = None;
                // A wait soon after this is the same slowdown.
                self.free_since_wait = Some(0);
            }
            self.breaks_due = 1;
        }
        self.breaks_due -= 1;
        self.draws = 0;
        true
    }
}

#[cfg(test)]
#[path = "drawable_backlog_tests.rs"]
mod tests;
