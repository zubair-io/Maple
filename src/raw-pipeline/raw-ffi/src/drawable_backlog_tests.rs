use super::*;

const REFRESH: f64 = 1.0 / 120.0;

/// Three drawables and a display that takes a queued one every `period`.
struct Display {
    period: f64,
    next_flip: f64,
    queued: u32,
    shown: u32,
}

impl Display {
    fn new(period: f64) -> Self {
        Self {
            period,
            next_flip: 0.3 * REFRESH,
            queued: 0,
            shown: 0,
        }
    }

    fn run_until(&mut self, now: f64) {
        while self.next_flip <= now {
            self.next_flip += self.period;
            if self.queued > 0 {
                self.queued -= 1;
                self.shown += 1;
            }
        }
    }

    /// One is on screen, so two can wait their turn.
    fn draw(&mut self, now: f64) -> f64 {
        self.run_until(now);
        let mut free = now;
        while self.queued == 2 {
            free = self.next_flip;
            self.run_until(free);
        }
        self.queued += 1;
        free - now
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Scroll {
    blocked: u32,
    shown: u32,
}

/// `refreshes` of scrolling, on a display that gets faster half way if
/// `later` says so.
fn scroll(refreshes: u32, period: f64, later: Option<f64>) -> Scroll {
    let mut backlog = DrawableBacklog::default();
    let mut display = Display::new(period);
    let (mut blocked, mut busy_until) = (0, 0.0);
    for refresh in 0..refreshes {
        if let (Some(later), true) = (later, refresh == refreshes / 2) {
            display.period = later;
        }
        let now = f64::from(refresh) * REFRESH;
        if now < busy_until || backlog.takes_a_break() {
            continue;
        }
        let wait = display.draw(now);
        backlog.waited(Duration::from_secs_f64(wait));
        blocked += u32::from(wait > FREE_DRAWABLE_WAIT.as_secs_f64());
        busy_until = now + wait;
    }
    display.run_until(f64::from(refreshes) * REFRESH);
    Scroll {
        blocked,
        shown: display.shown,
    }
}

#[test]
fn a_display_that_keeps_up_gets_every_frame() {
    let seen = scroll(600, REFRESH, None);
    assert_eq!(seen.blocked, 0);
    assert!(seen.shown >= 598, "{seen:?}");
}

/// What an iPhone does in the first second of a scroll.
#[test]
fn a_display_that_takes_two_of_three_frames_rarely_blocks() {
    let seen = scroll(120, 1.5 * REFRESH, None);
    assert!(seen.blocked <= 8, "{seen:?}");
    assert!(seen.shown >= 74, "{seen:?}");
}

#[test]
fn a_display_at_half_the_rate_rarely_blocks() {
    let seen = scroll(120, 2.0 * REFRESH, None);
    assert!(seen.blocked <= 8, "{seen:?}");
    assert!(seen.shown >= 55, "{seen:?}");
}

#[test]
fn every_frame_is_drawn_again_soon_after_the_display_speeds_up() {
    let seen = scroll(480, 1.5 * REFRESH, Some(REFRESH));
    assert!(seen.shown >= 150 + 220, "{seen:?}");
}

#[test]
fn one_late_frame_leaves_one_refresh_out() {
    let mut backlog = DrawableBacklog::default();
    backlog.waited(Duration::from_millis(8));
    assert!(backlog.takes_a_break());
    for _ in 0..100 {
        assert!(!backlog.takes_a_break());
        backlog.waited(Duration::from_micros(300));
    }
}
