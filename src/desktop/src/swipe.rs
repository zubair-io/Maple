//! Preview's swipes (#6777), as on the iPhone: with the photo at fit (or anywhere it
//! cannot pan) a sideways drag turns the page, the neighbour sliding in beside it, and a
//! downward pull goes back to the grid, the photo shrinking and the bar fading as it
//! travels. Touch arrives here as the mouse drag Windows makes of one finger. Every
//! release moves on a critically damped spring that starts at the finger's speed, so
//! nothing jumps or moves at an even pace. The rules are raw-core's `preview_paging`.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use gpui::{div, img, prelude::*, px, AnyElement, Context, ImageSource, ObjectFit, Task, Window};
use raw_core::canvas::{
    pull_chrome_opacity, pull_scale, rubber_band, should_commit_pull, PreviewDragRoute,
    PreviewPageTurn, Size,
};

use crate::{
    actions::next_position,
    app::{Browser, Mode},
    selection::Extend,
    tiles::Tile,
};

/// Space between the photo and the one sliding in beside it.
const PAGE_GAP: f32 = 20.0;
/// How far back the release's speed is measured.
const VELOCITY_WINDOW: Duration = Duration::from_millis(100);
/// How long a released swipe moves for; the spring is within a tenth of a point by then.
const SPRING_DURATION: Duration = Duration::from_millis(450);
/// The spring's natural frequency: a 0.3 s response, the iPhone pager's.
const OMEGA: f32 = std::f32::consts::TAU / 0.3;
/// How much more the photo shrinks as a committed pull fades out.
const LEAVE_SHRINK: f32 = 0.2;

/// A critically damped spring from `from` to `to`, starting at `velocity` per second:
/// from rest it eases in and out; from a flick it carries on at the finger's speed and
/// eases out. A pure function of time.
#[derive(Clone, Copy, Debug)]
struct Spring {
    from: f32,
    to: f32,
    velocity: f32,
    start: Instant,
}

impl Spring {
    fn at(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.start);
        if t >= SPRING_DURATION {
            return self.to;
        }
        let t = t.as_secs_f32();
        let away = self.from - self.to;
        self.to + (away + (self.velocity + OMEGA * away) * t) * (-OMEGA * t).exp()
    }

    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= SPRING_DURATION
    }
}

#[derive(Clone, Copy, Debug)]
enum Release {
    /// The page springs to the turned photo, or back; a turn never passes its target.
    Page(Spring, PreviewPageTurn),
    /// The pull springs back.
    Pull(Spring, Spring),
    /// A committed pull fades the photo out where the finger left it.
    Leave((f32, f32), Spring),
}

/// What the photo is showing of a swipe.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Swiped {
    /// The page's sideways offset.
    page: f32,
    /// The pull's travel.
    pull: (f32, f32),
    /// 0 → 1 as a committed pull fades out.
    leave: f32,
}

impl Swiped {
    fn at_rest(self) -> bool {
        self == Self::default()
    }

    /// The photo's scale: the pull's shrink, and the fade-out's on top.
    pub(crate) fn scale(self) -> f32 {
        pull_scale(f64::from(self.pull.1)) as f32 * (1.0 - LEAVE_SHRINK * self.leave)
    }

    pub(crate) fn chrome_opacity(self) -> f32 {
        if self.leave > 0.0 {
            return 0.0;
        }
        pull_chrome_opacity(f64::from(self.pull.1)) as f32
    }

    /// Where a `width` × `height` stage is drawn: moved by the page or the pull and
    /// shrunk about its centre.
    fn place(self, width: f32, height: f32) -> (f32, f32, f32, f32) {
        let scale = self.scale();
        let left = self.page + self.pull.0 + width * (1.0 - scale) / 2.0;
        let top = self.pull.1 + height * (1.0 - scale) / 2.0;
        (left, top, width * scale, height * scale)
    }
}

#[derive(Default)]
pub struct Swipe {
    route: PreviewDragRoute,
    /// The drag's travel from where it began, while the finger is down.
    travel: Option<(f32, f32)>,
    samples: VecDeque<(Instant, (f32, f32))>,
    /// The photo the drag began on, and which neighbours it had: (previous, next). A
    /// swipe belongs to that photo; choosing another one drops it.
    photo: Option<usize>,
    neighbours: (bool, bool),
    release: Option<Release>,
    finishing: Option<Task<()>>,
}

