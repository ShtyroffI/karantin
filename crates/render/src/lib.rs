//! Draws the city with Metal.

mod camera;
mod city_mesh;
mod color;
mod dots;
mod error;
mod mesh;
mod pipeline;
mod renderer;
mod surface;
mod targets;
mod triangulate;

pub use camera::Camera;
pub use dots::{Dot, DotLook};
pub use error::RenderError;
pub use renderer::{Renderer, Snapshot};
pub use surface::WindowSurface;
pub use targets::PixelSize;
