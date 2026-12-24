//! Reacts to window events and keeps the picture moving.

use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sim::city::CityMap;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

use crate::controls::Controls;
use crate::dev_menu::MenuRequest;
use crate::frames::Pace;
use crate::game_window::GameWindow;
use crate::hud::HudButton;
use crate::play::{Frame, Play};
use crate::pointer::ClickDetector;

/// One notch of a mouse wheel in trackpad units.
const WHEEL_NOTCH: f32 = 30.0;
/// After a pause the camera must not jump and the world must not catch up.
const LONGEST_FRAME: Duration = Duration::from_millis(100);
/// Radians per second.
const MEASURED_TURN_SPEED: f32 = 0.5;

pub struct Game {
    city: Arc<CityMap>,
    play: Box<dyn Play>,
    window: Option<GameWindow>,
    controls: Controls,
    clicks: ClickDetector,
    cursor: Option<PhysicalPosition<f64>>,
    is_hidden: bool,
    pace: Pace,
    failure: Option<Box<dyn Error>>,
}

impl Game {
    /// With `measure_for` the game turns the camera by itself, prints its speed and quits.
    pub fn new(city: Arc<CityMap>, play: Box<dyn Play>, measure_for: Option<Duration>) -> Self {
        Self {
            city,
            play,
            window: None,
            controls: Controls::default(),
            clicks: ClickDetector::default(),
            cursor: None,
            is_hidden: false,
            pace: Pace::new(measure_for, Instant::now()),
            failure: None,
        }
    }

    pub fn into_result(self) -> Result<(), Box<dyn Error>> {
        self.failure.map_or(Ok(()), Err)
    }

    fn stop_with(&mut self, event_loop: &ActiveEventLoop, error: impl Into<Box<dyn Error>>) {
        self.failure = Some(error.into());
        event_loop.exit();
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let mut window = GameWindow::open(event_loop, &self.city, self.play.help())?;
        self.play.open(&mut window)?;
        window.request_frame();
        self.window = Some(window);
        self.pace.restart(Instant::now());
        Ok(())
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let elapsed = self.pace.frame(Instant::now());
        let Some(window) = &mut self.window else {
            return Ok(());
        };
        let limited = elapsed.min(LONGEST_FRAME);
        self.controls.advance(limited, &mut window.camera);
        window.overlay.update();
        match window.dev_menu.update() {
            Some(MenuRequest::NewGame) => self.play.button(HudButton::NewGame),
            Some(MenuRequest::ShowNumbers) => self.play.show_new_numbers(),
            None => {}
        }
        let frame = Frame {
            elapsed: limited,
            frame_rate: self.pace.frame_rate,
            cursor: self.cursor,
        };
        let step_times = self.play.advance(frame, window)?;
        // Asked before drawing, because the frame sent now is not finished yet.
        let video_chip = window.renderer().last_frame_time();
        window.draw(self.play.progress())?;
        // Nobody sees a hidden window, so it must not load the computer.
        if !self.is_hidden || self.pace.is_measuring() {
            window.request_frame();
        }
        if self.pace.is_measuring() {
            window
                .camera
                .turn(elapsed.as_secs_f32() * MEASURED_TURN_SPEED);
        }
        if self.pace.is_measuring() && self.play.has_ended() {
            return Err(
                "the battle ended before the measurement was over: nothing to report".into(),
            );
        }
        let rate = self.play.steps_per_second();
        let census = self.play.battle_census();
        let report = self
            .pace
            .measure(elapsed, video_chip, step_times, rate, census);
        if let Some(report) = report {
            println!("{report}");
            event_loop.exit();
        }
        Ok(())
    }

    /// The panel takes the click at once. On the city it waits for the release, because the
    /// button also drags the map.
    fn left_button(&mut self, is_pressed: bool) {
        let (Some(window), Some(cursor)) = (&self.window, self.cursor) else {
            return;
        };
        if !is_pressed {
            self.controls.mouse_button(false);
            if self.clicks.release() {
                self.play.click(window, cursor);
            }
        } else if window.dev_menu.covers(window.ns_point(cursor)) {
            // The menu may lie over the panel.
        } else if let Some(button) = window.hud.button_at(window.ns_point(cursor)) {
            self.play.button(button);
        } else if !window.is_over_text(cursor) {
            self.clicks.press(window.points(cursor));
        }
    }

    fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        self.cursor = Some(position);
        let Some(window) = &mut self.window else {
            return;
        };
        if self.clicks.moved(window.points(position)) {
            self.controls.mouse_button(true);
        }
        self.controls
            .cursor_moved(window.cursor(position), &mut window.camera);
    }

    fn right_button(&mut self) {
        if let (Some(window), Some(cursor)) = (&self.window, self.cursor) {
            self.play.right_click(window, cursor);
        }
    }
}

impl ApplicationHandler for Game {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if let Err(error) = self.open(event_loop) {
            self.stop_with(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.frame(event_loop) {
                    self.stop_with(event_loop, error);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    let is_pressed = event.state == ElementState::Pressed;
                    self.controls.key(key, is_pressed);
                    if is_pressed && !event.repeat {
                        self.play.key(key);
                        if let (KeyCode::KeyT, Some(window)) = (key, &self.window) {
                            window.dev_menu.toggle();
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.left_button(state == ElementState::Pressed),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.right_button(),
            WindowEvent::CursorMoved { position, .. } => self.cursor_moved(position),
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            // An inactive window does not hear about released keys.
            WindowEvent::Focused(false) => {
                self.controls.release_all();
                self.clicks.release();
            }
            _ => self.window_changed(event),
        }
    }
}

impl Game {
    /// Events that only change the window and the camera.
    fn window_changed(&mut self, event: WindowEvent) {
        let Some(window) = &mut self.window else {
            return;
        };
        match event {
            WindowEvent::Resized(size) => window.resize(size),
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * WHEEL_NOTCH,
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32,
                };
                self.controls.scroll(amount, &mut window.camera);
            }
            WindowEvent::PinchGesture { delta, .. } => {
                self.controls.pinch(delta as f32, &mut window.camera);
            }
            WindowEvent::Occluded(is_hidden) => {
                self.is_hidden = is_hidden;
                if !is_hidden {
                    self.pace.count_anew(Instant::now());
                    window.request_frame();
                }
            }
            _ => {}
        }
    }
}
