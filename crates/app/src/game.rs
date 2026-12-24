//! Reacts to window events and keeps the picture moving.

use std::error::Error;
use std::time::{Duration, Instant};

use sim::city::CityMap;
use sim::crowd::{Census, Crowd, STEPS_PER_SECOND};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

use crate::controls::Controls;
use crate::frames::{FrameCounter, Measurement};
use crate::game_window::GameWindow;
use crate::overlay::Status;
use crate::world::World;
use crate::world_clock::{Speed, WorldClock};

/// One notch of a mouse wheel in trackpad units.
const WHEEL_NOTCH: f32 = 30.0;
/// After a pause the camera must not jump and the world must not catch up.
const LONGEST_FRAME: Duration = Duration::from_millis(100);
/// The first frames include loading and do not show the real speed.
const WARM_UP: Duration = Duration::from_secs(1);
/// Radians per second.
const MEASURED_TURN_SPEED: f32 = 0.5;

pub struct Game {
    city: CityMap,
    world: World,
    census: Census,
    frame_rate: u32,
    clock: WorldClock,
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
    pub fn new(city: CityMap, crowd: Crowd, speed: Speed, measure_for: Option<Duration>) -> Self {
        let now = Instant::now();
        let mut clock = WorldClock::default();
        clock.set_speed(speed);
        Self {
            city,
            census: crowd.census(),
            world: World::start(crowd),
            frame_rate: 0,
            clock,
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
        let now = Instant::now();
        let elapsed = now.duration_since(self.previous_frame);
        self.previous_frame = now;
        if let Err(error) = self.advance_world(elapsed.min(LONGEST_FRAME)) {
            self.stop_with(event_loop, error);
            return;
        }
        let Some(window) = &mut self.window else {
            return;
        };

        self.controls
            .advance(elapsed.min(LONGEST_FRAME), &mut window.camera);
        window.overlay.update();
        if let Some(rate) = self.counter.frame(now) {
            self.frame_rate = rate;
        }
        window.overlay.show_status(Status {
            frame_rate: self.frame_rate,
            census: self.census,
            speed: self.clock.speed(),
        });
        // Asked before drawing, because the frame sent now is not finished yet.
        let video_chip = window.renderer().last_frame_time();
        if let Err(error) = window.draw(self.clock.progress()) {
            self.stop_with(event_loop, error);
            return;
        }
        // Nobody sees a hidden window, so it must not load the computer.
        if !self.is_hidden || self.measurement.is_some() {
            window.request_frame();
        }
        self.measure(event_loop, elapsed, video_chip);
    }

    /// Shows the next moment of the city if its time has come and it is ready.
    fn advance_world(&mut self, elapsed: Duration) -> Result<(), Box<dyn Error>> {
        self.clock.advance(elapsed);
        if !self.clock.is_moment_over() {
            return Ok(());
        }
        let Some(moment) = self.world.next_moment(self.clock.steps_per_moment())? else {
            return Ok(());
        };
        self.clock.start_moment();
        self.census = moment.census;
        if let Some((_, measurement)) = &mut self.measurement
            && self.started.elapsed() > WARM_UP
        {
            measurement.add_world_steps(moment.step_times);
        }
        if let Some(window) = &mut self.window {
            window.show_people(&moment.dots)?;
        }
        Ok(())
    }

    /// Keys that change the city and not the camera.
    fn control_time(&mut self, key: KeyCode) {
        match key {
            KeyCode::Space => self.clock.toggle_pause(),
            KeyCode::Digit1 => self.clock.set_speed(Speed::Normal),
            KeyCode::Digit2 => self.clock.set_speed(Speed::Double),
            KeyCode::Digit3 => self.clock.set_speed(Speed::Quadruple),
            _ => {}
        }
    }

    fn call_people(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        let point = window.camera.ground_at(window.cursor(self.cursor));
        if let Some(point) = point.filter(|_| !window.is_over_text(self.cursor)) {
            self.world.call(point);
        }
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
            let steps_per_second = STEPS_PER_SECOND * self.clock.steps_per_moment();
            println!("{}", std::mem::take(measurement).report(steps_per_second));
            self.measurement = None;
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
                    let is_pressed = event.state == ElementState::Pressed;
                    self.controls.key(key, is_pressed);
                    if is_pressed && !event.repeat {
                        self.control_time(key);
                    }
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
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.call_people(),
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