impl Swipe {
    /// What is on screen at `now`.
    pub(crate) fn swiped(&self, page_width: f32, now: Instant) -> Swiped {
        if let Some(travel) = self.travel {
            return match self.route {
                PreviewDragRoute::Page => Swiped {
                    page: self.page_offset(travel.0, page_width),
                    ..Swiped::default()
                },
                PreviewDragRoute::Pull => Swiped {
                    pull: travel,
                    ..Swiped::default()
                },
                PreviewDragRoute::Undecided => Swiped::default(),
            };
        }
        match self.release {
            Some(Release::Page(spring, turn)) => {
                let page = spring.at(now);
                let page = match turn {
                    PreviewPageTurn::Next => page.max(spring.to),
                    PreviewPageTurn::Previous => page.min(spring.to),
                    PreviewPageTurn::Stay => page,
                };
                Swiped {
                    page,
                    ..Swiped::default()
                }
            }
            Some(Release::Pull(x, y)) => Swiped {
                pull: (x.at(now), y.at(now)),
                ..Swiped::default()
            },
            Some(Release::Leave(pull, spring)) => Swiped {
                pull,
                leave: spring.at(now).clamp(0.0, 1.0),
                ..Swiped::default()
            },
            None => Swiped::default(),
        }
    }

    /// The finger's travel as the page follows it: stretched past an end it can't turn from.
    fn page_offset(&self, travel: f32, page_width: f32) -> f32 {
        let blocked = (travel > 0.0 && !self.neighbours.0) || (travel < 0.0 && !self.neighbours.1);
        if blocked {
            rubber_band(f64::from(travel), f64::from(page_width)) as f32
        } else {
            travel
        }
    }

    /// Notes where the finger is at `now`, keeping only the last moment's positions, so a
    /// finger held still before it lifts releases at no speed.
    fn record(&mut self, now: Instant, travel: (f32, f32)) {
        self.samples.push_back((now, travel));
        while self.samples.len() > 1
            && self
                .samples
                .front()
                .is_some_and(|(at, _)| now.saturating_duration_since(*at) > VELOCITY_WINDOW)
        {
            self.samples.pop_front();
        }
    }

    /// The finger's speed over the last moment, in points per second.
    fn velocity(&self) -> (f32, f32) {
        let (Some((first, from)), Some((last, to))) = (self.samples.front(), self.samples.back())
        else {
            return (0.0, 0.0);
        };
        let seconds = last.saturating_duration_since(*first).as_secs_f32();
        if seconds <= 0.0 {
            return (0.0, 0.0);
        }
        ((to.0 - from.0) / seconds, (to.1 - from.1) / seconds)
    }

    fn moving(&self) -> bool {
        self.travel.is_some() || self.release.is_some()
    }
}

impl Browser {
    /// The Preview canvas's width, which a page turn travels across.
    fn page_width(&self, window: &Window) -> f32 {
        let panel = if self.viewer.info_open {
            crate::info_panel::PANEL_WIDTH
        } else {
            0.0
        };
        f32::from(window.viewport_size().width) - panel
    }

    /// What the photo shows of a swipe now; asks for the next frame while one moves.
    pub(crate) fn swiped(&self, window: &Window) -> Swiped {
        let swipe = &self.viewer.swipe;
        if swipe.photo != self.selection.cursor() {
            return Swiped::default();
        }
        if swipe.release.is_some() {
            window.request_animation_frame();
        }
        swipe.swiped(self.page_width(window), Instant::now())
    }

    /// A drag frame on Preview's photo. True when the swipe takes it: the photo can't
    /// pan, so the drag turns the page or pulls down instead.
    pub(crate) fn swipe_moved(
        &mut self,
        translation: Size,
        pans: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let swipe = &mut self.viewer.swipe;
        if swipe.travel.is_none() && (pans || swipe.release.is_some()) {
            return false;
        }
        let cursor = self.selection.cursor();
        if swipe.travel.is_none() || swipe.photo != cursor {
            let position = cursor.and_then(|cursor| self.shown.iter().position(|p| *p == cursor));
            let has = |delta| {
                next_position(&self.shown, cursor, delta, false)
                    .is_some_and(|next| Some(next) != position)
            };
            let neighbours = (has(-1), has(1));
            let swipe = &mut self.viewer.swipe;
            swipe.photo = cursor;
            swipe.neighbours = neighbours;
            swipe.route = PreviewDragRoute::Undecided;
            swipe.samples.clear();
        }
        let swipe = &mut self.viewer.swipe;
        let travel = (translation.width as f32, translation.height as f32);
        swipe.route = swipe.route.classify(translation, true);
        swipe.travel = Some(travel);
        swipe.record(Instant::now(), travel);
        cx.notify();
        true
    }

