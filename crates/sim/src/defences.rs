//! What the player builds before the outbreak.

use glam::Vec2;

use crate::barriers::Barrier;
use crate::city::Area;
use crate::troops::TroopKind;

/// Length of a gate along its wall, in metres.
pub const GATE_LENGTH: f32 = 8.0;
/// A gate belongs to every wall closer than this, in metres.
pub const ON_WALL: f32 = 0.5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Defences {
    /// Each safe zone has a wall along its edge.
    pub zones: Vec<Area>,
    /// Straight walls that belong to no zone.
    pub walls: Vec<Edge>,
    /// Middles of the gates. Each lies on a wall.
    pub gates: Vec<Vec2>,
    /// Troops and the numbers of their houses.
    pub troops: Vec<(TroopKind, usize)>,
    /// What the battles so far have taken from all this.
    pub wear: Wear,
}

/// Whatever is not listed is whole and full.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wear {
    pub walls: Vec<WornPiece>,
    /// House numbers and what their troops still have: shots, or crates of a depot.
    pub troops: Vec<(usize, u32)>,
}

/// A piece of a wall or a gate that zombies have damaged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornPiece {
    pub edge: Edge,
    pub kind: Barrier,
    /// Part of the strength that is left, 0 for a fallen piece.
    pub strength: f32,
}

impl WornPiece {
    /// Rounding of the coordinates, in metres.
    const ON_LINE: f32 = 0.05;

    pub fn middle(&self) -> Vec2 {
        self.edge.at(self.edge.length() / 2.0)
    }

    /// Tells whether the middle of the piece is on this stretch of wall.
    pub fn lies_on(&self, edge: Edge) -> bool {
        edge.distance(self.middle()) < Self::ON_LINE
    }
}

/// A straight piece of wall between two corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub start: Vec2,
    pub end: Vec2,
}

impl Edge {
    pub fn length(self) -> f32 {
        self.start.distance(self.end)
    }

    /// `metres` from the start.
    pub fn at(self, metres: f32) -> Vec2 {
        self.start + (self.end - self.start).normalize_or_zero() * metres
    }

    /// How far from the start the nearest point of the edge is, in metres.
    pub fn nearest(self, point: Vec2) -> f32 {
        let along = (self.end - self.start).normalize_or_zero();
        (point - self.start).dot(along).clamp(0.0, self.length())
    }

    pub fn distance(self, point: Vec2) -> f32 {
        self.at(self.nearest(point)).distance(point)
    }

    /// Tells whether two edges cross. Edges that only share a corner do not.
    pub fn crosses(self, other: Self) -> bool {
        let side = |edge: Self, point: Vec2| (edge.end - edge.start).perp_dot(point - edge.start);
        side(self, other.start) * side(self, other.end) < 0.0
            && side(other, self.start) * side(other, self.end) < 0.0
    }
}

/// The sides of a closed ring of corners.
pub fn edges(ring: &[Vec2]) -> impl Iterator<Item = Edge> {
    (0..ring.len()).map(|corner| Edge {
        start: ring[corner],
        end: ring[(corner + 1) % ring.len()],
    })
}

impl Defences {
    /// All walls, those of the zones first.
    pub fn edges(&self) -> impl Iterator<Item = Edge> {
        self.zone_edges().chain(self.walls.iter().copied())
    }

    pub fn zone_edges(&self) -> impl Iterator<Item = Edge> {
        self.zones.iter().flat_map(|zone| edges(zone.outline()))
    }

    /// The nearest point of a wall within `reach` metres.
    pub fn nearest_wall_point(&self, point: Vec2, reach: f32) -> Option<Vec2> {
        let points = self.edges().map(|edge| edge.at(edge.nearest(point)));
        points
            .filter(|on_wall| on_wall.distance(point) <= reach)
            .min_by(|a, b| a.distance(point).total_cmp(&b.distance(point)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::tests_support::block;

    fn edge(start: (f32, f32), end: (f32, f32)) -> Edge {
        Edge {
            start: start.into(),
            end: end.into(),
        }
    }

    #[test]
    fn edges_cross_only_in_their_middles() {
        let edge_east = edge((0.0, 0.0), (10.0, 0.0));

        assert!(edge_east.crosses(edge((5.0, -5.0), (5.0, 5.0))));
        assert!(!edge_east.crosses(edge((15.0, -5.0), (15.0, 5.0))));
        assert!(!edge_east.crosses(edge((10.0, 0.0), (10.0, 10.0))));
    }

    #[test]
    fn the_nearest_wall_may_belong_to_a_zone_or_stand_alone() {
        let defences = Defences {
            zones: vec![block(0.0, 0.0, 100.0, 100.0)],
            walls: vec![edge((-50.0, 0.0), (-50.0, 100.0))],
            ..Defences::default()
        };

        let nearest = |x, y| defences.nearest_wall_point(Vec2::new(x, y), 10.0);
        assert_eq!(nearest(4.0, 50.0), Some(Vec2::new(0.0, 50.0)));
        assert_eq!(nearest(-45.0, 20.0), Some(Vec2::new(-50.0, 20.0)));
        assert_eq!(nearest(50.0, 50.0), None);
    }
}
