//! Counts frames: for the number on the screen and for speed measurements.

use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_millis(500);

/// Frames per second, refreshed twice a second so that the number can be read.
pub struct FrameCounter {
    period_start: Instant,
    frames: u32,
}

impl FrameCounter {
    pub fn new(now: Instant) -> Self {
        Self {
            period_start: now,
            frames: 0,
        }
    }

    /// Returns a new value when it is time to show one.
    pub fn frame(&mut self, now: Instant) -> Option<u32> {
        self.frames += 1;
        let elapsed = now.duration_since(self.period_start);
        if elapsed < REFRESH {
            return None;
        }
        let rate = f64::from(self.frames) / elapsed.as_secs_f64();
        *self = Self::new(now);
        Some(rate.round() as u32)
    }
}

/// Collects frame times for a speed report.
#[derive(Default)]
pub struct Measurement {
    frames: Vec<Duration>,
    video_chip: Vec<Duration>,
    world_steps: Vec<Duration>,
}

impl Measurement {
    pub fn add_world_steps(&mut self, times: Vec<Duration>) {
        self.world_steps.extend(times);
    }

    pub fn add(&mut self, frame: Duration, video_chip: Option<Duration>) {
        self.frames.push(frame);
        self.video_chip.extend(video_chip);
    }

    /// `asked_steps` is how many steps the city should make in a second.
    pub fn report(mut self, asked_steps: u32) -> String {
        self.frames.sort();
        self.video_chip.sort();
        self.world_steps.sort();
        let total: Duration = self.frames.iter().sum();
        let rate = self.frames.len() as f64 / total.as_secs_f64().max(f64::EPSILON);
        format!(
            "frames: {}\naverage: {rate:.1} per second\nframe time: median {:.2?}, 99% within {:.2?}\n\
             video chip, {} frames: median {:.2?}, 99% within {:.2?}\n\
             world, {} steps: median {:.2?}, 99% within {:.2?}\n\
             city time: {:.0}% of the chosen speed",
            self.frames.len(),
            percentile(&self.frames, 50),
            percentile(&self.frames, 99),
            self.video_chip.len(),
            percentile(&self.video_chip, 50),
            percentile(&self.video_chip, 99),
            self.world_steps.len(),
            percentile(&self.world_steps, 50),
            percentile(&self.world_steps, 99),
            self.world_steps.len() as f64
                / total.as_secs_f64().max(f64::EPSILON)
                / f64::from(asked_steps.max(1))
                * 100.0,
        )
    }
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let last = sorted.len().saturating_sub(1);
    sorted
        .get(last * percent / 100)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_reports_the_rate_twice_a_second() {
        let start = Instant::now();
        let mut counter = FrameCounter::new(start);
        let reports: Vec<u32> = (1..=100)
            .filter_map(|frame| counter.frame(start + Duration::from_millis(10) * frame))
            .collect();

        assert_eq!(reports, [100, 100]);
    }

    #[test]
    fn empty_measurement_has_a_report() {
        assert!(Measurement::default().report(20).contains("frames: 0"));
    }
}
