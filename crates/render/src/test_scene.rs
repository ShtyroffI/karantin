//! A small city and tools to look at pictures of it, for tests.

use glam::{Vec2, Vec3};
use sim::city::{Area, Building, CityMap};

use crate::camera::Camera;
use crate::renderer::{Renderer, Snapshot};
use crate::targets::PixelSize;

pub const SIDE: usize = 200;
pub const SIZE: PixelSize = PixelSize {
    width: SIDE,
    height: SIDE,
};
pub const MIDDLE: usize = SIDE / 2;

pub fn city(buildings: Vec<Building>) -> CityMap {
    CityMap {
        name: "Test".into(),
        size: Vec2::splat(20_000.0),
        buildings,
        walls: vec![],
        roads: vec![],
        water: vec![],
        greenery: vec![],
    }
}

pub fn block(south_west: Vec2, north_east: Vec2, height: f32) -> Building {
    let outline = vec![
        south_west,
        Vec2::new(north_east.x, south_west.y),
        north_east,
        Vec2::new(south_west.x, north_east.y),
    ];
    Building {
        footprint: Area::new(outline, vec![]).unwrap(),
        height,
    }
}

/// A wide house just south of the middle of the map, between it and a tilted camera.
pub fn house() -> Building {
    block(Vec2::new(-20.0, -20.0), Vec2::new(20.0, -5.0), 40.0)
}

pub fn camera(distance: f32, tilt: f32) -> Camera {
    let mut camera = Camera::new(Vec2::splat(20_000.0));
    camera.zoom(distance / camera.distance());
    camera.lean(f32::NEG_INFINITY);
    camera.lean(tilt);
    camera
}

pub fn renderer(buildings: Vec<Building>) -> Renderer {
    Renderer::new(&city(buildings)).unwrap()
}

pub fn snapshot(renderer: &mut Renderer, camera: &Camera) -> Snapshot {
    renderer.snapshot(SIZE, camera, 0.0).unwrap()
}

/// Red, green and blue of a pixel.
pub fn color_at(picture: &Snapshot, column: usize, row: usize) -> [u8; 3] {
    let start = (row * picture.size.width + column) * 4;
    let [blue, green, red] = [0, 1, 2].map(|channel| picture.pixels[start + channel]);
    [red, green, blue]
}

/// Colour of the pixel where a place of the world is seen.
pub fn color_of(picture: &Snapshot, camera: &Camera, place: Vec3) -> [u8; 3] {
    let seen = camera.view_projection().project_point3(place);
    let column = (seen.x + 1.0) / 2.0 * picture.size.width as f32;
    let row = (1.0 - seen.y) / 2.0 * picture.size.height as f32;
    color_at(picture, column as usize, row as usize)
}
