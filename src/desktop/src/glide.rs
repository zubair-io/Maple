//! Smooth mouse-wheel scrolling. GPUI moves a list a fixed distance per
//! wheel notch in one frame; a native Mac list eases each notch in and out,
//! and a notch that arrives mid-glide extends the remaining distance.
use std::time::Instant;

/// Time constant of the ease toward the target: 95% of a notch lands in about 240 ms
/// and the tail settles by about 400 ms. 50 ms (150 ms to settle) read as stopping dead;
/// browsers' wheel animations run 150–400 ms.
const EASE_SECONDS: f32 = 0.08;
const ARRIVED_PX: f32 = 0.5;
const FIRST_FRAME_SECONDS: f32 = 1.0 / 60.0;

#[derive(Default)]
pub struct Glide {
    target: Option<f32>,
    last_tick: Option<Instant>,
}

impl Glide {
    /// Offsets run from 0 at the top to `-max` at the bottom.
    pub fn wheel(&mut self, current: f32, delta: f32, max: f32) {
        let from = self.target.unwrap_or(current);
        self.target = Some((from + delta).clamp(-max.max(0.0), 0.0));
    }

    /// The offset to show this frame, or `None` once the glide has arrived.
    pub fn tick(&mut self, current: f32, now: Instant) -> Option<f32> {
        let target = self.target?;
        let elapsed = self
            .last_tick
            .map_or(FIRST_FRAME_SECONDS, |last| (now - last).as_secs_f32());
        self.last_tick = Some(now);
        let remaining = target - current;
        if remaining.abs() < ARRIVED_PX {
            self.cancel();
            return Some(target);
        }
        Some(current + remaining * (1.0 - (-elapsed / EASE_SECONDS).exp()))
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn run(glide: &mut Glide, mut offset: f32) -> (f32, usize) {
        let start = Instant::now();
        let mut frames = 0;
        while let Some(next) = glide.tick(offset, start + Duration::from_millis(16 * frames as u64))
        {
            offset = next;
            frames += 1;
            assert!(frames < 120, "glide never arrived");
        }
        (offset, frames)
    }

    #[test]
    fn a_notch_eases_to_its_target_over_several_frames() {
        let mut glide = Glide::default();
        glide.wheel(-100.0, -60.0, 1000.0);
        let first = glide.tick(-100.0, Instant::now()).unwrap();
        assert!(first < -100.0 && first > -160.0);
        let (end, frames) = run(&mut glide, first);
        assert_eq!(end, -160.0);
        assert!(frames > 3);
    }

    #[test]
    fn a_notch_mid_glide_extends_the_target() {
        let mut glide = Glide::default();
        glide.wheel(0.0, -60.0, 1000.0);
        let partway = glide.tick(0.0, Instant::now()).unwrap();
        glide.wheel(partway, -60.0, 1000.0);
        assert_eq!(run(&mut glide, partway).0, -120.0);
    }

    #[test]
    fn the_target_stays_inside_the_content() {
        let mut glide = Glide::default();
        glide.wheel(-990.0, -60.0, 1000.0);
        assert_eq!(run(&mut glide, -990.0).0, -1000.0);
        glide.wheel(-10.0, 60.0, 1000.0);
        assert_eq!(run(&mut glide, -10.0).0, 0.0);
    }
}
