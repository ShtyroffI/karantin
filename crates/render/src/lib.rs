//! Draws the city with Metal.

#[cfg(test)]
mod arena_shade_tests;
mod barriers;
mod camera;
mod city_mesh;
mod color;
mod dots;
mod effects;
mod error;
mod ground_marks;
mod houses;
mod lines;
mod list;
mod mesh;
mod pipeline;
mod ranges;
mod renderer;
mod surface;
mod targets;
#[cfg(test)]
mod test_scene;
mod triangulate;

pub use barriers::{BarrierLook, BarrierShape};
pub use camera::Camera;
pub use color::HEIGHT_STEPS;
pub use dots::{Dot, DotLook};
pub use effects::Effect;
pub use error::RenderError;
pub use ground_marks::{GroundMark, GroundMarks};
pub use houses::HousePaint;
pub use lines::{Line, LineColor};
pub use ranges::Reach;
pub use renderer::{Renderer, Snapshot};
pub use surface::WindowSurface;
pub use targets::PixelSize;
