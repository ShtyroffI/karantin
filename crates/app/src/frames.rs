//! Counts frames: for the number on the screen and for speed measurements.

use std::time::{Duration, Instant};

use sim::crowd::Census;

const REFRESH: Duration = Duration::from_millis(500);
/// The first frames include loading and do not show the real speed.
pub const WARM_UP: Duration = Duration::from_secs(1);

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
    /// The people of a battle when the measurement started and now.
    census: Option<(Census, Census)>,
}

impl Measurement {
    pub fn add_world_steps(&mut self, times: Vec<Duration>) {
        self.world_steps.extend(times);
    }

    pub fn add_census(&mut self, census: Census) {
        let start = self.census.map_or(census, |(start, _)| start);
        self.census = Some((start, census));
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
        let people = self.census.map_or_else(String::new, |(start, end)| {
            format!(
                "\nat the start: {}\nat the end: {}",
                count(start),
                count(end)
            )
        });
        format!(
            "frames: {}\naverage: {rate:.1} per second\nframe time: median {:.2?}, 99% within {:.2?}\n\
             video chip, {} frames: median {:.2?}, 99% within {:.2?}\n\
             world, {} steps: median {:.2?}, 99% within {:.2?}\n\
             city time: {:.0}% of the chosen speed{people}",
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

fn count(census: Census) -> String {
    let Census {
        healthy,
        bitten,
        zombies,
        dead,
    } = census;
    format!("healthy {healthy}, bitten {bitten}, zombies {zombies}, dead {dead}")
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let last = sorted.len().saturating_sub(1);
    sorted
        .get(last * percent / 100)
        .copied()
        .unwrap_or_default()
}

/// Follows the frames of the window: their rate and, when asked, a measurement.
pub struct Pace {
    counter: FrameCounter,
    pub frame_rate: u32,
    previous_frame: Instant,
    started: Instant,
    /// How long to measure and what has been collected.
    measurement: Option<(Duration, Measurement)>,
}

impl Pace {
    pub fn new(measure_for: Option<Duration>, now: Instant) -> Self {
        Self {
            counter: FrameCounter::new(now),
            frame_rate: 0,
            previous_frame: now,
            started: now,
            measurement: measure_for.map(|duration| (duration, Measurement::default())),
        }
    }

    /// Time starts when the window appears.
    pub fn restart(&mut self, now: Instant) {
        self.counter = FrameCounter::new(now);
        self.previous_frame = now;
        self.started = now;
    }

    /// After the window was hidden, the rate is counted from the start.
    pub fn count_anew(&mut self, now: Instant) {
        self.counter = FrameCounter::new(now);
    }

    /// Returns the time since the previous frame.
    pub fn frame(&mut self, now: Instant) -> Duration {
        let elapsed = now.duration_since(self.previous_frame);
        self.previous_frame = now;
        if let Some(rate) = self.counter.frame(now) {
            self.frame_rate = rate;
        }
        elapsed
    }

    pub fn is_measuring(&self) -> bool {
        self.measurement.is_some()
    }

    /// Takes the numbers of a frame. Returns the report when the measurement is over.
    pub fn measure(
        &mut self,
        elapsed: Duration,
        video_chip: Option<Duration>,
        step_times: Vec<Duration>,
        steps_per_second: u32,
        census: Option<Census>,
    ) -> Option<String> {
        let (duration, measurement) = self.measurement.as_mut()?;
        let running = self.started.elapsed();
        if running <= WARM_UP {
            return None;
        }
        measurement.add(elapsed, video_chip);
        measurement.add_world_steps(step_times);
        if let Some(census) = census {
            measurement.add_census(census);
        }
        if running <= WARM_UP + *duration {
            return None;
        }
        let report = std::mem::take(measurement).report(steps_per_second);
        self.measurement = None;
        Some(report)
    }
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
    fn a_report_of_a_battle_compares_its_start_with_its_end() {
        let mut measurement = Measurement::default();
        for zombies in [400, 500, 600] {
            measurement.add_census(Census {
                zombies,
                ..Census::default()
            });
        }

        let report = measurement.report(20);

        assert!(report.contains("at the start: healthy 0, bitten 0, zombies 400"));
        assert!(report.contains("at the end: healthy 0, bitten 0, zombies 600"));
    }

    #[test]
    fn empty_measurement_has_a_report() {
        assert!(Measurement::default().report(20).contains("frames: 0"));
    }
}
