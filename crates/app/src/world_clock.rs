//! Tells when to show the next moment of the city: frames and moments have different rates.

use std::time::Duration;

/// At a higher speed the city makes more steps per moment, not more moments.
const MOMENT: Duration = Duration::from_nanos(1_000_000_000 / sim::crowd::STEPS_PER_SECOND as u64);

#[derive(Default)]
pub struct WorldClock {
    is_paused: bool,
    speed: Speed,
    /// Time that has passed since the last moment.
    since_moment: Duration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Normal,
    Double,
    Quadruple,
}

impl Speed {
    pub fn factor(self) -> u32 {
        match self {
            Self::Normal => 1,
            Self::Double => 2,
            Self::Quadruple => 4,
        }
    }
}

impl WorldClock {
    pub fn advance(&mut self, elapsed: Duration) {
        if !self.is_paused {
            self.since_moment += elapsed;
        }
    }

    /// Never during a pause.
    pub fn is_moment_over(&self) -> bool {
        !self.is_paused && self.since_moment >= MOMENT
    }

    /// Must be called when the next moment is shown. Time lost by waiting for it is not made up,
    /// otherwise a slow city would jump.
    pub fn start_moment(&mut self) {
        self.since_moment = self.since_moment.saturating_sub(MOMENT).min(MOMENT);
    }

    /// Part of the current moment that has passed, from 0 to 1.
    pub fn progress(&self) -> f32 {
        self.since_moment.div_duration_f32(MOMENT).min(1.0)
    }

    pub fn steps_per_moment(&self) -> u32 {
        self.speed.factor()
    }

    pub fn toggle_pause(&mut self) {
        self.is_paused = !self.is_paused;
    }

    /// A chosen speed also ends the pause.
    pub fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
        self.is_paused = false;
    }

    /// A new clock at the same speed, running.
    pub fn restarted(&self) -> Self {
        Self {
            speed: self.speed,
            ..Self::default()
        }
    }

    /// `None` during a pause.
    pub fn speed(&self) -> Option<Speed> {
        (!self.is_paused).then_some(self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_do_not_depend_on_the_frame_rate() {
        for frames in [30, 60, 144] {
            let mut clock = WorldClock::default();
            let mut moments = 0;
            for _ in 0..frames * 10 {
                clock.advance(Duration::from_secs(1) / frames);
                if clock.is_moment_over() {
                    clock.start_moment();
                    moments += 1;
                }
                assert!((0.0..=1.0).contains(&clock.progress()));
            }
            assert!((199..=200).contains(&moments), "{frames} frames: {moments}");
        }
    }

    #[test]
    fn a_late_moment_is_waited_for_and_not_made_up() {
        let mut clock = WorldClock::default();
        clock.advance(MOMENT * 10);
        assert_eq!(clock.progress(), 1.0);

        clock.start_moment();
        clock.start_moment();
        assert!(!clock.is_moment_over());
    }

    #[test]
    fn a_pause_stops_time_until_it_ends() {
        let mut clock = WorldClock::default();
        clock.advance(MOMENT / 4);
        clock.toggle_pause();
        clock.advance(MOMENT);
        assert_eq!(clock.speed(), None);
        assert!((clock.progress() - 0.25).abs() < 0.001);

        clock.toggle_pause();
        clock.advance(MOMENT);
        assert!(clock.is_moment_over());

        clock.toggle_pause();
        assert!(!clock.is_moment_over());
    }

    #[test]
    fn a_chosen_speed_ends_the_pause() {
        let mut clock = WorldClock::default();
        clock.toggle_pause();
        clock.set_speed(Speed::Quadruple);

        assert_eq!(clock.speed(), Some(Speed::Quadruple));
        assert_eq!(clock.steps_per_moment(), 4);
    }
}
