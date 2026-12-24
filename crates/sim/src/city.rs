//! The city as the game sees it.
//!
//! Coordinates are metres from the map centre: `x` grows to the east, `y` to the north.

use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CityMap {
    pub name: String,
    /// Full width and height of the map in metres.
    pub size: Vec2,
    pub buildings: Vec<Building>,
    pub walls: Vec<Wall>,
    pub roads: Vec<Road>,
    pub water: Vec<Area>,
    pub greenery: Vec<Area>,
}

impl CityMap {
    pub fn contains(&self, point: Vec2) -> bool {
        point.abs().cmple(self.size / 2.0).all()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub footprint: Area,
    pub height: f32,
}

/// A free-standing wall, such as the wall of a fortress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub path: Vec<Vec2>,
    pub width: f32,
    pub height: f32,
}

/// How high bridges stand above the ground, in metres.
pub const BRIDGE_HEIGHT: f32 = 5.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Road {
    pub kind: RoadKind,
    pub path: Vec<Vec2>,
    pub width: f32,
    pub level: RoadLevel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadLevel {
    Ground,
    /// Leads over water, houses and other roads.
    Bridge,
    /// Leads through a house or through the gate of a fortress.
    Passage,
}

/// Ordered from the least to the most important, so that maps can be drawn in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RoadKind {
    Footpath,
    Service,
    Rail,
    Street,
    Avenue,
}

/// A polygon with optional holes.
///
/// Rings do not repeat their first point. The outline runs counter-clockwise, holes run clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    outline: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
}

impl Area {
    /// Returns `None` when the outline is not a real polygon. Broken holes are dropped.
    pub fn new(outline: Vec<Vec2>, holes: Vec<Vec<Vec2>>) -> Option<Self> {
        let outline = oriented_ring(outline, Winding::CounterClockwise)?;
        let holes = holes
            .into_iter()
            .filter_map(|hole| oriented_ring(hole, Winding::Clockwise))
            .collect();
        Some(Self { outline, holes })
    }

    pub fn outline(&self) -> &[Vec2] {
        &self.outline
    }

    pub fn holes(&self) -> &[Vec<Vec2>] {
        &self.holes
    }

    pub fn rings(&self) -> impl Iterator<Item = &[Vec2]> {
        std::iter::once(self.outline.as_slice()).chain(self.holes.iter().map(Vec::as_slice))
    }

    /// The south-west and north-east corners of the rectangle around the outline.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let corners = self.outline.iter();
        corners.fold(
            (Vec2::INFINITY, Vec2::NEG_INFINITY),
            |(low, high), &corner| (low.min(corner), high.max(corner)),
        )
    }

    /// Tells whether the point lies in the outline and not in a hole.
    pub fn contains(&self, point: Vec2) -> bool {
        let edges = self.rings().flat_map(|ring| {
            (0..ring.len()).map(move |index| (ring[index], ring[(index + 1) % ring.len()]))
        });
        // A ray to the east crosses the borders an odd number of times from inside.
        let crossings = edges.filter(|(start, end)| {
            (start.y > point.y) != (end.y > point.y)
                && point.x < start.x + (point.y - start.y) / (end.y - start.y) * (end.x - start.x)
        });
        crossings.count() % 2 == 1
    }

    /// The average of the corners.
    pub fn middle(&self) -> Vec2 {
        self.outline.iter().sum::<Vec2>() / self.outline.len() as f32
    }

    /// Surface in square metres, without the holes.
    pub fn surface(&self) -> f32 {
        self.rings().map(signed_surface).sum()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Winding {
    Clockwise,
    CounterClockwise,
}

const SMALLEST_RING_SURFACE: f32 = 0.01;

fn oriented_ring(mut ring: Vec<Vec2>, winding: Winding) -> Option<Vec<Vec2>> {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    let surface = signed_surface(&ring);
    if ring.len() < 3 || surface.abs() < SMALLEST_RING_SURFACE {
        return None;
    }
    let is_counter_clockwise = surface > 0.0;
    if is_counter_clockwise != (winding == Winding::CounterClockwise) {
        ring.reverse();
    }
    Some(ring)
}

/// Positive for counter-clockwise rings, negative for clockwise ones.
pub fn signed_surface(ring: &[Vec2]) -> f32 {
    let Some(&origin) = ring.first() else {
        return 0.0;
    };
    ring.windows(2)
        .map(|edge| (edge[0] - origin).perp_dot(edge[1] - origin))
        .sum::<f32>()
        / 2.0
}

/// Small cities for tests.
#[cfg(test)]
pub mod tests_support {
    use super::*;

    pub fn empty_city(size: f32) -> CityMap {
        CityMap {
            name: "Test".into(),
            size: Vec2::splat(size),
            buildings: vec![],
            walls: vec![],
            roads: vec![],
            water: vec![],
            greenery: vec![],
        }
    }

    pub fn block(west: f32, south: f32, east: f32, north: f32) -> Area {
        let corners = [(west, south), (east, south), (east, north), (west, north)];
        Area::new(corners.map(Vec2::from).to_vec(), vec![]).unwrap()
    }

    pub fn road(path: &[(f32, f32)], level: RoadLevel) -> Road {
        Road {
            kind: RoadKind::Street,
            path: path.iter().copied().map(Vec2::from).collect(),
            width: 6.0,
            level,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(size: f32) -> Vec<Vec2> {
        vec![
            Vec2::ZERO,
            Vec2::new(size, 0.0),
            Vec2::new(size, size),
            Vec2::new(0.0, size),
        ]
    }

    #[test]
    fn outline_becomes_counter_clockwise_and_holes_clockwise() {
        let mut clockwise = square(10.0);
        clockwise.reverse();

        let area = Area::new(clockwise, vec![square(2.0)]).unwrap();

        assert!(signed_surface(area.outline()) > 0.0);
        assert!(signed_surface(&area.holes()[0]) < 0.0);
        assert_eq!(area.surface(), 96.0);
    }

    #[test]
    fn repeated_closing_point_is_removed() {
        let mut closed = square(10.0);
        closed.push(closed[0]);

        assert_eq!(Area::new(closed, vec![]).unwrap().outline().len(), 4);
    }

    #[test]
    fn a_line_is_not_an_area() {
        let line = vec![Vec2::ZERO, Vec2::X, Vec2::new(2.0, 0.0)];

        assert_eq!(Area::new(line, vec![]), None);
        assert_eq!(Area::new(vec![], vec![]), None);
    }

    #[test]
    fn map_contains_only_points_inside_its_size() {
        let map = CityMap {
            size: Vec2::new(100.0, 50.0),
            ..tests_support::empty_city(0.0)
        };

        assert!(map.contains(Vec2::new(-50.0, 25.0)));
        assert!(!map.contains(Vec2::new(0.0, 26.0)));
    }
}
