//! The part of the city where the game takes place.

use std::f32::consts::PI;

use glam::Vec2;

/// A circle on the map. Nobody leaves it, and nothing can be built outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arena {
    pub center: Vec2,
    /// In metres.
    pub radius: f32,
}

impl Arena {
    /// `surface` in square metres.
    pub fn with_surface(center: Vec2, surface: f32) -> Self {
        Self {
            center,
            radius: (surface / PI).sqrt(),
        }
    }

    /// The whole city, however large.
    pub fn everywhere() -> Self {
        Self {
            center: Vec2::ZERO,
            radius: f32::INFINITY,
        }
    }

    /// The south-west and north-east corners of the square around the circle.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        (self.center - self.radius, self.center + self.radius)
    }

    pub fn contains(&self, point: Vec2) -> bool {
        point.distance(self.center) <= self.radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_of_a_square_kilometre_ends_where_it_should() {
        let arena = Arena::with_surface(Vec2::new(100.0, 0.0), 1_000_000.0);

        assert!((arena.radius - 564.2).abs() < 0.1);
        assert!(arena.contains(Vec2::new(660.0, 0.0)));
        assert!(!arena.contains(Vec2::new(-470.0, 0.0)));
        assert!(Arena::everywhere().contains(Vec2::splat(1e6)));
    }
}
