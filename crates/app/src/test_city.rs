//! A small city for tests: a large house, a small one and one outside the arena.

use std::sync::Arc;

use glam::Vec2;
use sim::arena::Arena;
use sim::city::{Area, Building, CityMap};
use sim::ground::Ground;

pub const LARGE: usize = 0;
pub const SMALL: usize = 1;

pub fn block(west: f32, south: f32, east: f32, north: f32) -> Vec<Vec2> {
    [(west, south), (east, south), (east, north), (west, north)]
        .map(Vec2::from)
        .to_vec()
}

fn house(corners: Vec<Vec2>) -> Building {
    Building {
        footprint: Area::new(corners, vec![]).unwrap(),
        height: 10.0,
    }
}

/// The houses stand around the middle, and the arena is a square kilometre there.
pub fn ground() -> Arc<Ground> {
    let city = CityMap {
        name: "Test".into(),
        size: Vec2::splat(2000.0),
        buildings: vec![
            house(block(0.0, 0.0, 20.0, 20.0)),
            house(block(50.0, 0.0, 55.0, 5.0)),
            house(block(900.0, 900.0, 930.0, 930.0)),
        ],
        walls: vec![],
        roads: vec![],
        water: vec![],
        greenery: vec![],
    };
    let arena = Arena::with_surface(Vec2::ZERO, 1_000_000.0);
    Arc::new(Ground::new(Arc::new(city), arena))
}