    /// The finger lifted: turn the page, go back to the grid, or spring back. True when
    /// the drag was a swipe.
    pub(crate) fn swipe_released(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let page_width = self.page_width(window);
        let swipe = &mut self.viewer.swipe;
        let Some(travel) = swipe.travel.take() else {
            return false;
        };
        let now = Instant::now();
        swipe.record(now, travel);
        let velocity = swipe.velocity();
        let spring = |from: f32, to: f32, velocity: f32| Spring {
            from,
            to,
            velocity,
            start: now,
        };
        swipe.release = match swipe.route {
            PreviewDragRoute::Undecided => None,
            PreviewDragRoute::Page => {
                let offset = swipe.page_offset(travel.0, page_width);
                let decided = PreviewPageTurn::decide(
                    f64::from(offset),
                    f64::from(velocity.0),
                    f64::from(page_width),
                    true,
                );
                let turn = match decided {
                    PreviewPageTurn::Previous if swipe.neighbours.0 => decided,
                    PreviewPageTurn::Next if swipe.neighbours.1 => decided,
                    _ => PreviewPageTurn::Stay,
                };
                let target = match turn {
                    PreviewPageTurn::Next => -(page_width + PAGE_GAP),
                    PreviewPageTurn::Previous => page_width + PAGE_GAP,
                    PreviewPageTurn::Stay => 0.0,
                };
                Some(Release::Page(spring(offset, target, velocity.0), turn))
            }
            PreviewDragRoute::Pull => {
                if should_commit_pull(f64::from(travel.1), f64::from(velocity.1)) {
                    Some(Release::Leave(travel, spring(0.0, 1.0, 0.0)))
                } else {
                    Some(Release::Pull(
                        spring(travel.0, 0.0, velocity.0),
                        spring(travel.1, 0.0, velocity.1),
                    ))
                }
            }
        };
        swipe.route = PreviewDragRoute::Undecided;
        swipe.samples.clear();
        if swipe.release.is_some() {
            swipe.finishing = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(SPRING_DURATION).await;
                let _ = this.update_in(cx, |this, window, cx| this.swipe_finished(window, cx));
            }));
        }
        cx.notify();
        true
    }

    /// Two fingers took over: the swipe springs back to rest.
    pub(crate) fn cancel_swipe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let shown = self.viewer.swipe.swiped(self.page_width(window), now);
        let swipe = &mut self.viewer.swipe;
        if swipe.travel.take().is_none() {
            return;
        }
        swipe.samples.clear();
        swipe.route = PreviewDragRoute::Undecided;
        if shown.at_rest() {
            return;
        }
        let back = |from: f32| Spring {
            from,
            to: 0.0,
            velocity: 0.0,
            start: now,
        };
        swipe.release = Some(if shown.page != 0.0 {
            Release::Page(back(shown.page), PreviewPageTurn::Stay)
        } else {
            Release::Pull(back(shown.pull.0), back(shown.pull.1))
        });
        swipe.finishing = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SPRING_DURATION).await;
            let _ = this.update_in(cx, |this, window, cx| this.swipe_finished(window, cx));
        }));
        cx.notify();
    }

    fn swipe_finished(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let swipe = &mut self.viewer.swipe;
        let Some(release) = swipe.release else {
            return;
        };
        let now = Instant::now();
        let done = match release {
            Release::Page(spring, _) | Release::Leave(_, spring) => spring.done(now),
            Release::Pull(x, y) => x.done(now) && y.done(now),
        };
        if !done || swipe.travel.is_some() {
            return;
        }
        swipe.release = None;
        swipe.finishing = None;
        // Another photo chosen while the swipe settled (an arrow key, the filmstrip) wins:
        // the swipe that began on the last one turns no page and closes nothing.
        if swipe.photo != self.selection.cursor() {
            cx.notify();
            return;
        }
        match release {
            Release::Page(_, PreviewPageTurn::Next) => {
                self.step(1, Extend::Replace, false, window, cx)
            }
            Release::Page(_, PreviewPageTurn::Previous) => {
                self.step(-1, Extend::Replace, false, window, cx)
            }
            Release::Leave(..) if self.mode == Mode::Preview => self.show(Mode::Browse, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The photo's stage, moved and shrunk by the swipe on screen.
    pub(crate) fn swiped_stage(
        &self,
        stage: AnyElement,
        swiped: Swiped,
        window: &Window,
    ) -> AnyElement {
        if swiped.at_rest() {
            return stage;
        }
        let viewport = window.viewport_size();
        let (left, top, width, height) =
            swiped.place(self.page_width(window), f32::from(viewport.height));
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .opacity(1.0 - swiped.leave)
            .child(stage)
            .into_any_element()
    }

    /// The photo sliding in beside the page as it turns, from the grid's thumbnail.
    pub(crate) fn swipe_neighbour(
        &mut self,
        swiped: Swiped,
        window: &Window,
    ) -> Option<AnyElement> {
        if swiped.page == 0.0 {
            return None;
        }
        let page_width = self.page_width(window);
        let (delta, side) = if swiped.page < 0.0 {
            (1, 1.0)
        } else {
            (-1, -1.0)
        };
        let cursor = self.selection.cursor();
        let position = cursor.and_then(|cursor| self.shown.iter().position(|p| *p == cursor));
        let next =
            next_position(&self.shown, cursor, delta, false).filter(|n| Some(*n) != position)?;
        let index = *self.shown.get(next)?;
        let image = match self.tiles.as_mut()?.tile(index) {
            Tile::Ready(pixels) => pixels.image.clone(),
            _ => return None,
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left(px(swiped.page + side * (page_width + PAGE_GAP)))
                .w(px(page_width))
                .h_full()
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
        )
    }

    /// True while a swipe is moving the photo, which then draws at its fitted frame.
    pub(crate) fn swipe_moving(&self) -> bool {
        self.viewer.swipe.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring(from: f32, to: f32, velocity: f32, start: Instant) -> Spring {
        Spring {
            from,
            to,
            velocity,
            start,
        }
    }

    #[test]
    fn a_spring_from_rest_eases_in_and_out_and_lands_on_its_target() {
        let start = Instant::now();
        let back = spring(200.0, 0.0, 0.0, start);
        let at = |ms: u64| back.at(start + Duration::from_millis(ms));
        let steps: Vec<f32> = (0..=45).map(|step| at(step * 10)).collect();
        assert_eq!(steps[0], 200.0);
        assert_eq!(*steps.last().unwrap(), 0.0);
        assert!(steps.windows(2).all(|pair| pair[1] <= pair[0]));
        let moves: Vec<f32> = steps.windows(2).map(|pair| pair[0] - pair[1]).collect();
        // It starts slowly, speeds up, then slows into the target.
        let fastest = moves.iter().cloned().fold(0.0, f32::max);
        assert!(moves[0] < fastest / 2.0);
        assert!(moves[moves.len() - 1] < fastest / 20.0);
        assert!(at(440).abs() < 0.5);
    }

    #[test]
    fn a_flicked_spring_carries_on_at_the_fingers_speed() {
        let start = Instant::now();
        let flicked = spring(-300.0, -1020.0, -3000.0, start);
        let first = flicked.at(start + Duration::from_millis(10));
        assert!(first < -300.0 - 20.0, "{first}");
    }

    #[test]
    fn a_pull_shrinks_the_photo_about_its_centre() {
        let swiped = Swiped {
            pull: (10.0, 160.0),
            ..Swiped::default()
        };
        let (left, top, width, height) = swiped.place(1000.0, 800.0);
        assert!((width - 800.0).abs() < 1e-3 && (height - 640.0).abs() < 1e-3);
        assert!((left - 110.0).abs() < 1e-3 && (top - 240.0).abs() < 1e-3);
        assert_eq!(swiped.chrome_opacity(), 0.0);
    }

    #[test]
    fn a_page_with_no_neighbour_that_way_stretches_and_otherwise_follows() {
        let mut swipe = Swipe {
            neighbours: (false, true),
            ..Swipe::default()
        };
        assert_eq!(swipe.page_offset(-300.0, 1000.0), -300.0);
        let stretched = swipe.page_offset(300.0, 1000.0);
        assert!(stretched > 0.0 && stretched < 150.0, "{stretched}");
        swipe.neighbours = (true, true);
        assert_eq!(swipe.page_offset(300.0, 1000.0), 300.0);
    }

    #[test]
    fn a_finger_held_still_before_it_lifts_releases_at_no_speed() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        swipe.record(start, (0.0, 0.0));
        swipe.record(start + Duration::from_millis(30), (-300.0, 0.0));
        assert!(swipe.velocity().0 < -5000.0);
        swipe.record(start + Duration::from_millis(400), (-300.0, 0.0));
        assert_eq!(swipe.velocity(), (0.0, 0.0));
    }

    #[test]
    fn a_short_pause_slows_the_release_by_the_time_held() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        swipe.record(start, (0.0, 0.0));
        swipe.record(start + Duration::from_millis(20), (-100.0, 0.0));
        swipe.record(start + Duration::from_millis(80), (-100.0, 0.0));
        let (x, _) = swipe.velocity();
        assert!((x + 1250.0).abs() < 1.0, "{x}");
    }

    #[test]
    fn the_release_speed_is_read_over_the_last_moment() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        swipe.samples.push_back((start, (0.0, 0.0)));
        swipe
            .samples
            .push_back((start + Duration::from_millis(50), (-100.0, 10.0)));
        let (x, y) = swipe.velocity();
        assert!((x + 2000.0).abs() < 1.0 && (y - 200.0).abs() < 1.0);
    }
}
