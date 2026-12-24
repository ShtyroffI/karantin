//! The city around its centre with nothing to build, for watching and for measurements.

use std::error::Error;
use std::time::Duration;

use sim::crowd::{Census, Crowd, STEPS_PER_SECOND};
use winit::keyboard::KeyCode;

use crate::controls;
use crate::game_window::GameWindow;
use crate::overlay::Status;
use crate::play::{Frame, Play};
use crate::world::World;
use crate::world_clock::{Speed, WorldClock};

pub struct FreePlay {
    world: World,
    census: Census,
    clock: WorldClock,
}

impl FreePlay {
    pub fn new(crowd: Crowd, speed: Speed) -> Self {
        let mut clock = WorldClock::default();
        clock.set_speed(speed);
        Self {
            census: crowd.census(),
            world: World::start(move || crowd),
            clock,
        }
    }
}

impl Play for FreePlay {
    fn help(&self) -> &'static str {
        controls::FREE_HELP
    }

    fn open(&mut self, _window: &mut GameWindow) -> Result<(), Box<dyn Error>> {
        Ok(())
    }

    fn advance(
        &mut self,
        frame: Frame,
        window: &mut GameWindow,
    ) -> Result<Vec<Duration>, Box<dyn Error>> {
        self.clock.advance(frame.elapsed);
        let mut step_times = Vec::new();
        if self.clock.is_moment_over()
            && let Some(moment) = self.world.next_moment(self.clock.steps_per_moment())?
        {
            self.clock.start_moment();
            self.census = moment.report.census;
            window.renderer_mut().set_dots(&moment.dots)?;
            step_times = moment.step_times;
        }
        window.overlay.show_status(Status {
            frame_rate: frame.frame_rate,
            census: self.census,
            speed: self.clock.speed(),
        });
        Ok(step_times)
    }

    fn progress(&self) -> f32 {
        self.clock.progress()
    }

    fn steps_per_second(&self) -> u32 {
        STEPS_PER_SECOND * self.clock.steps_per_moment()
    }

    fn key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Space => self.clock.toggle_pause(),
            KeyCode::Digit1 => self.clock.set_speed(Speed::Normal),
            KeyCode::Digit2 => self.clock.set_speed(Speed::Double),
            KeyCode::Digit3 => self.clock.set_speed(Speed::Quadruple),
            _ => {}
        }
    }
}
