//! Chooses where people start: beside houses, more of them beside larger houses.

use glam::Vec2;

use crate::arena::Arena;
use crate::city::{Building, CityMap};
use crate::random::Random;

/// Stadiums and malls are large, but nobody lives there. In cubic metres.
const LARGEST_HOME: f32 = 60_000.0;
/// How far from the wall people start, in metres.
const DOORSTEP: std::ops::Range<f32> = 1.5..12.0;

pub struct Homes<'a> {
    buildings: &'a [Building],
    /// Sums of the volumes of all buildings up to this one. Those outside the arena add nothing.
    volumes: Vec<f32>,
}

impl<'a> Homes<'a> {
    pub fn new(city: &'a CityMap, arena: Arena) -> Self {
        let volumes = city.buildings.iter().scan(0.0, |sum, building| {
            if arena.contains(building.footprint.middle()) {
                *sum += (building.footprint.surface() * building.height).min(LARGEST_HOME);
            }
            Some(*sum)
        });
        Self {
            volumes: volumes.collect(),
            buildings: &city.buildings,
        }
    }

    /// A point beside the outer wall of a random house. It may be in water or in the next house.
    pub fn random_doorstep(&self, random: &mut Random) -> Option<Vec2> {
        let chosen = random.fraction() * self.volumes.last()?;
        let building = self.volumes.partition_point(|&sum| sum <= chosen);
        let outline = self.buildings.get(building)?.footprint.outline();

        let corner = random.index(outline.len());
        let (start, end) = (outline[corner], outline[(corner + 1) % outline.len()]);
        // The outline runs counter-clockwise, so the street is to the right.
        let to_street = -(end - start).perp().normalize_or_zero();
        let along_wall = start.lerp(end, random.fraction());
        Some(along_wall + to_street * random.between(DOORSTEP.start, DOORSTEP.end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::tests_support::{block, empty_city};

    #[test]
    fn a_larger_house_gets_more_people() {
        let house = |west: f32, height| Building {
            footprint: block(west, 0.0, west + 10.0, 10.0),
            height,
        };
        let city = CityMap {
            buildings: vec![house(-50.0, 10.0), house(50.0, 30.0)],
            ..empty_city(200.0)
        };
        let homes = Homes::new(&city, Arena::everywhere());
        let mut random = Random::new(1);
        let doorsteps: Vec<Vec2> = (0..4000)
            .filter_map(|_| homes.random_doorstep(&mut random))
            .collect();

        let beside_large = doorsteps.iter().filter(|point| point.x > 0.0).count();
        assert!((2850..3150).contains(&beside_large), "{beside_large}");
        for house in &city.buildings {
            let corners = house.footprint.outline();
            let is_inside = |point: &&Vec2| point.clamp(corners[0], corners[2]) == **point;
            assert_eq!(doorsteps.iter().filter(is_inside).count(), 0);
        }
    }

    #[test]
    fn nobody_starts_in_a_city_without_houses() {
        let city = empty_city(100.0);

        assert_eq!(
            Homes::new(&city, Arena::everywhere()).random_doorstep(&mut Random::new(1)),
            None
        );
    }
}
