//! Decides when the world makes its next step: frames and steps have different rates.

use std::time::Duration;

const STEP: Duration = Duration::from_nanos(1_000_000_000 / sim::crowd::STEPS_PER_SECOND as u64);

#[derive(Default)]
pub struct WorldClock {
    /// Time that has passed since the last step.
    since_step: Duration,
}

impl WorldClock {
    /// Returns how many steps the world must make after this frame time.
    pub fn advance(&mut self, elapsed: Duration) -> u32 {
        self.since_step += elapsed;
        let mut steps = 0;
        while self.since_step >= STEP {
            self.since_step -= STEP;
            steps += 1;
        }
        steps
    }

    /// Part of the current step that has passed, from 0 to 1.
    pub fn progress(&self) -> f32 {
        self.since_step.div_duration_f32(STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_do_not_depend_on_the_frame_rate() {
        for frames in [7, 60, 144] {
            let mut clock = WorldClock::default();
            let frame = Duration::from_secs(10) / frames;
            let steps: u32 = (0..frames).map(|_| clock.advance(frame)).sum();

            assert!(
                (199..=200).contains(&steps),
                "{frames} frames: {steps} steps"
            );
            assert!((0.0..=1.0).contains(&clock.progress()));
        }
    }

    #[test]
    fn progress_grows_between_steps() {
        let mut clock = WorldClock::default();
        assert_eq!(clock.advance(STEP / 4), 0);
        assert!((clock.progress() - 0.25).abs() < 0.001);

        assert_eq!(clock.advance(STEP), 1);
        assert!((clock.progress() - 0.25).abs() < 0.001);
    }
}
