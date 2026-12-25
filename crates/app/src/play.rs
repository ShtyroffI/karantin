//! What the window shows and what the player can do in it: the game or the free city.

use std::error::Error;
use std::time::Duration;

use sim::crowd::Census;
use winit::dpi::PhysicalPosition;
use winit::keyboard::KeyCode;

use crate::game_window::GameWindow;
use crate::hud::HudButton;

/// What is known at the start of a frame.
#[derive(Clone, Copy)]
pub struct Frame {
    /// Time since the previous frame.
    pub elapsed: Duration,
    pub frame_rate: u32,
    /// `None` when the cursor is outside the window.
    pub cursor: Option<PhysicalPosition<f64>>,
}

pub trait Play {
    /// Lines of the information panel about the controls of this play.
    fn help(&self) -> &'static str;

    /// Tells whether there is a first wave to go back to.
    fn can_start_over(&self) -> bool {
        false
    }

    /// Prepares the new window.
    fn open(&mut self, window: &mut GameWindow) -> Result<(), Box<dyn Error>>;

    /// Moves time and brings the window up to date. Returns how long each step of the city took.
    fn advance(
        &mut self,
        frame: Frame,
        window: &mut GameWindow,
    ) -> Result<Vec<Duration>, Box<dyn Error>>;

    /// Passed part of the current moment of the city, from 0 to 1.
    fn progress(&self) -> f32;

    /// How many steps the city should make in a second.
    fn steps_per_second(&self) -> u32;

    fn key(&mut self, key: KeyCode);

    /// The people of the battle against defences. `None` without one.
    fn battle_census(&self) -> Option<Census> {
        None
    }

    /// Tells whether the city has stopped for good, so that its speed means nothing.
    fn has_ended(&self) -> bool {
        false
    }

    /// A button of the panel.
    fn button(&mut self, _button: HudButton) {}

    /// A left click on the city.
    fn click(&mut self, _window: &GameWindow, _cursor: PhysicalPosition<f64>) {}

    fn right_click(&mut self, _window: &GameWindow, _cursor: PhysicalPosition<f64>) {}
}
