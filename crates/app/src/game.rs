//! Reacts to window events and keeps the picture moving.

use std::error::Error;
use std::time::{Duration, Instant};

use sim::city::CityMap;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::PhysicalKey;
use winit::window::WindowId;

use crate::controls::Controls;
use crate::frames::{FrameCounter, Measurement};
use crate::game_window::GameWindow;

/// One notch of a mouse wheel in trackpad units.
const WHEEL_NOTCH: f32 = 30.0;
/// After a pause the camera must not jump.
const LONGEST_STEP: Duration = Duration::from_millis(100);
/// The first frames include loading and do not show the real speed.
const WARM_UP: Duration = Duration::from_secs(1);
/// Radians per second.
const MEASURED_TURN_SPEED: f32 = 0.5;

pub struct Game {
    city: CityMap,
    window: Option<GameWindow>,
    controls: Controls,
    cursor: PhysicalPosition<f64>,
    is_hidden: bool,
    counter: FrameCounter,
    previous_frame: Instant,
    started: Instant,
    measurement: Option<(Duration, Measurement)>,
    failure: Option<Box<dyn Error>>,
}

impl Game {
    /// With `measure_for` the game turns the camera by itself, prints its speed and quits.
    pub fn new(city: CityMap, measure_for: Option<Duration>) -> Self {
        let now = Instant::now();
        Self {
            city,
            window: None,
            controls: Controls::default(),
            cursor: PhysicalPosition::default(),
            is_hidden: false,
            counter: FrameCounter::new(now),
            previous_frame: now,
            started: now,
            measurement: measure_for.map(|duration| (duration, Measurement::default())),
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

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = &mut self.window else {
            return;
        };
        let now = Instant::now();
        let elapsed = now.duration_since(self.previous_frame);
        self.previous_frame = now;

        self.controls
            .advance(elapsed.min(LONGEST_STEP), &mut window.camera);
        window.overlay.update();
        if let Some(rate) = self.counter.frame(now) {
            window.overlay.show_frame_rate(rate);
        }
        // Asked before drawing, because the frame sent now is not finished yet.
        let video_chip = window.renderer().last_frame_time();
        if let Err(error) = window.draw() {
            self.stop_with(event_loop, error);
            return;
        }
        // Nobody sees a hidden window, so it must not load the computer.
        if !self.is_hidden || self.measurement.is_some() {
            window.request_frame();
        }
        self.measure(event_loop, elapsed, video_chip);
    }

    fn measure(
        &mut self,
        event_loop: &ActiveEventLoop,
        elapsed: Duration,
        video_chip: Option<Duration>,
    ) {
        let (Some((duration, measurement)), Some(window)) =
            (&mut self.measurement, &mut self.window)
        else {
            return;
        };
        window
            .camera
            .turn(elapsed.as_secs_f32() * MEASURED_TURN_SPEED);
        let running = self.started.elapsed();
        if running > WARM_UP {
            measurement.add(elapsed, video_chip);
        }
        if running > WARM_UP + *duration {
            println!("{}", std::mem::take(measurement).report());
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for Game {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match GameWindow::open(event_loop, &self.city) {
            Ok(window) => {
                window.request_frame();
                self.window = Some(window);
                self.previous_frame = Instant::now();
                self.started = self.previous_frame;
            }
            Err(error) => self.stop_with(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(window) = &mut self.window else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => window.resize(size),
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.controls.key(key, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let is_pressed = state == ElementState::Pressed;
                self.controls
                    .mouse_button(is_pressed && !window.is_over_text(self.cursor));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position;
                self.controls
                    .cursor_moved(window.cursor(position), &mut window.camera);
            }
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
            // An inactive window does not hear about released keys.
            WindowEvent::Focused(false) => self.controls.release_all(),
            WindowEvent::Occluded(is_hidden) => {
                self.is_hidden = is_hidden;
                if !is_hidden {
                    self.counter = FrameCounter::new(Instant::now());
                    window.request_frame();
                }
            }
            _ => {}
        }
    }
}
