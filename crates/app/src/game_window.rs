//! The window with the city and the text over it.

use std::error::Error;
use std::sync::Arc;

use glam::Vec2;
use objc2::MainThreadMarker;
use objc2_app_kit::NSView;
use objc2_foundation::NSPoint;
use objc2_quartz_core::CAAutoresizingMask;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use render::{Camera, Dot, PixelSize, RenderError, Renderer, WindowSurface};
use sim::city::CityMap;
use sim::crowd::Person;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Theme, Window};

use crate::controls;
use crate::overlay::Overlay;

const START_SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 800.0);
const SMALLEST_SIZE: LogicalSize<f64> = LogicalSize::new(640.0, 400.0);

pub struct GameWindow {
    window: Arc<Window>,
    renderer: Renderer,
    surface: WindowSurface,
    pub overlay: Overlay,
    pub camera: Camera,
}

impl GameWindow {
    pub fn open(event_loop: &ActiveEventLoop, city: &CityMap) -> Result<Self, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(format!("Карантин {}", env!("CARGO_PKG_VERSION")))
            .with_theme(Some(Theme::Dark))
            .with_inner_size(START_SIZE)
            .with_min_inner_size(SMALLEST_SIZE);
        let window = Arc::new(event_loop.create_window(attributes)?);
        let renderer = Renderer::new(city)?;
        let surface = renderer.create_surface();
        let overlay = attach(&window, &surface, &info_text(city))?;

        let mut game_window = Self {
            camera: Camera::new(city.size),
            window,
            renderer,
            surface,
            overlay,
        };
        game_window.resize(game_window.window.inner_size());
        Ok(game_window)
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        self.surface
            .layer()
            .setContentsScale(self.window.scale_factor());
        self.surface.resize(PixelSize {
            width: size.width as usize,
            height: size.height as usize,
        });
        self.camera
            .set_aspect(size.width as f32, size.height as f32);
    }

    pub fn cursor(&self, position: PhysicalPosition<f64>) -> Vec2 {
        to_camera_coordinates(position, self.surface.size())
    }

    /// Tells whether the cursor is over the text or the button and not over the city.
    pub fn is_over_text(&self, position: PhysicalPosition<f64>) -> bool {
        let point = position.to_logical::<f64>(self.window.scale_factor());
        self.overlay.covers(NSPoint::new(point.x, point.y))
    }

    /// Must be called after each step of the world.
    pub fn show_people(&mut self, people: &[Person]) -> Result<(), RenderError> {
        let dots: Vec<Dot> = people
            .iter()
            .map(|person| Dot::new(person.previous_position, person.position))
            .collect();
        self.renderer.set_dots(&dots)
    }

    /// `progress` from 0 to 1 is the passed part of the current step of the world.
    pub fn draw(&mut self, progress: f32) -> Result<(), RenderError> {
        self.renderer.draw(&self.surface, &self.camera, progress)
    }

    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    pub fn request_frame(&self) {
        self.window.request_redraw();
    }
}

/// Converts window pixels to coordinates from -1 to 1 with `y` up.
fn to_camera_coordinates(position: PhysicalPosition<f64>, size: PixelSize) -> Vec2 {
    let part = Vec2::new(
        position.x as f32 / size.width.max(1) as f32,
        position.y as f32 / size.height.max(1) as f32,
    );
    Vec2::new(part.x * 2.0 - 1.0, 1.0 - part.y * 2.0)
}

fn info_text(city: &CityMap) -> String {
    format!(
        "{}\n\n{}\n\nКарта: © OpenStreetMap contributors\nopenstreetmap.org/copyright",
        city.name,
        controls::HELP
    )
}

/// Puts the Metal layer under the window content and the text above it.
fn attach(
    window: &Window,
    surface: &WindowSurface,
    info_text: &str,
) -> Result<Overlay, Box<dyn Error>> {
    let thread = MainThreadMarker::new().ok_or("the window must live on the main thread")?;
    let RawWindowHandle::AppKit(handle) = window.window_handle()?.as_raw() else {
        return Err("this is not a macOS window".into());
    };
    // SAFETY: the pointer comes from a live window, and this is the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.setWantsLayer(true);

    let base = view.layer().ok_or("the window has no layer")?;
    let layer = surface.layer();
    layer.setFrame(base.bounds());
    layer.setAutoresizingMask(
        CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
    );
    base.insertSublayer_atIndex(layer, 0);
    Overlay::new(view, info_text, thread).ok_or_else(|| "macOS has no icon for the button".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_runs_from_the_bottom_left_to_the_top_right() {
        let size = PixelSize {
            width: 800,
            height: 600,
        };
        let at = |x, y| to_camera_coordinates(PhysicalPosition::new(x, y), size);

        assert_eq!(at(0.0, 600.0), Vec2::NEG_ONE);
        assert_eq!(at(400.0, 300.0), Vec2::ZERO);
        assert_eq!(at(800.0, 0.0), Vec2::ONE);
    }
}
