use std::time::Duration;

/// Longest wait for a drawable that still counts as one being free: a quarter
/// of a 120 Hz refresh.
const FREE_DRAWABLE_WAIT: Duration = Duration::from_millis(2);

/// Lets the display catch up when every drawable is taken. Without it, one
/// late frame fills the queue and each frame after it waits a whole refresh on
/// the main thread; leaving one refresh out frees a drawable for the rest.
#[derive(Default)]
pub(crate) struct DrawableBacklog {
    is_full: bool,
}

impl DrawableBacklog {
    pub(crate) fn waited(&mut self, wait: Duration) {
        self.is_full = wait > FREE_DRAWABLE_WAIT;
    }

    /// Whether to leave this refresh out; never two in a row.
    pub(crate) fn takes_a_break(&mut self) -> bool {
        std::mem::take(&mut self.is_full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_leaves_one_refresh_out() {
        let mut backlog = DrawableBacklog::default();
        assert!(!backlog.takes_a_break());
        backlog.waited(Duration::from_millis(8));
        assert!(backlog.takes_a_break());
        assert!(!backlog.takes_a_break());
    }

    #[test]
    fn a_free_drawable_leaves_none_out() {
        let mut backlog = DrawableBacklog::default();
        backlog.waited(Duration::from_micros(300));
        assert!(!backlog.takes_a_break());
        backlog.waited(Duration::from_millis(8));
        backlog.waited(Duration::from_micros(300));
        assert!(!backlog.takes_a_break());
    }
}
