//! Tells who has somebody within sight without comparing everyone with everyone.

use glam::{IVec2, Vec2};

/// Side of a square in metres. Everyone in one square sees the same, which makes the distance
/// of sight wrong by a few metres, but nobody can tell from above.
const SQUARE: f32 = 10.0;

pub struct Sight {
    size: IVec2,
    south_west: Vec2,
    /// Steps to all squares within the distance of sight.
    steps: Vec<IVec2>,
    is_occupied: Vec<bool>,
    is_covered: Vec<bool>,
}

impl Sight {
    pub fn new(map_size: Vec2, distance: f32) -> Self {
        let size = (map_size / SQUARE).ceil().max(Vec2::ONE);
        let reach = (distance / SQUARE).ceil() as i32;
        let is_seen = |step: &IVec2| step.as_vec2().length() * SQUARE <= distance;
        let steps = (-reach..=reach)
            .flat_map(|y| (-reach..=reach).map(move |x| IVec2::new(x, y)))
            .filter(is_seen);
        let count = (size.x * size.y) as usize;
        Self {
            size: size.as_ivec2(),
            south_west: -size * SQUARE / 2.0,
            steps: steps.collect(),
            is_occupied: vec![false; count],
            is_covered: vec![false; count],
        }
    }

    /// Remembers all places from which at least one of these positions is in sight.
    pub fn update(&mut self, positions: impl Iterator<Item = Vec2>) {
        self.is_occupied.fill(false);
        self.is_covered.fill(false);
        for position in positions {
            let square = self.square(position);
            let Some(index) = self.index(square) else {
                continue;
            };
            if !std::mem::replace(&mut self.is_occupied[index], true) {
                for step in 0..self.steps.len() {
                    if let Some(seen) = self.index(square + self.steps[step]) {
                        self.is_covered[seen] = true;
                    }
                }
            }
        }
    }

    /// Tells whether somebody is in sight from here. Houses do not matter.
    pub fn covers(&self, position: Vec2) -> bool {
        self.index(self.square(position))
            .is_some_and(|index| self.is_covered[index])
    }

    fn square(&self, position: Vec2) -> IVec2 {
        ((position - self.south_west) / SQUARE).floor().as_ivec2()
    }

    fn index(&self, square: IVec2) -> Option<usize> {
        let is_inside = square.cmpge(IVec2::ZERO).all() && square.cmplt(self.size).all();
        is_inside.then(|| (square.y * self.size.x + square.x) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_is_seen_only_from_nearby() {
        let mut sight = Sight::new(Vec2::splat(400.0), 60.0);
        sight.update([Vec2::new(195.0, 0.0), Vec2::new(-100.0, 0.0)].into_iter());

        for direction in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::new(0.6, -0.8)] {
            let seen = Vec2::new(-100.0, 0.0);
            assert!(sight.covers(seen + direction * 45.0));
            assert!(!sight.covers(seen + direction * 75.0));
        }
        assert!(sight.covers(Vec2::new(150.0, 0.0)));

        sight.update(std::iter::empty());
        assert!(!sight.covers(Vec2::new(150.0, 0.0)));
    }
}
