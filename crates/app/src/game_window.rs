//! The window with the city and the text over it.

use std::error::Error;
use std::sync::Arc;

use glam::Vec2;
use objc2::MainThreadMarker;
use objc2_app_kit::NSView;
use objc2_foundation::NSPoint;
use objc2_quartz_core::CAAutoresizingMask;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use render::{Camera, PixelSize, RenderError, Renderer, WindowSurface};
use sim::city::CityMap;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Theme, Window};

use crate::dev_menu::DevMenu;
use crate::hud::Hud;
use crate::overlay::Overlay;

const START_SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 800.0);
const SMALLEST_SIZE: LogicalSize<f64> = LogicalSize::new(640.0, 400.0);

pub struct GameWindow {
    window: Arc<Window>,
    renderer: Renderer,
    surface: WindowSurface,
    pub overlay: Overlay,
    /// The panel of the defence. The free city leaves it empty.
    pub hud: Hud,
    pub dev_menu: DevMenu,
    pub camera: Camera,
}

impl GameWindow {
    pub fn open(
        event_loop: &ActiveEventLoop,
        city: &CityMap,
        help: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(format!("Карантин {}", env!("CARGO_PKG_VERSION")))
            .with_theme(Some(Theme::Dark))
            .with_inner_size(START_SIZE)
            .with_min_inner_size(SMALLEST_SIZE);
        let window = Arc::new(event_loop.create_window(attributes)?);
        let renderer = Renderer::new(city)?;
        let surface = renderer.create_surface();
        let (overlay, hud, dev_menu) = attach(&window, &surface, &info_text(city, help))?;

        let mut game_window = Self {
            camera: Camera::new(city.size),
            window,
            renderer,
            surface,
            overlay,
            hud,
            dev_menu,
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

    /// The place of the cursor in macOS units from the top left of the window.
    pub fn points(&self, position: PhysicalPosition<f64>) -> Vec2 {
        let point = position.to_logical::<f32>(self.window.scale_factor());
        Vec2::new(point.x, point.y)
    }

    pub fn size_in_points(&self) -> Vec2 {
        let size = self.window.inner_size();
        self.points(PhysicalPosition::new(size.width.into(), size.height.into()))
    }

    /// Tells whether the cursor is over the text or the panel and not over the city.
    pub fn is_over_text(&self, position: PhysicalPosition<f64>) -> bool {
        let point = self.ns_point(position);
        self.overlay.covers(point) || self.hud.covers(point) || self.dev_menu.covers(point)
    }

    /// A point of the window as macOS counts it.
    pub fn ns_point(&self, position: PhysicalPosition<f64>) -> NSPoint {
        let point = self.points(position);
        NSPoint::new(point.x.into(), point.y.into())
    }

    /// `progress` from 0 to 1 is the passed part of the current moment.
    pub fn draw(&mut self, progress: f32) -> Result<(), RenderError> {
        self.renderer.draw(&self.surface, &self.camera, progress)
    }

    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    pub fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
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

fn info_text(city: &CityMap, help: &str) -> String {
    format!(
        "{}\n\n{}\n\nКарта: © OpenStreetMap contributors\nopenstreetmap.org/copyright",
        city.name, help
    )
}

/// Puts the Metal layer under the window content and the text above it.
fn attach(
    window: &Window,
    surface: &WindowSurface,
    info_text: &str,
) -> Result<(Overlay, Hud, DevMenu), Box<dyn Error>> {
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
    let overlay =
        Overlay::new(view, info_text, thread).ok_or("macOS has no icon for the button")?;
    Ok((overlay, Hud::new(view, thread), DevMenu::new(view, thread)))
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
